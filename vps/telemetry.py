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
