import datetime
import json
import unittest
from unittest.mock import patch
import telemetry


class AccountingTests(unittest.TestCase):
    def result(self, months):
        class Result:
            stdout = json.dumps({'interfaces': [{'name': 'eth0', 'traffic': {'month': months}}]})
        return Result()

    @patch('telemetry.subprocess.run')
    def test_month_and_decimal_bytes(self, run):
        run.return_value = self.result([{'date': {'year': 2026, 'month': 12}, 'rx': 100, 'tx': 200}])
        self.assertEqual(telemetry.monthly_bytes('eth0', datetime.datetime(2026, 12, 1)), 300)

    @patch('telemetry.subprocess.run')
    def test_missing_month_fails_closed(self, run):
        run.return_value = self.result([])
        with self.assertRaises(ValueError):
            telemetry.monthly_bytes('eth0', datetime.datetime(2026, 12, 1))

    @patch('telemetry.subprocess.run')
    def test_negative_counter_rejected(self, run):
        run.return_value = self.result([{'date': {'year': 2026, 'month': 12}, 'rx': -1, 'tx': 200}])
        with self.assertRaises(ValueError):
            telemetry.monthly_bytes('eth0', datetime.datetime(2026, 12, 1))

class GuardTests(unittest.TestCase):
    def setUp(self):
        import tempfile
        from pathlib import Path
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / 'settings.json').write_text(json.dumps({'interface': 'eth0'}))
        self.root_patch = patch.object(telemetry, 'ROOT', self.root)
        self.root_patch.start()
        self.addCleanup(self.root_patch.stop)

    @patch('telemetry.command')
    @patch('telemetry.monthly_bytes', return_value=495_000_000_000)
    def test_cutoff_stops_xray(self, usage, command):
        from types import SimpleNamespace
        command.return_value = SimpleNamespace(stdout='')
        telemetry.guard()
        self.assertEqual((self.root / 'status').read_text().strip(), 'LOCKED')
        command.assert_any_call('systemctl', 'stop', 'xray.service', check=False)

    @patch('telemetry.command')
    @patch('telemetry.monthly_bytes', side_effect=ValueError('no data'))
    def test_accounting_failure_stops_xray(self, usage, command):
        from types import SimpleNamespace
        command.return_value = SimpleNamespace(stdout='')
        telemetry.guard()
        self.assertEqual((self.root / 'status').read_text().strip(), 'LOCKED')
        command.assert_any_call('systemctl', 'stop', 'xray.service', check=False)

    @patch('telemetry.command')
    @patch('telemetry.monthly_bytes', return_value=10)
    def test_failed_start_remains_locked(self, usage, command):
        from types import SimpleNamespace
        import subprocess
        def run(*args, **kwargs):
            if args[:2] == ('systemctl', 'start'):
                raise subprocess.CalledProcessError(1, args)
            return SimpleNamespace(stdout='')
        command.side_effect = run
        with self.assertRaises(subprocess.CalledProcessError):
            telemetry.guard()
        self.assertEqual((self.root / 'status').read_text().strip(), 'LOCKED')


class ApiTests(unittest.TestCase):
    def setUp(self):
        import tempfile
        import threading
        from pathlib import Path
        from http.server import ThreadingHTTPServer
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name)
        (root / 'settings.json').write_text(json.dumps({'token': 'secret'}))
        root_patch = patch.object(telemetry, 'ROOT', root)
        root_patch.start()
        self.addCleanup(root_patch.stop)
        self.server = ThreadingHTTPServer(('127.0.0.1', 0), telemetry.Handler)
        thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

    def request(self, token=None):
        import http.client
        conn = http.client.HTTPConnection('127.0.0.1', self.server.server_port, timeout=2)
        self.addCleanup(conn.close)
        conn.request('GET', '/quota', headers={'Authorization': 'Bearer ' + token} if token else {})
        response = conn.getresponse()
        return response.status, response.read()

    def test_missing_token_rejected(self):
        self.assertEqual(self.request()[0], 401)
        self.assertEqual(self.request('wrong')[0], 401)

    @patch('telemetry.read_status', return_value={'status': 'ACTIVE', 'used_gb': 12})
    def test_valid_token_gets_json(self, read_status):
        status, body = self.request('secret')
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body)['used_gb'], 12)

    @patch('telemetry.read_status', side_effect=ValueError('no data'))
    def test_unavailable_accounting_returns_locked(self, read_status):
        status, body = self.request('secret')
        self.assertEqual(status, 503)
        self.assertEqual(json.loads(body)['status'], 'LOCKED')


class InstallerTests(unittest.TestCase):
    def test_embedded_telemetry_matches_source(self):
        from pathlib import Path
        root = Path(__file__).parent
        script = (root / 'setup-vps.sh').read_text()
        prefix = "cat > /usr/local/lib/cybertunnel/telemetry.py <<'CYBERTUNNEL_PY'\n"
        embedded = script.split(prefix, 1)[1].split('CYBERTUNNEL_PY\n', 1)[0]
        self.assertEqual(embedded, (root / 'telemetry.py').read_text())


if __name__ == '__main__':
    unittest.main()
