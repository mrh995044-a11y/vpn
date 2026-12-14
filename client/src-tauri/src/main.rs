#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, net::TcpListener, path::PathBuf, process::{Child, Command, Stdio}, sync::Mutex, time::Duration};
use tauri::{Manager, State};
use url::Url;

struct Running { child: Child, config: PathBuf }
impl Drop for Running {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let _ = fs::remove_file(&self.config); }
}
#[derive(Default)]
struct Tunnel(Mutex<Option<Running>>);

fn profile(uri: &str, mode: &str) -> Result<Value, String> {
    let url = Url::parse(uri.trim()).map_err(|_| "Invalid profile URI")?;
    if url.scheme() != "vless" || url.password().is_some() { return Err("Expected a VLESS profile".into()); }
    let id = uuid::Uuid::parse_str(url.username()).map_err(|_| "Invalid profile UUID")?;
    let host = url.host_str().ok_or("Missing server address")?;
    let port = url.port().ok_or("Missing server port")?;
    let params: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    if params.get("security").map(String::as_str) != Some("reality") || params.get("type").map(String::as_str) != Some("tcp") || params.get("flow").map(String::as_str) != Some("xtls-rprx-vision") { return Err("Only VLESS TCP REALITY Vision profiles are supported".into()); }
    let get = |name: &str| params.get(name).filter(|v| !v.is_empty()).cloned().ok_or_else(|| format!("Missing {name} in profile"));
    let sni = get("sni")?; let key = get("pbk")?; let sid = get("sid")?;
    let fingerprint = params.get("fp").cloned().unwrap_or_else(|| "chrome".into());
    let mut inbounds = vec![json!({"listen":"127.0.0.1","port":17890,"protocol":"http","settings":{}})];
    match mode {
        "proxy" => (),
        "tun" => inbounds.push(json!({"protocol":"tun", "tag":"tun", "settings":{
            "name":"CyberTunnel", "mtu":1500,
            "gateway":["198.18.0.1/30", "fd00:6379:6265::1/64"],
            "dns":["1.1.1.1", "2606:4700:4700::1111"],
            "autoSystemRoutingTable":["0.0.0.0/0", "::/0"],
            "autoOutboundsInterface":"auto",
            "autoSystemWfpBlockLeak":["dns", "misconfigtun"]
        }})),
        _ => return Err("Unsupported connection mode".into()),
    }
    Ok(json!({"log":{"loglevel":"warning"},"inbounds":inbounds,"outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":host,"port":port,"users":[{"id":id.to_string(),"encryption":"none","flow":"xtls-rprx-vision"}]}]},"streamSettings":{"network":"tcp","security":"reality","realitySettings":{"serverName":sni,"fingerprint":fingerprint,"publicKey":key,"shortId":sid}}}]}))
}

