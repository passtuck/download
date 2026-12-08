const { app, BrowserWindow, powerMonitor } = require('electron');
const log = require('electron-log/main');
const { autoUpdater } = require('electron-updater');
const pkg = require('../package.json');
const config = require('./config.cjs');
const ui = require('./ui.cjs');

const CHECK_EVERY_MS = 4 * 60 * 60 * 1000;
const FIRST_CHECK_DELAY_MS = 10 * 1000;
const RELEASES_URL = 'https://github.com/passtuck/download/releases/latest';

const signedMac = process.platform !== 'darwin' || Boolean(pkg.passtuck?.signed);

let state = { status: 'idle', version: null, percent: 0, error: null };
let manual = false;
let prompted = null;
let timer = null;
let checking = null;
const watchers = new Set();
let beforeInstall = () => {};

function supported() {
  if (!app.isPackaged && !process.env.PASSTUCK_FORCE_UPDATES) return false;
  if (process.env.PASSTUCK_DISABLE_UPDATES) return false;
  if (process.platform === 'linux' && !process.env.APPIMAGE && !hasPackageType()) return false;
  return true;
}

function hasPackageType() {
  try {
    return require('node:fs').existsSync(require('node:path').join(process.resourcesPath, 'package-type'));
  } catch {
    return false;
  }
}

function publicState() {
  return { ...state, current: app.getVersion(), supported: supported(), autoUpdate: config.get().autoUpdate !== false };
}

function setState(patch) {
  state = { ...state, ...patch };
  const snapshot = publicState();
  for (const fn of watchers) fn(snapshot);
  for (const win of BrowserWindow.getAllWindows()) {
    if (!win.isDestroyed()) win.webContents.send('desktop:update-state', snapshot);
  }
}

function promptRestart(version, reveal = false) {
  if (prompted === version && !reveal) return;
  prompted = version;
  ui.prompt({ kind: 'ready', version }, { reveal });
}

function promptDownload(version) {
  if (prompted === version) return;
  prompted = version;
  ui.prompt({ kind: 'available', version, url: RELEASES_URL });
}

function wire() {
  autoUpdater.logger = log;
  autoUpdater.autoDownload = signedMac;
  autoUpdater.autoInstallOnAppQuit = signedMac;
  autoUpdater.allowPrerelease = app.getVersion().includes('-');
  autoUpdater.fullChangelog = false;
  autoUpdater.disableWebInstaller = true;

  autoUpdater.on('checking-for-update', () => setState({ status: 'checking', error: null }));
  autoUpdater.on('update-not-available', () => {
    setState({ status: 'latest', version: null, percent: 0 });
    if (manual) {
      manual = false;
      ui.prompt({ kind: 'latest', version: app.getVersion() }, { reveal: true });
    }
  });
  autoUpdater.on('update-available', (info) => {
    setState({ status: signedMac ? 'downloading' : 'available', version: info.version, percent: 0 });
    if (!signedMac) {
      manual = false;
      promptDownload(info.version);
    }
  });
  autoUpdater.on('download-progress', (p) => setState({ status: 'downloading', percent: Math.round(p.percent) }));
  autoUpdater.on('update-downloaded', (info) => {
    manual = false;
    setState({ status: 'downloaded', version: info.version, percent: 100 });
    promptRestart(info.version);
  });
  autoUpdater.on('error', (err) => {
    log.warn('[updater]', err?.message ?? err);
    setState({ status: 'error', error: String(err?.message ?? err).split('\n')[0].slice(0, 300) });
    if (manual) {
      manual = false;
      ui.prompt({ kind: 'error', error: state.error ?? '' }, { reveal: true });
    }
  });
}

async function check({ interactive = false } = {}) {
  if (!supported()) {
    setState({ status: 'unsupported' });
    return publicState();
  }
  if (state.status === 'downloaded') {
    if (interactive) promptRestart(state.version, true);
    return publicState();
  }
  if (checking) return checking;
  manual = interactive;
  checking = autoUpdater
    .checkForUpdates()
    .catch(() => null)
    .then(() => publicState())
    .finally(() => {
      checking = null;
    });
  return checking;
}

function install() {
  if (state.status !== 'downloaded') return false;
  ui.clear();
  beforeInstall();
  setImmediate(() => autoUpdater.quitAndInstall(true, true));
  return true;
}

function schedule() {
  clearInterval(timer);
  if (config.get().autoUpdate === false) return;
  timer = setInterval(() => check(), CHECK_EVERY_MS);
  timer.unref?.();
}

async function setAuto(enabled) {
  await config.update({ autoUpdate: !!enabled });
  schedule();
  if (enabled) check();
  setState({});
  return publicState();
}

function start() {
  wire();
  if (!supported()) {
    setState({ status: 'unsupported' });
    return;
  }
  schedule();
  if (config.get().autoUpdate !== false) setTimeout(() => check(), FIRST_CHECK_DELAY_MS);
  powerMonitor.on('resume', () => {
    if (config.get().autoUpdate !== false) setTimeout(() => check(), FIRST_CHECK_DELAY_MS);
  });
}

function setBeforeInstall(fn) {
  beforeInstall = fn;
}

function onState(fn) {
  watchers.add(fn);
  return () => watchers.delete(fn);
}

module.exports = { start, check, install, setAuto, onState, setBeforeInstall, state: publicState, RELEASES_URL };
