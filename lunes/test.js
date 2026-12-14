'use strict';
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cybertunnel-test-'));
for (const file of ['index.js', 'xray']) fs.copyFileSync(path.join(__dirname, file), path.join(dir, file));
fs.writeFileSync(path.join(dir, 'server-settings.json'), JSON.stringify({public_host:'example.com',port: 23101}));
let child;
let finished = false;
const timeout = setTimeout(() => finish(new Error('timed out waiting for Xray to start')), 15000);
function finish(error) {
  if (finished) return;
  finished = true;
  clearTimeout(timeout);
  if (child && !child.killed) child.kill('SIGTERM');
  if (error) { console.error(error); process.exitCode = 1; }
  else console.log('Container smoke test passed.');
}
child = spawn(process.execPath, ['index.js'], {cwd:dir, env: {...process.env, SERVER_PORT:'23101'}});
let output = '';
child.stdout.on('data', (chunk) => {
  output += chunk;
  if (!output.includes('starting Xray')) return;
  try {
    const uri = fs.readFileSync(path.join(dir, 'cybertunnel-data/vless-uri.txt'), 'utf8').trim();
    const cfg = JSON.parse(fs.readFileSync(path.join(dir, 'cybertunnel-data/xray-config.json'), 'utf8'));
    assert.match(uri, /^vless:\/\//);
    assert.ok(uri.includes('@example.com:23101?'));
    assert.equal(cfg.inbounds[0].port, 23101);
    assert.equal(cfg.inbounds[0].streamSettings.security, 'reality');
    setTimeout(() => { if (child.exitCode === null) finish(); else finish(new Error('Xray exited immediately')); }, 500);
  } catch (e) { finish(e); }
});
child.stderr.on('data', c => { output += c; });
child.on('exit', (code) => { if (!finished) finish(new Error(`exited early (${code}): ${output}`)); });
