#!/usr/bin/env bash
# CyberTunnel VPS setup. Run as root on a fresh Ubuntu 22.04 / Debian 12 VPS.
set -Eeuo pipefail
umask 077
[[ $EUID == 0 ]] || { echo 'Run as root.' >&2; exit 1; }
STATE=/etc/cybertunnel
CONFIG=/usr/local/etc/xray/config.json
print_summary() {
  python3 - "$STATE/settings.json" "$STATE/api.crt" <<'PY'
import json,sys,urllib.parse
s=json.load(open(sys.argv[1]))
q=urllib.parse.urlencode({'type':'tcp','security':'reality','pbk':s['public_key'],'fp':'chrome','sni':'www.microsoft.com','sid':s['short_id'],'flow':'xtls-rprx-vision'})
print('\n=== CyberTunnel ===')
print('Server IP:', s['server_ip'])
print('API URL: https://%s:%d/quota' % (s['server_ip'],s['api_port']))
print('API token:',s['token'])
print('Profile: vless://%s@%s:443?%s#CyberTunnel' % (s['uuid'],s['server_ip'],q))
print('API certificate (copy the entire PEM into the client):')
print(open(sys.argv[2]).read())
print('Open TCP 443 and the API port in your cloud firewall and, if enabled, UFW.')
print('Keep the token and profile secret. Billing may exceed the threshold between checks.')
PY
}
if [[ ${1:-} == --show && $# == 1 ]]; then
  [[ -r $STATE/settings.json && -r $STATE/api.crt ]] || { echo 'CyberTunnel credentials not found. Install first.' >&2; exit 1; }
  print_summary
  exit 0
fi
[[ $# == 0 ]] || { echo 'Usage: sudo env SERVER_IP=<public-ipv4> bash setup-vps.sh  OR  sudo bash setup-vps.sh --show' >&2; exit 1; }
. /etc/os-release
[[ ${ID:-} == ubuntu && ${VERSION_ID:-} == 22.04 || ${ID:-} == debian && ${VERSION_ID:-} == 12 ]] || { echo 'Requires Ubuntu 22.04 or Debian 12.' >&2; exit 1; }
SERVER_IP=${SERVER_IP:-}
[[ -n $SERVER_IP ]] || { echo 'Set SERVER_IP to the public IPv4 address (e.g. sudo SERVER_IP=203.0.113.1 bash setup-vps.sh).' >&2; exit 1; }
python3 - "$SERVER_IP" <<'PY'
import ipaddress, sys
if ipaddress.ip_address(sys.argv[1]).version != 4: raise SystemExit('SERVER_IP must be an IPv4 address')
PY
INTERFACE=${INTERFACE:-$(ip -4 route show default | awk 'NR==1 {print $5}')}
[[ -n $INTERFACE && -d /sys/class/net/$INTERFACE ]] || { echo 'Set INTERFACE to a valid network interface.' >&2; exit 1; }
API_PORT=${API_PORT:-8443}
[[ $API_PORT =~ ^[0-9]+$ ]] && (( API_PORT >= 1024 && API_PORT <= 65535 && API_PORT != 443 )) || { echo 'Invalid API_PORT.' >&2; exit 1; }
if [[ -e $CONFIG && ! -e $STATE/settings.json ]]; then
  echo 'Existing Xray configuration detected; refusing to overwrite it.' >&2; exit 1
fi
if [[ -e $STATE/settings.json ]]; then
  python3 - "$STATE/settings.json" "$SERVER_IP" "$INTERFACE" "$API_PORT" <<'PY'
import json,sys
s=json.load(open(sys.argv[1]))
if (s['server_ip'],s['interface'],str(s['api_port'])) != tuple(sys.argv[2:]):
    raise SystemExit('Existing settings differ; use the original SERVER_IP, INTERFACE and API_PORT.')
PY
fi
# Do not take over a port that is already in use on a new installation.
if [[ ! -e $STATE/settings.json ]] && command -v ss >/dev/null 2>&1; then
  for port in 443 "$API_PORT"; do
    if ss -H -ltn | awk '{print $4}' | grep -E ":${port}$" >/dev/null; then
      echo "TCP port $port is already in use. Stop the conflicting service or use a fresh VPS." >&2
      exit 1
    fi
  done
fi
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y curl ca-certificates unzip openssl python3 vnstat ufw iproute2
systemctl enable --now vnstat
mkdir -p "$STATE" /usr/local/lib/cybertunnel
chmod 700 "$STATE"
if ! command -v xray >/dev/null; then
  tmp=$(mktemp)
  trap 'rm -f "$tmp"' EXIT
  curl -fL --retry 3 'https://github.com/XTLS/Xray-install/raw/9d3ad49a3294d4c1d042f1fb6a16360b4d1befd1/install-release.sh' -o "$tmp"
  bash "$tmp" install
  rm -f "$tmp"
  trap - EXIT
fi
systemctl disable --now xray.service || true
cat > /usr/local/lib/cybertunnel/telemetry.py <<'CYBERTUNNEL_PY'
#!/usr/bin/env python3
"""CyberTunnel quota accounting and authenticated HTTPS telemetry."""
import datetime
import hmac
import json
import os
import ssl
import subprocess
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(os.environ.get('CYBERTUNNEL_STATE', '/etc/cybertunnel'))
LIMIT = 500_000_000_000
CUTOFF = 495_000_000_000


def settings():
    return json.loads((ROOT / 'settings.json').read_text())


def monthly_bytes(interface, now=None):
    result = subprocess.run(['vnstat', '--json', 'm', '-i', interface], check=True,
                            capture_output=True, text=True, timeout=15)
    data = json.loads(result.stdout)
    now = now or datetime.datetime.now()
    interfaces = data.get('interfaces', [])
    match = next((x for x in interfaces if x.get('name') == interface), None)
    if match is None:
        raise ValueError('vnstat did not return the configured interface')
    months = match.get('traffic', {}).get('month', [])
    for month in months:
        date = month.get('date', {})
        if date.get('year') == now.year and date.get('month') == now.month:
            rx, tx = month['rx'], month['tx']
            if not isinstance(rx, int) or not isinstance(tx, int) or rx < 0 or tx < 0:
                raise ValueError('invalid vnstat counters')
            return rx + tx
    raise ValueError('vnstat has no record for the current month')


def read_status():
    conf = settings()
    used = monthly_bytes(conf['interface'])
    # State is authoritative: traffic below the threshold is not ACTIVE until
    # the guard has successfully started Xray and removed its deny rule.
    state = (ROOT / 'status').read_text().strip()
    active = command('systemctl', 'is-active', '--quiet', 'xray.service', check=False).returncode == 0
    return {'used_gb': round(used / 1e9, 3), 'limit_gb': 500,
            'remaining_gb': round(max(0, LIMIT - used) / 1e9, 3),
            'reset_day': 1,
            'status': 'ACTIVE' if used < CUTOFF and state == 'ACTIVE' and active else 'LOCKED'}


def command(*args, check=True):
    return subprocess.run(args, check=check, capture_output=True, text=True, timeout=30)


def guard():
    conf = settings()
    try:
        used = monthly_bytes(conf['interface'])
        locked = used >= CUTOFF
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, json.JSONDecodeError) as exc:
        print('Accounting unavailable; locking tunnel:', exc, file=sys.stderr)
        locked = True
    status = ROOT / 'status'
    if locked:
        status.write_text('LOCKED\n')
        command('systemctl', 'stop', 'xray.service', check=False)
        # This deny is useful only if UFW is active. Stopping Xray is the primary guard.
        rules = command('ufw', 'status', check=False).stdout
        if 'Status: active' in rules and 'cybertunnel-quota' not in rules:
            command('ufw', 'insert', '1', 'deny', '443/tcp', 'comment', 'cybertunnel-quota', check=False)
        return
    # Leave a fail-closed state if any of the following commands fail.
    status.write_text('LOCKED\n')
    # Delete only our own numbered rule; never delete an administrator's rule.
    rules = command('ufw', 'status', 'numbered', check=False).stdout.splitlines()
    import re
    for line in reversed(rules):
        if 'cybertunnel-quota' in line:
            match = re.match(r'\[\s*(\d+)\]', line)
            if match:
                command('ufw', '--force', 'delete', match.group(1))
    command('systemctl', 'start', 'xray.service')
    status.write_text('ACTIVE\n')


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        token = settings()['token']
        auth = self.headers.get('Authorization', '')
        if not hmac.compare_digest(auth, 'Bearer ' + token):
            self.send_response(401)
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        if self.path != '/quota':
            self.send_error(404)
            return
        try:
            body = json.dumps(read_status()).encode()
        except (OSError, ValueError, KeyError, subprocess.SubprocessError):
            body = json.dumps({'error': 'accounting unavailable', 'status': 'LOCKED'}).encode()
            self.send_response(503)
        else:
            self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Cache-Control', 'no-store')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, fmt, *args):
        # Never log headers or tokens.
        sys.stderr.write('%s - %s\n' % (self.address_string(), fmt % args))


def serve():
    conf = settings()
    server = ThreadingHTTPServer(('0.0.0.0', conf['api_port']), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(str(ROOT / 'api.crt'), str(ROOT / 'api.key'))
    server.socket = context.wrap_socket(server.socket, server_side=True)
    server.serve_forever()


if __name__ == '__main__':
    if len(sys.argv) != 2 or sys.argv[1] not in ('guard', 'serve'):
        raise SystemExit('usage: telemetry.py guard|serve')
    {'guard': guard, 'serve': serve}[sys.argv[1]]()
CYBERTUNNEL_PY
chmod 755 /usr/local/lib/cybertunnel/telemetry.py
if [[ ! -f $STATE/settings.json ]]; then
  keys=$(xray x25519)
  PRIVATE_KEY=$(printf '%s\n' "$keys" | sed -n 's/^Private[Kk]ey: *//p')
  PUBLIC_KEY=$(printf '%s\n' "$keys" | sed -n -e 's/^Password (PublicKey): *//p' -e 's/^Public[Kk]ey: *//p')
  [[ -n $PRIVATE_KEY && -n $PUBLIC_KEY ]] || { echo 'Could not parse Xray keys.' >&2; exit 1; }
  UUID=$(xray uuid)
  SHORT_ID=$(openssl rand -hex 8)
  TOKEN=$(openssl rand -hex 32)
  export SERVER_IP INTERFACE API_PORT PRIVATE_KEY PUBLIC_KEY UUID SHORT_ID TOKEN STATE CONFIG
  mkdir -p "$(dirname "$CONFIG")"
  python3 - <<'PY'
import json, os
s = {k.lower(): os.environ[k] for k in ('SERVER_IP','INTERFACE','TOKEN','UUID','SHORT_ID','PUBLIC_KEY')}
s['api_port'] = int(os.environ['API_PORT'])
with open(os.environ['STATE'] + '/settings.json', 'w') as f: json.dump(s, f)
c = {'log': {'loglevel': 'warning'}, 'inbounds': [{'listen':'0.0.0.0','port':443,'protocol':'vless', 'settings':{'clients':[{'id':s['uuid'],'flow':'xtls-rprx-vision'}],'decryption':'none'},'streamSettings':{'network':'tcp','security':'reality','realitySettings':{'show':False,'dest':'www.microsoft.com:443','serverNames':['www.microsoft.com'],'privateKey':os.environ['PRIVATE_KEY'],'shortIds':[s['short_id']]}},'sniffing':{'enabled':True,'destOverride':['http','tls','quic']}}], 'outbounds':[{'protocol':'freedom','tag':'direct'}, {'protocol':'blackhole','tag':'block'}], 'routing':{'domainStrategy':'AsIs','rules':[{'type':'field','domain':['geosite:category-ads-all'],'outboundTag':'block'}]}}
with open(os.environ['CONFIG'], 'w') as f: json.dump(c, f, indent=2)
PY
  echo LOCKED > "$STATE/status"
fi
# Grant only the Xray service group access to its configuration.
XRAY_GROUP=$(systemctl show xray.service -p Group --value)
if [[ -z $XRAY_GROUP ]]; then
  XRAY_USER=$(systemctl show xray.service -p User --value)
  XRAY_GROUP=$(id -gn "${XRAY_USER:-root}")
fi
getent group "$XRAY_GROUP" >/dev/null || { echo 'Cannot determine Xray service group.' >&2; exit 1; }
chown "root:$XRAY_GROUP" "$CONFIG"
chmod 640 "$CONFIG"
if [[ ! -s $STATE/api.key || ! -s $STATE/api.crt ]]; then
  openssl req -x509 -newkey rsa:3072 -sha256 -nodes -days 3650 -keyout "$STATE/api.key" -out "$STATE/api.crt" -subj '/CN=CyberTunnel telemetry' -addext "subjectAltName=IP:$SERVER_IP" >/dev/null 2>&1
fi
xray run -test -config "$CONFIG"
cat > /etc/sysctl.d/99-cybertunnel.conf <<'EOF'
net.core.default_qdisc=fq
net.ipv4.tcp_congestion_control=bbr
net.core.rmem_max=67108864
net.core.wmem_max=67108864
net.ipv4.tcp_fastopen=3
net.ipv4.tcp_mtu_probing=1
EOF
sysctl --system >/dev/null || echo 'Warning: one or more sysctl settings could not be applied.' >&2
cat > /etc/systemd/system/cybertunnel-guard.service <<'EOF'
[Unit]
Description=CyberTunnel quota guard
After=network-online.target vnstat.service
Wants=network-online.target
[Service]
Type=oneshot
ExecStart=/usr/bin/python3 /usr/local/lib/cybertunnel/telemetry.py guard
EOF
cat > /etc/systemd/system/cybertunnel-guard.timer <<'EOF'
[Unit]
Description=Run CyberTunnel quota guard every minute
[Timer]
OnBootSec=10s
OnUnitActiveSec=60s
Unit=cybertunnel-guard.service
[Install]
WantedBy=timers.target
EOF
cat > /etc/systemd/system/cybertunnel-api.service <<'EOF'
[Unit]
Description=CyberTunnel quota API
After=network-online.target vnstat.service
Wants=network-online.target
[Service]
Type=simple
ExecStart=/usr/bin/python3 /usr/local/lib/cybertunnel/telemetry.py serve
Restart=on-failure
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ReadOnlyPaths=/etc/cybertunnel
[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable --now cybertunnel-api.service cybertunnel-guard.timer
systemctl start cybertunnel-guard.service
print_summary
