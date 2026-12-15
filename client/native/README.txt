CYBERTUNNEL NATIVE - STEP-BY-STEP GUIDE
======================================

This is an experimental, unsigned Windows x64 desktop application written in
Rust using egui. The separate bundled Xray executable provides the VPN/proxy
protocol and is not written in Rust. It has not been audited or tested end to
end on your VPS. No specific memory usage, connection speed, or uptime is
promised. There is no persistent kill switch.

A. PREPARE THE WINDOWS APP
1. Download and extract the ZIP. Keep cybertunnel-native.exe, xray.exe and
   wintun.dll in the same extracted folder. Do not run the app inside the ZIP.
2. Keep that folder protected from untrusted users: the app requests Windows
   administrator privileges. Double-click cybertunnel-native.exe and approve
   the Windows administrator prompt only if you trust the files and source.
3. Select How to connect in the left sidebar for an in-app guide. The Smooth
   animations checkbox can turn motion off to reduce CPU/GPU redraws.

B. SET UP YOUR VPS
4. You need a fresh Debian 12 or Ubuntu 22.04 VPS, public IPv4, SSH root/sudo,
   internet access, and free inbound TCP ports 443 and 8443. A Pterodactyl
   game-server panel is not a VPS root shell. Check your provider allows VPNs.
5. Upload setup-vps.sh to the VPS over SFTP/SCP. In an SSH terminal, go to the
   upload directory and run these commands separately:

   read -r -p 'VPS public IPv4: ' SERVER_IP
   sudo env SERVER_IP="$SERVER_IP" bash ./setup-vps.sh

   If logged in as root and sudo is unavailable, omit sudo. The installer
   downloads Xray and dependencies from the internet. It makes system changes;
   read VPS-QUICKSTART.txt and back up your VPS before proceeding.
6. When installation ends, keep the displayed profile, API URL, token, and full
   PEM certificate private. To display them again from the same folder, run:

   sudo bash ./setup-vps.sh --show

   The installer does not open firewall ports. Allow TCP 443 and 8443 on the
   VPS/provider firewall; restrict the API port to trusted addresses if
   possible. Preserve SSH access before changing host firewall settings.

C. CONNECT
7. In the Windows app, select Connection profile. Select Device tunnel or HTTP
   proxy, paste the VLESS URI, and optionally paste all three telemetry values:
   the API URL, API token, and entire certificate (BEGIN through END). Leave
   all three blank if your server does not offer the CyberTunnel quota API.
8. Click Save profile. Open Overview and click the animated power core. The
   PROCESS RUNNING status means only that Xray is running, not that the remote
   VPN is working or secure. Check your public IP, IPv6 and DNS independently.
9. Test server measures one TCP handshake on the current network route; it does
   not measure Mbps or confirm VPN authentication. Repeat it to see real
   samples. To stop Xray, click the power core again.
10. With HTTP proxy, configure each supported application to use
    127.0.0.1:17890. The app does NOT change Windows system-proxy settings.
    TUN changes routes and DNS; test recovery before relying on it.

IMPORTANT SAFETY AND BILLING LIMITS
- No persistent kill switch exists. If Xray stops, traffic can bypass the VPN.
  Its temporary WFP filters are removed on exit. TUN and crash recovery are
  experimental; the app is not independently audited.
- A crash may leave Xray or a temporary file in %LOCALAPPDATA%\CyberTunnelNative.
  Keep your profile and token secret. Profile inputs are not saved by the app
  and must be re-entered after restarting.
- Process-based split tunneling, tray, live Mbps statistics and a strict kill
  switch are not implemented. This Windows x64 app does not work on Android;
  its OpenGL renderer needs compatible Windows graphics drivers.
- No VPN can guarantee 200 Mbps, low latency, free mobile data, an exemption
  from your package fair-use limits, or prevention of VPS overage. The 495 GB
  quota guard is a polling safeguard, not a hard billing cap. Confirm mobile
  VPN billing with your provider and use a provider-enforced usage cap.
