use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, io::Write, net::{TcpListener, TcpStream, ToSocketAddrs}, path::PathBuf, process::{Child, Command, Stdio}, time::{Duration, Instant}};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode { Tun, Proxy }

#[derive(Clone)]
pub struct Profile { pub uri: String, pub endpoint: String, pub token: String, pub certificate: String, pub mode: Mode }

#[derive(Debug, Clone, Deserialize)]
pub struct Quota { pub used_gb: f64, pub limit_gb: f64, pub remaining_gb: f64, pub reset_day: u8, pub status: String }

fn uri_parts(uri: &str) -> Result<(Value, String, u16), String> {
    let parsed = Url::parse(uri.trim()).map_err(|_| "Invalid connection URI".to_string())?;
    if parsed.scheme() != "vless" || parsed.password().is_some() { return Err("Expected a VLESS connection URI".into()); }
    let id = uuid::Uuid::parse_str(parsed.username()).map_err(|_| "Invalid VLESS UUID".to_string())?;
    let host = parsed.host_str().ok_or("Missing server address")?.trim_matches(['[', ']']).to_string();
    let port = parsed.port().ok_or("Missing server port")?;
    let fields: std::collections::HashMap<String, String> = parsed.query_pairs().into_owned().collect();
    if fields.get("security").map(String::as_str) != Some("reality") || fields.get("type").map(String::as_str) != Some("tcp") || fields.get("flow").map(String::as_str) != Some("xtls-rprx-vision") {
        return Err("Only VLESS TCP REALITY Vision profiles are supported".into());
    }
    let required = |key:&str| fields.get(key).filter(|s| !s.is_empty()).cloned().ok_or_else(|| format!("Missing {key} in profile"));
    let sni = required("sni")?;
    let public_key = required("pbk")?;
    let short_id = required("sid")?;
    let fingerprint = fields.get("fp").cloned().unwrap_or_else(|| "chrome".into());
    let outbound = json!({"protocol":"vless", "settings":{"vnext":[{"address":host,"port":port,"users":[{"id":id.to_string(),"encryption":"none","flow":"xtls-rprx-vision"}]}]},"streamSettings":{"network":"tcp","security":"reality","realitySettings":{"serverName":sni,"fingerprint":fingerprint,"publicKey":public_key,"shortId":short_id}}});
    Ok((outbound, host, port))
}

pub fn xray_config(profile: &Profile) -> Result<Value, String> {
    let (outbound, _, _) = uri_parts(&profile.uri)?;
    let mut inbounds = vec![json!({"listen":"127.0.0.1","port":17890,"protocol":"http","settings":{}})];
    if profile.mode == Mode::Tun {
        inbounds.push(json!({"protocol":"tun","tag":"tun","settings":{
            "name":"CyberTunnel","mtu":1500,"gateway":["198.18.0.1/30","fd00:6379:6265::1/64"],
            "dns":["1.1.1.1","2606:4700:4700::1111"],"autoSystemRoutingTable":["0.0.0.0/0","::/0"],
            "autoOutboundsInterface":"auto","autoSystemWfpBlockLeak":["dns","misconfigtun"]
        }}));
    }
    Ok(json!({"log":{"loglevel":"warning"},"inbounds":inbounds,"outbounds":[outbound]}))
}

pub fn probe(uri: &str) -> Result<u64, String> {
    let (_, host, port) = uri_parts(uri)?;
    // This runs on a worker thread. DNS resolution is performed by the system.
    let addresses = (host.as_str(), port).to_socket_addrs().map_err(|_| "Could not resolve server address".to_string())?;
    let deadline = Instant::now() + Duration::from_secs(5);
    for addr in addresses.take(4) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { break; }
        let started = Instant::now();
        if TcpStream::connect_timeout(&addr, left.min(Duration::from_secs(3))).is_ok() {
            return Ok(started.elapsed().as_millis() as u64);
        }
    }
    Err("No TCP response; check address and firewall".into())
}

pub fn fetch_quota(profile: &Profile) -> Result<Quota, String> {
    if profile.endpoint.trim().is_empty() || profile.token.trim().is_empty() || profile.certificate.trim().is_empty() { return Err("Telemetry not configured".into()); }
    let endpoint = Url::parse(profile.endpoint.trim()).map_err(|_| "Invalid telemetry API URL".to_string())?;
    if endpoint.scheme() != "https" || endpoint.host_str().is_none() || !endpoint.username().is_empty() || endpoint.password().is_some() || endpoint.query().is_some() || endpoint.fragment().is_some() || endpoint.path() != "/quota" { return Err("API URL must be HTTPS and end in /quota".into()); }
    let cert = reqwest::Certificate::from_pem(profile.certificate.as_bytes()).map_err(|_| "Invalid API certificate".to_string())?;
    let client = reqwest::blocking::Client::builder().tls_built_in_root_certs(false).add_root_certificate(cert).redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(8)).no_proxy().build().map_err(|_| "Could not configure HTTPS".to_string())?;
    let response = client.get(endpoint).bearer_auth(profile.token.trim()).send().map_err(|_| "Cannot reach API or verify its certificate".to_string())?;
    if !response.status().is_success() { return Err(format!("Telemetry returned {}", response.status())); }
    let quota: Quota = response.json().map_err(|_| "Invalid telemetry response".to_string())?;
    if !quota.used_gb.is_finite() || !quota.remaining_gb.is_finite() || !quota.limit_gb.is_finite() || quota.used_gb < 0.0 || quota.remaining_gb < 0.0 || quota.limit_gb <= 0.0 || !matches!(quota.status.as_str(), "ACTIVE" | "LOCKED") {
        return Err("Invalid telemetry values".into());
    }
    Ok(quota)
}