#[tauri::command]
fn connect(app: tauri::AppHandle, state: State<'_, Tunnel>, uri: String, mode: String) -> Result<(), String> {
    let config = profile(&uri, &mode)?;
    let mut running = state.0.lock().map_err(|_| "Tunnel state error")?;
    if running.is_some() { return Err("Proxy is already running".into()); }
    let listener = TcpListener::bind("127.0.0.1:17890").map_err(|_| "Local port 17890 is in use")?;
    let dir = app.path().app_data_dir().map_err(|_| "Cannot find application data directory")?;
    fs::create_dir_all(&dir).map_err(|_| "Cannot create application data directory")?;
    let config_path = dir.join("xray-session.json");
    fs::write(&config_path, serde_json::to_vec(&config).map_err(|_| "Cannot encode profile")?).map_err(|_| "Cannot write session config")?;
    let binary = app.path().resource_dir().map_err(|_| "Cannot find resources")?.join("core").join("xray.exe");
    drop(listener);
    let mut command = Command::new(binary);
    command.args(["run", "-config"]).arg(&config_path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let child = command.spawn().map_err(|e| { let _=fs::remove_file(&config_path); format!("Could not start bundled Xray: {e}") })?;
    let mut session = Running { child, config: config_path };
    std::thread::sleep(Duration::from_millis(600));
    if session.child.try_wait().map_err(|_| "Could not check Xray")?.is_some() { return Err("Xray exited. Check the profile and local port.".into()); }
    *running = Some(session);
    Ok(())
}
#[tauri::command]
fn disconnect(state: State<'_, Tunnel>) -> Result<(), String> {
    state.0.lock().map_err(|_| "Tunnel state error")?.take(); Ok(())
}
#[tauri::command]
fn is_running(state: State<'_, Tunnel>) -> Result<bool, String> {
    let mut running=state.0.lock().map_err(|_| "Tunnel state error")?;
    if let Some(session)=running.as_mut() {
        if session.child.try_wait().map_err(|_| "Could not check Xray")?.is_none() { return Ok(true); }
        running.take();
    }
    Ok(false)
}
// A TCP handshake measures reachability on the current system route. It is not
// an ICMP ping, a bandwidth test, or proof of an authenticated VPN connection.
#[tauri::command]
async fn probe_server(uri: String) -> Result<u64, String> {
    profile(&uri, "proxy")?;
    let parsed = Url::parse(uri.trim()).map_err(|_| "Invalid profile URI")?;
    let host = parsed.host_str().ok_or("Missing server address")?.to_owned();
    let port = parsed.port().ok_or("Missing server port")?;
    let addresses: Vec<_> = tokio::time::timeout(Duration::from_secs(4), tokio::net::lookup_host((host.as_str(), port)))
        .await.map_err(|_| "DNS lookup timed out")?
        .map_err(|_| "Could not resolve server address")?
        .take(4).collect();
    if addresses.is_empty() { return Err("Server address did not resolve".into()); }
    tokio::time::timeout(Duration::from_secs(5), async move {
        for address in addresses {
            let start = std::time::Instant::now();
            if tokio::net::TcpStream::connect(address).await.is_ok() {
                return Ok(start.elapsed().as_millis() as u64);
            }
        }
        Err("Server did not accept a TCP connection".to_string())
    }).await.map_err(|_| "TCP connection timed out".to_string())?
}

#[derive(Deserialize)]
struct QuotaInput { endpoint: String, token: String, certificate: String }
#[tauri::command]
async fn quota(input: QuotaInput) -> Result<Value, String> {
    let endpoint = Url::parse(input.endpoint.trim()).map_err(|_| "Invalid API URL")?;
    if endpoint.scheme() != "https" || endpoint.host_str().is_none() || !endpoint.username().is_empty() || endpoint.password().is_some() || endpoint.query().is_some() || endpoint.fragment().is_some() || endpoint.path() != "/quota" { return Err("API URL must be an HTTPS URL ending in /quota".into()); }
    let cert = reqwest::Certificate::from_pem(input.certificate.as_bytes()).map_err(|_| "Invalid server certificate")?;
    let client = reqwest::Client::builder().tls_built_in_root_certs(false).add_root_certificate(cert).redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(8)).no_proxy().build().map_err(|_| "Could not configure HTTPS")?;
    let response=client.get(endpoint).bearer_auth(input.token.trim()).send().await.map_err(|_| "Cannot reach API or verify its certificate")?;
    if !response.status().is_success() { return Err(format!("API returned {}", response.status())); }
    response.json().await.map_err(|_| "Invalid API response".into())
}
fn main() {
    tauri::Builder::default().manage(Tunnel::default()).invoke_handler(tauri::generate_handler![connect, disconnect, is_running, quota, probe_server]).run(tauri::generate_context!()).expect("failed to run CyberTunnel");
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_measures_a_local_tcp_handshake() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let uri = format!("vless://7ba46eec-7829-4b90-8720-194fd105f240@127.0.0.1:{port}?type=tcp&security=reality&flow=xtls-rprx-vision&sni=example.com&pbk=key&sid=1234");
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let latency = runtime.block_on(probe_server(uri)).unwrap();
        assert!(latency < 5000);
    }

    #[test]
    fn probe_rejects_non_vless_profiles() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(runtime.block_on(probe_server("https://example.com".into())).is_err());
    }
}
