CYBERTUNNEL NATIVE - WINDOWS x64

This is the native Rust / egui desktop client. It bundles Xray-core and Wintun;
the VPN/proxy protocol engine is Xray, which is a separate executable, not Rust.
It is experimental, unsigned, and has not been audited or tested end to end
on your server. No specific memory use or speed is guaranteed. The Xray process
and graphics driver also consume memory. Use the Animate interface checkbox to
reduce redraws; this does not stop the Xray process.

INSTALL AND RUN
1. Extract ALL files from the ZIP into the same folder. Keep
   cybertunnel-native.exe, xray.exe and wintun.dll together. Do not run the
   executable directly inside the ZIP. Keep the application folder protected
   from untrusted users: the app requests Windows administrator privileges.
2. Launch cybertunnel-native.exe. Windows will ask for administrator permission
   because experimental TUN mode needs to change network routes.
3. Select Connection profile. Paste the VLESS/REALITY URI printed by the VPS.
   Choose Device tunnel (experimental) or HTTP proxy. The telemetry API URL,
   token, and complete PEM certificate are optional; enter all three only if
   your server provides them. Pterodactyl packages don't provide telemetry.
4. Save profile, return to Overview, and click the central power control.
   Process running means only that Xray is running; it does not prove the VPN
   is connected, authenticating, or secure. Use Test Server to measure one TCP
   handshake. This is not a download-speed test or VPN authentication test.
5. With HTTP proxy, configure each participating application to use
   127.0.0.1:17890. It does NOT automatically change the Windows system proxy.
   TUN attempts device-wide routing and changes routes/DNS. Verify your public
   IP, IPv6, and DNS, and test recovery before using it for sensitive traffic.

IMPORTANT SAFETY LIMITS
- There is no persistent kill switch. If Xray exits unexpectedly, Windows can
  send traffic outside the tunnel. WFP leak filters exist only while Xray runs.
  TUN routing, DNS, firewall interactions and crash recovery are not verified.
- A crash may leave an Xray process or a temporary session file in
  %LOCALAPPDATA%\CyberTunnelNative. Check and remove them if needed. Do not
  share the VLESS profile, token, session file, or private API credentials.
- Process-based split tunneling, per-app rules, tray, true throughput stats,
  persistent profiles and a strict kill switch are not implemented. Profile
  details are kept in app memory and must be re-entered after restarting.
- The Windows app is a normal native executable, not a signed NSIS installer.
  It does not work on Android. Older Windows systems or graphics drivers may
  lack the OpenGL support required by egui's renderer.
- No VPN can guarantee 200 Mbps, lower latency, free mobile data, exemption from
  package fair-use limits, or prevention of VPS overage charges. Confirm the
  mobile provider's current VPN and charging conditions.

VPS SETUP
The same ZIP includes setup-vps.sh and VPS-QUICKSTART.txt for a fresh Debian 12
or Ubuntu 22.04 VPS with root/sudo SSH. Upload them to the VPS, not Pterodactyl.
The installer downloads Xray and dependencies, so it requires internet access.
The polling quota guard is not a hard billing cap. See VPS-QUICKSTART.txt.