pub struct Session { child: Child, config: PathBuf }
impl Session {
    pub fn start(profile: &Profile) -> Result<Self, String> {
        let config = xray_config(profile)?;
        let listener = TcpListener::bind("127.0.0.1:17890").map_err(|_| "Local port 17890 is already in use".to_string())?;
        let binary = std::env::current_exe().map_err(|_| "Cannot locate application".to_string())?.parent().ok_or("Cannot locate application directory")?.join("xray.exe");
        if !binary.is_file() { return Err("xray.exe is missing. Extract all files from the ZIP into the same folder.".into()); }
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("CyberTunnelNative");
        fs::create_dir_all(&base).map_err(|_| "Cannot create application data directory".to_string())?;
        let file = base.join(format!("session-{}.json", std::process::id()));
        let encoded = serde_json::to_vec(&config).map_err(|_| "Cannot encode profile".to_string())?;
        let mut out = fs::OpenOptions::new().write(true).create_new(true).open(&file).map_err(|_| "Cannot create session file; remove a stale session file if one exists".to_string())?;
        if out.write_all(&encoded).is_err() {
            drop(out);
            let _ = fs::remove_file(&file);
            return Err("Cannot write session profile".into());
        }
        drop(out);
        drop(listener);
        let mut command = Command::new(binary);
        command.args(["run", "-config"]).arg(&file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
        match command.spawn() {
            Ok(child) => Ok(Self { child, config: file }),
            Err(e) => { let _ = fs::remove_file(file); Err(format!("Could not start Xray: {e}")) }
        }
    }
    pub fn is_alive(&mut self) -> Result<bool, String> { self.child.try_wait().map(|s| s.is_none()).map_err(|_| "Could not check Xray process".into()) }
}
impl Drop for Session {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let _ = fs::remove_file(&self.config); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(port:u16, mode:Mode) -> Profile { Profile { uri:format!("vless://7ba46eec-7829-4b90-8720-194fd105f240@127.0.0.1:{port}?type=tcp&security=reality&flow=xtls-rprx-vision&sni=example.com&pbk=key&sid=1234"), endpoint:String::new(), token:String::new(), certificate:String::new(), mode } }
    #[test] fn parses_profile_and_enables_tun() { let p=sample(443,Mode::Tun); let c=xray_config(&p).unwrap(); assert_eq!(c["inbounds"].as_array().unwrap().len(),2); assert_eq!(c["outbounds"][0]["streamSettings"]["security"],"reality"); }
    #[test] fn proxy_mode_does_not_enable_tun() { let p=sample(443,Mode::Proxy); assert_eq!(xray_config(&p).unwrap()["inbounds"].as_array().unwrap().len(),1); }
    #[test] fn rejects_bad_profile() { let mut p=sample(443,Mode::Tun); p.uri="https://example.com".into(); assert!(xray_config(&p).is_err()); }
    #[test] fn measures_real_tcp_handshake() { let listener=TcpListener::bind("127.0.0.1:0").unwrap(); let p=sample(listener.local_addr().unwrap().port(),Mode::Proxy); assert!(probe(&p.uri).unwrap() < 5000); }
    #[test] fn rejects_insecure_telemetry() { let mut p=sample(443,Mode::Proxy); p.endpoint="http://example.com/quota".into(); p.token="token".into(); p.certificate="cert".into(); assert!(fetch_quota(&p).is_err()); }
    #[test] fn bundled_xray_accepts_generated_configs() {
        let Ok(exe) = std::env::var("XRAY_TEST_EXE") else { return; };
        let keys = Command::new(&exe).arg("x25519").output().expect("run xray x25519");
        assert!(keys.status.success());
        let text = String::from_utf8(keys.stdout).unwrap();
        let key = text.lines().find_map(|line| line.strip_prefix("Password (PublicKey):").or_else(||line.strip_prefix("PublicKey:"))).expect("public key").trim();
        for (name, mode) in [("proxy",Mode::Proxy),("tun",Mode::Tun)] {
            let mut p = sample(443,mode);
            p.uri = p.uri.replace("pbk=key", &format!("pbk={key}"));
            let config = xray_config(&p).unwrap();
            let path = std::env::temp_dir().join(format!("cybertunnel-xray-test-{}-{name}.json",std::process::id()));
            fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
            let result = Command::new(&exe).args(["run","-test","-config"]).arg(&path).output().expect("run xray config test");
            let _ = fs::remove_file(&path);
            assert!(result.status.success(), "Xray rejected {name} config: {} {}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
        }
    }
}
