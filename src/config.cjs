const { app } = require('electron');
const fs = require('node:fs');
const path = require('node:path');

const DEFAULT_SERVER = 'https://app.passtuck.com';

const file = () => path.join(app.getPath('userData'), 'config.json');

function envServer() {
  return process.env.PASSTUCK_SERVER_URL || process.env.VAULT_SERVER_URL || '';
}

function readJson(target, fallback) {
  try {
    return JSON.parse(fs.readFileSync(target, 'utf8'));
  } catch {
    return fallback;
  }
}

async function writeJson(target, value) {
  await fs.promises.mkdir(path.dirname(target), { recursive: true });
  const tmp = `${target}.${process.pid}.tmp`;
  await fs.promises.writeFile(tmp, JSON.stringify(value, null, 2));
  await fs.promises.rename(tmp, target);
}

function normalizeServer(value) {
  const u = new URL(String(value));
  const local = ['localhost', '127.0.0.1', '[::1]'].includes(u.hostname);
  if (u.protocol !== 'https:' && !(u.protocol === 'http:' && local)) {
    throw new Error('A remote server must use https://');
  }
  return u.origin;
}

let current = null;

function load() {
  const stored = readJson(file(), {});
  current = {
    apiBase: DEFAULT_SERVER,
    autoUpdate: true,
    ...stored,
  };
  if (envServer()) current.apiBase = envServer();
  return current;
}

function get() {
  return current ?? load();
}

async function update(patch) {
  const stored = readJson(file(), {});
  const next = { ...stored, ...patch };
  await writeJson(file(), next);
  current = { ...get(), ...patch };
  return current;
}

module.exports = { DEFAULT_SERVER, get, load, update, normalizeServer, readJson, writeJson };
