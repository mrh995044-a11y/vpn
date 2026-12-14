'use strict';
// Starts a private Xray instance as an ordinary Pterodactyl process.
const fs = require('node:fs');
const path = require('node:path');
const net = require('node:net');
const crypto = require('node:crypto');
const {spawn, execFileSync} = require('node:child_process');

const ROOT = __dirname;
const DATA = path.join(ROOT, 'cybertunnel-data');
const SETTINGS = path.join(ROOT, 'server-settings.json');
const CORE = path.join(ROOT, 'xray');

function stop(message) {
  console.error(`CyberTunnel: ${message}`);
  process.exit(1);
}
function savePrivate(file, data) {
  fs.writeFileSync(file, data, {mode: 0o600});
  fs.chmodSync(file, 0o600);
}

let config;
try { config = JSON.parse(fs.readFileSync(SETTINGS, 'utf8')); }
catch { stop('Cannot read server-settings.json. Check that the file exists and is valid JSON.'); }
const host = typeof config.public_host === 'string' ? config.public_host.trim() : '';
const envPort = process.env.SERVER_PORT || '';
const port = Number(config.port || envPort);
if (!host || !(net.isIP(host) === 4 || /^(?=.{1,253}$)(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?\.)*[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?$/.test(host))) {
  stop('Set public_host in server-settings.json to the public hostname or IPv4 shown in the Network tab.');
}
if (!Number.isInteger(port) || port < 1 || port > 65535) {
  stop('Set port in server-settings.json to your allocated TCP port, or leave it 0 if SERVER_PORT is provided.');
}
if (envPort && Number(envPort) !== port) {
  stop('The configured port differs from SERVER_PORT. Use only the TCP port allocated to this server.');
}
if (process.platform !== 'linux' || process.arch !== 'x64') {
  stop(`This package requires Linux x86-64; detected ${process.platform}/${process.arch}.`);
}
try {
  fs.chmodSync(CORE, 0o700);
  fs.mkdirSync(DATA, {recursive: true, mode: 0o700});
  fs.chmodSync(DATA, 0o700);
} catch (e) { stop(`Cannot prepare Xray files: ${e.message}`); }

const credentialsFile = path.join(DATA, 'credentials.json');
let credentials;
if (fs.existsSync(credentialsFile)) {
  try { credentials = JSON.parse(fs.readFileSync(credentialsFile, 'utf8')); }
  catch { stop('Existing credentials are unreadable. Restore your backup; they were not replaced.'); }
  if (!credentials.uuid || !credentials.privateKey || !credentials.publicKey || !credentials.shortId) {
    stop('Existing credentials are incomplete. Restore your backup; they were not replaced.');
  }
} else {
  let output;
  try { output = execFileSync(CORE, ['x25519'], {encoding: 'utf8', timeout: 10000}); }
  catch { stop('Could not generate Xray keys. Check that the package matches your server architecture.'); }
  const privateKey = output.match(/^Private\s*Key:\s*(\S+)/im)?.[1];
  const publicKey = output.match(/^(?:Password \(PublicKey\)|Public\s*Key):\s*(\S+)/im)?.[1];
  if (!privateKey || !publicKey) stop('Could not parse the Xray key pair.');
  credentials = {uuid: crypto.randomUUID(), privateKey, publicKey, shortId: crypto.randomBytes(8).toString('hex')};
  try { savePrivate(credentialsFile, JSON.stringify(credentials, null, 2) + '\n'); }
  catch (e) { stop(`Cannot save credentials: ${e.message}`); }
}
const sni = 'www.microsoft.com';
const server = {
  log: {loglevel: 'warning'},
  inbounds: [{listen: '0.0.0.0', port, protocol: 'vless',
    settings: {clients: [{id: credentials.uuid, flow: 'xtls-rprx-vision'}], decryption: 'none'},
    streamSettings: {network: 'tcp', security: 'reality', realitySettings: {
      show: false, dest: `${sni}:443`, serverNames: [sni],
      privateKey: credentials.privateKey, shortIds: [credentials.shortId]
    }}
  }],
  outbounds: [{protocol: 'freedom', tag: 'direct'}]
};
const params = new URLSearchParams({type:'tcp',security:'reality',pbk:credentials.publicKey,fp:'chrome',sni,sid:credentials.shortId,flow:'xtls-rprx-vision'});
const uri = `vless://${credentials.uuid}@${host}:${port}?${params.toString()}#CyberTunnel`;
const xrayConfig = path.join(DATA, 'xray-config.json');
try {
  savePrivate(xrayConfig, JSON.stringify(server, null, 2) + '\n');
  savePrivate(path.join(DATA, 'vless-uri.txt'), uri + '\n');
  execFileSync(CORE, ['run', '-test', '-config', xrayConfig], {stdio: 'pipe', timeout: 15000});
} catch (e) { stop(`Could not create or validate Xray config: ${e.message}`); }
console.log(`CyberTunnel: starting Xray on TCP port ${port}.`);
console.log('CyberTunnel: in Files, open cybertunnel-data/vless-uri.txt and copy the profile privately.');
console.log('CyberTunnel: this container has no quota guard, telemetry API, or host kernel tuning.');
const child = spawn(CORE, ['run', '-config', xrayConfig], {stdio: 'inherit'});
child.on('error', (error) => stop(`Cannot start Xray: ${error.message}`));
child.on('exit', (code, signal) => {
  if (signal) console.log(`CyberTunnel: Xray stopped (${signal}).`);
  process.exit(code === null ? 0 : code);
});
for (const signal of ['SIGTERM', 'SIGINT']) {
  process.on(signal, () => { if (!child.killed) child.kill(signal); });
}
