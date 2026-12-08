const { app, BrowserWindow, dialog, powerMonitor, shell } = require('electron');
const log = require('electron-log/main');
const { autoUpdater } = require('electron-updater');
const pkg = require('../package.json');
const config = require('./config.cjs');
const { t } = require('./i18n.cjs');

const CHECK_EVERY_MS = 4 * 60 * 60 * 1000;
const FIRST_CHECK_DELAY_MS = 10 * 1000;
const RELEASES_URL = 'https://github.com/passtuck/download/releases/latest';

const signedMac = process.platform !== 'darwin' || Boolean(pkg.passtuck?.signed);

let state = { status: 'idle', version: null, percent: 0, error: null };
let manual = false;
let prompted = null;
let timer = null;
let checking = null;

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
  for (const win of BrowserWindow.getAllWindows()) {
    if (!win.isDestroyed()) win.webContents.send('desktop:update-state', snapshot);
  }
}

function focusedWindow() {
  return BrowserWindow.getFocusedWindow() ?? BrowserWindow.getAllWindows()[0] ?? null;
}

async function promptRestart(version) {
  if (prompted === version) return;
  prompted = version;
  const win = focusedWindow();
  const options = {
    type: 'info',
    title: t('readyTitle'),
    message: t('readyMessage', { version }),
    detail: t('readyDetail'),
    buttons: [t('restart'), t('later')],
    defaultId: 0,
    cancelId: 1,
    noLink: true,
  };
  const { response } = win ? await dialog.showMessageBox(win, options) : await dialog.showMessageBox(options);
  if (response === 0) install();
}

async function promptDownload(version) {
  if (prompted === version) return;
  prompted = version;
  const win = focusedWindow();
  const options = {
    type: 'info',
    title: t('availableTitle'),
    message: t('availableMessage', { version }),
    detail: t('availableDetail'),
    buttons: [t('download'), t('later')],
    defaultId: 0,
    cancelId: 1,
    noLink: true,
  };
  const { response } = win ? await dialog.showMessageBox(win, options) : await dialog.showMessageBox(options);
  if (response === 0) shell.openExternal(RELEASES_URL);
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
      const win = focusedWindow();
      const options = { type: 'info', title: t('latestTitle'), message: t('latestMessage', { version: app.getVersion() }), buttons: [t('ok')], noLink: true };
      if (win) dialog.showMessageBox(win, options);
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
      const win = focusedWindow();
      const options = { type: 'warning', title: t('errorTitle'), message: t('errorMessage'), detail: state.error ?? '', buttons: [t('ok')], noLink: true };
      if (win) dialog.showMessageBox(win, options);
    }
  });
}

async function check({ interactive = false } = {}) {
  if (!supported()) {
    setState({ status: 'unsupported' });
    return publicState();
  }
  if (state.status === 'downloaded') {
    if (interactive) {
      prompted = null;
      promptRestart(state.version);
    }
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

module.exports = { start, check, install, setAuto, state: publicState, RELEASES_URL };
