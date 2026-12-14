CYBERTUNNEL - PTERODACTYL CONTAINER PACKAGE (EXPERIMENTAL)

This is a Node.js / Linux x86-64 application, not the root VPS installer.
It runs Xray as your container user. It needs one public allocated TCP port and
outbound access to www.microsoft.com:443. The Node image must include Node 18+
and allow executing the bundled Linux binary. REALITY support and connectivity
vary with provider networking. This has not been tested on a Lunes Host server.
Lunes Host's published terms prohibit proxy-related services; ask the host
whether it permits this use before deploying.

1. In the panel, stop your server. Back up existing server files first.
2. Upload this ZIP in Files to your server root and use the panel's Unarchive
   or Extract action. The files index.js, xray and server-settings.json must
   be directly in the server root, not nested in another folder.
3. In Files, edit server-settings.json. Set public_host to the public hostname
   shown in Network and port to the number shown there. For example:
   {"public_host":"server.example.com","port":12345}
   Use your own allocated hostname and port. Do not use the SFTP port or an
   arbitrary unallocated port. If SERVER_PORT is supplied by the panel, the
   configured port must match it; alternatively leave port as 0 to use it.
4. In Startup, select a Node.js egg or image with Node 18 or newer. Set the
   JavaScript file to index.js, or if your panel lets you edit the startup
   command directly, use: node index.js
   Do not put VPS installation commands into the startup command.
5. Start the server in Console. After it starts, go to Files and open
   cybertunnel-data/vless-uri.txt. Copy the full line privately into your
   VLESS-compatible client. Do not share it in public or commit it to GitHub.
6. Test connectivity. Running is not proof that the network or VPN works. If
   it fails, check the correct host/port, provider permissions, outbound access,
   and the Console error. A VPS installer requiring root, apt, and systemd will
   NOT run inside this package or an ordinary Pterodactyl game container.

Data in cybertunnel-data contains SECRET credentials. Preserve the folder
privately to keep the same profile across restarts; deleting it generates new
credentials and invalidates your old profile. Anyone with the profile can use
this server. The hosting provider and panel administrators can access files and
logs. Node settings and this folder remain accessible in the panel.

There is no telemetry API, per-user quota, reliable monthly quota guard,
server-side ad blocker, speed guarantee or host kernel tuning. Traffic is
subject to the host's terms and limits. A VPN does not create free mobile data.
This application has not been audited, and the Windows client TUN mode has no
persistent kill switch. If your client exposes telemetry fields, leave them
empty for this package. The server does not provide them.
