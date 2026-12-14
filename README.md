# CyberTunnel

CyberTunnel is an early-stage personal Xray proxy with a VPS installer and a
Windows Tauri desktop interface. The desktop client offers an experimental
full-device Wintun mode as well as a local HTTP proxy mode. Neither mode has
been tested end-to-end on a real VPS and Windows installation. Treat it as
experimental, not production security software.

## Files

- `vps/setup-vps.sh` — single VPS setup script, with its Python service embedded.
- `vps/telemetry.py` — readable source for the embedded service.
- `vps/test_telemetry.py` — accounting, API, guard and embedding tests.
- `client/` — React/Tauri application and Xray download helper.

## VPS setup

Use a fresh Ubuntu 22.04 or Debian 12 VPS with systemd. The script installs
packages and downloads/runs the pinned official Xray installer, which downloads
Xray and geodata from upstream. Review the script first; it changes systemd,
sysctl, and potentially UFW rules. It refuses to overwrite an existing,
unmanaged Xray configuration. Back up your server and keep a provider console
available. TCP 443 must be free.

Copy `vps/setup-vps.sh` to the VPS, then from the directory containing it run:

```bash
read -r -p 'Public IPv4 address: ' SERVER_IP
sudo env SERVER_IP="$SERVER_IP" bash ./setup-vps.sh
```

It picks the default-route interface; if that is not the provider-billed
interface, pass `INTERFACE` explicitly using `sudo env SERVER_IP="$SERVER_IP"
INTERFACE=... bash ./setup-vps.sh`. The HTTPS API uses port 8443 by default;
set `API_PORT` on first install to choose another. Subsequent runs must use the
same values. The script does not enable UFW or open ports. Permit inbound TCP
443 and the API port in your provider firewall and any host firewall; restrict
the API port to your own public IP where possible. Preserve SSH access before
making firewall changes. Avoid exposing the API to the public Internet when a
restricted management network is available.

The installer prints the VLESS URI, token, API URL, and PEM certificate. Copy
them securely; the URI and token are credentials. The certificate must be
pasted into the desktop app to authenticate the self-signed API. Do not disable
TLS verification. To show them again without reinstalling, run `sudo bash setup-vps.sh --show`
from the directory containing the script. Settings and the certificate are
also available to root in `/etc/cybertunnel/`. API credentials and the Xray configuration should not be
shared or committed. On a new vnStat installation, accounting may take time to
appear; until it does the guard stops Xray and the API can return 503.

Useful diagnostics:

```bash
sudo systemctl status cybertunnel-api cybertunnel-guard.timer xray
sudo journalctl -u cybertunnel-guard -u cybertunnel-api -u xray -n 100 --no-pager
sudo vnstat --json m
```

## Build on Windows

Install Node.js 20 or newer, Rust (MSVC target), Microsoft C++ Build Tools and
WebView2 as described in the Tauri v2 Windows prerequisites. From PowerShell
in the `client` directory:

```powershell
npm ci
.\prepare-xray.ps1
npm run tauri -- build
```

The helper downloads the Windows x64 Xray release and checks a pinned SHA-256
before placing `xray.exe` and its bundled `wintun.dll` in the Tauri bundle. The NSIS installer is written
under `src-tauri\target\release\bundle\nsis`. For development, after running
the helper, use `npm run tauri -- dev`. This build has not been verified on a
Windows machine in this environment.

In the application, open **Connection profile**, paste the URI, API URL, token,
and complete certificate PEM printed by the server, choose a connection mode,
then choose **Done** and start the connection from Overview. The app requests
administrator access on startup because TUN mode must create an adapter and
change routes and DNS. Only use TUN mode if you are comfortable recovering
Windows network settings. TUN routes IPv4 and IPv6 via Xray and uses Xray's
Windows Filtering Platform DNS/misconfiguration leak filters while Xray runs.
This has not been verified on a real machine. Verify your public IP and DNS
(including IPv6) before relying on it. **There is no persistent kill switch:**
the filters are removed when Xray exits, and traffic can bypass the tunnel.
Xray is forcibly terminated on disconnect, so interrupted cleanup can leave
network settings requiring manual repair; Xray may remain running after an app
crash. Other VPNs, LAN access, captive portals and virtualization can conflict
with TUN mode. Proxy mode routes only applications configured to use HTTP proxy
`127.0.0.1:17890`. Process-based split tunneling, strict kill switch, live
traffic-speed measurement, ICMP ping, tray, and crash recovery are not implemented.
The Test Server button measures one TCP handshake via the current system route;
it does not verify VPN authentication or measure bandwidth. The status
means only that the local Xray process is running, not that the remote tunnel is
reachable. A temporary `xray-session.json` profile is written to the app's
user data directory. Credentials are not intentionally persisted by the UI,
but OS memory/swap and an abnormal exit may retain sensitive data.

GitHub Actions builds the Windows NSIS installer for branch pushes. Find the
`CyberTunnel-Windows-x64-installer` artifact in the run for this branch under
the repository's **Actions** tab. This is an unsigned test build, not a verified
release.

## Tests

```bash
python3 -m unittest discover -s vps -v
bash -n vps/setup-vps.sh
cd client && npm ci && npm run build
```

These checks do not exercise systemd, real networking, the installer, or the
Windows/Rust application.

## Important limits

- The 495 GB cutoff is **not a hard billing cap**. vnStat updates and the
  60-second timer lag, other processes consume traffic, provider accounting
  may differ, and stopping Xray cannot stop other services. Use a
  provider-enforced cap to guarantee against overages. The counter is decimal
  GB, RX + TX, for one selected interface and a calendar month in server time.
- The guard stops Xray at the threshold and attempts a tagged UFW deny rule
  only when UFW is already active. It restarts Xray after the monthly counter
  resets. Manually starting Xray bypasses the guard until the next check.
  The firewall rule can affect other services on port 443.
- REALITY and an ad-domain blocklist do not guarantee censorship resistance,
  disguise from all DPI, or a particular bandwidth saving. Encrypted DNS and
  IP-only connections can evade domain blocking.
- No idle memory target has been measured or guaranteed. The app is not an
  audited security product and does not enforce application confinement.
