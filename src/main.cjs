const { app, BrowserWindow, ipcMain, nativeTheme, protocol, session, shell } = require('electron');
const log = require('electron-log/main');
const fs = require('node:fs');
const path = require('node:path');
const autostart = require('./autostart.cjs');
const config = require('./config.cjs');
const i18n = require('./i18n.cjs');
const menu = require('./menu.cjs');
const tray = require('./tray.cjs');
const ui = require('./ui.cjs');
const updater = require('./updater.cjs');
const windowState = require('./window-state.cjs');

const APP_ID = 'com.passtuck.desktop';
const SCHEME = 'app';
const HOST = 'passtuck';
const APP_ORIGIN = `${SCHEME}://${HOST}`;
const TITLEBAR_HEIGHT = 40;
const CHROME = { dark: '#11101c', light: '#f8f7ff' };

const RENDERER_DIR = app.isPackaged
  ? path.join(process.resourcesPath, 'renderer')
  : path.resolve(__dirname, '..', 'renderer');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.wasm': 'application/wasm',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.txt': 'text/plain; charset=utf-8',
};

function migrateUserData() {
  try {
    const appData = app.getPath('appData');
    const legacy = path.join(appData, 'passtuck-desktop');
    const target = path.join(appData, 'Passtuck');
    if (fs.existsSync(legacy) && !fs.existsSync(target)) fs.renameSync(legacy, target);
  } catch {}
}

const DEBUG_SWITCHES = ['remote-debugging-port', 'remote-debugging-pipe', 'remote-debugging-address', 'inspect', 'inspect-brk', 'inspect-port', 'js-flags'];
if (app.isPackaged && DEBUG_SWITCHES.some((s) => app.commandLine.hasSwitch(s))) {
  app.exit(1);
}

migrateUserData();
log.initialize();
log.transports.file.level = 'info';
log.errorHandler.startCatching({ showDialog: false });

if (!app.requestSingleInstanceLock()) {
  app.quit();
  process.exit(0);
}

if (process.platform === 'win32') app.setAppUserModelId(APP_ID);

protocol.registerSchemesAsPrivileged([
  { scheme: SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true, codeCache: true } },
]);

let mainWindow = null;
let quitting = false;

app.on('before-quit', () => {
  quitting = true;
});

function titleBarColors() {
  return nativeTheme.shouldUseDarkColors
    ? { color: CHROME.dark, symbolColor: '#aaa4c5', height: TITLEBAR_HEIGHT }
    : { color: CHROME.light, symbolColor: '#77728f', height: TITLEBAR_HEIGHT };
}

function csp() {
  let api = '';
  try {
    api = new URL(config.get().apiBase).origin;
  } catch {}
  return [
    "default-src 'self'",
    "script-src 'self' 'wasm-unsafe-eval'",
    "style-src 'self'",
    "img-src 'self' data: blob:",
    "font-src 'self' data:",
    `connect-src 'self' ${api}`,
    "object-src 'none'",
    "base-uri 'none'",
    "frame-ancestors 'none'",
    "form-action 'self'",
  ].join('; ');
}

function isTrustedSender(frame) {
  return !!frame && frame.url.startsWith(`${APP_ORIGIN}/`);
}

function trusted(handler) {
  return (e, ...args) => {
    if (!isTrustedSender(e.senderFrame)) throw new Error('Untrusted sender');
    return handler(e, ...args);
  };
}

function createWindow({ hidden = false } = {}) {
  const saved = windowState.restore();
  const win = new BrowserWindow({
    width: saved.width,
    height: saved.height,
    x: saved.x,
    y: saved.y,
    minWidth: 640,
    minHeight: 540,
    title: 'Passtuck',
    icon: path.join(__dirname, '..', 'build', 'icon.png'),
    autoHideMenuBar: true,
    show: false,
    titleBarStyle: 'hidden',
    titleBarOverlay: process.platform === 'darwin' ? undefined : titleBarColors(),
    trafficLightPosition: { x: 14, y: 13 },
    backgroundColor: nativeTheme.shouldUseDarkColors ? CHROME.dark : CHROME.light,
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      webviewTag: false,
      spellcheck: false,
      devTools: !app.isPackaged || Boolean(process.env.PASSTUCK_DEVTOOLS),
    },
  });
  windowState.track(win);
  menu.attachContextMenu(win.webContents);

  const reveal = () => {
    if (hidden || win.isDestroyed() || win.isVisible()) return;
    if (saved.maximized) win.maximize();
    win.show();
    win.focus();
  };
  win.on('close', (e) => {
    if (quitting || config.get().closeToTray === false) return;
    e.preventDefault();
    if (win.isFullScreen()) {
      win.once('leave-full-screen', () => win.hide());
      win.setFullScreen(false);
    } else {
      win.hide();
    }
  });
  win.on('show', () => setImmediate(() => ui.flush()));
  win.on('focus', () => {
    if (!win.isDestroyed()) win.webContents.focus();
  });
  win.once('ready-to-show', reveal);
  win.webContents.once('did-finish-load', reveal);
  setTimeout(reveal, 2500);

  const onThemeChange = () => {
    if (!win.isDestroyed() && process.platform !== 'darwin') win.setTitleBarOverlay(titleBarColors());
  };
  nativeTheme.on('updated', onThemeChange);
  win.on('closed', () => {
    nativeTheme.off('updated', onThemeChange);
    if (mainWindow === win) mainWindow = null;
  });

  win.webContents.on('will-navigate', (e, url) => {
    if (!url.startsWith(`${APP_ORIGIN}/`)) e.preventDefault();
  });
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (/^https:\/\//i.test(url)) shell.openExternal(url);
    return { action: 'deny' };
  });
  win.webContents.on('render-process-gone', (_e, details) => {
    log.error('[renderer] gone', details);
    if (!quitting && details.reason === 'crashed' && !win.isDestroyed()) win.reload();
  });

  win.loadURL(`${APP_ORIGIN}/index.html`);
  mainWindow = win;
  return win;
}

function showWindow() {
  const win = mainWindow && !mainWindow.isDestroyed() ? mainWindow : createWindow();
  if (win.isMinimized()) win.restore();
  if (!win.isVisible()) {
    if (windowState.restore().maximized) win.maximize();
    win.show();
  }
  win.focus();
  return win;
}

function quit() {
  quitting = true;
  app.quit();
}

function desktopSettings() {
  const c = config.get();
  return {
    closeToTray: c.closeToTray !== false,
    startHidden: c.startHidden !== false,
    launchAtLogin: autostart.enabled(),
    launchSupported: autostart.supported(),
  };
}

async function updateDesktopSettings(patch) {
  const next = {};
  if (typeof patch?.closeToTray === 'boolean') next.closeToTray = patch.closeToTray;
  if (typeof patch?.startHidden === 'boolean') next.startHidden = patch.startHidden;
  if (Object.keys(next).length) await config.update(next);
  if (typeof patch?.launchAtLogin === 'boolean') await autostart.set(patch.launchAtLogin);
  return desktopSettings();
}

function serveRenderer() {
  protocol.handle(SCHEME, async (request) => {
    const url = new URL(request.url);
    if (url.host !== HOST) return new Response('Not found', { status: 404 });

    let rel;
    try {
      rel = decodeURIComponent(url.pathname === '/' ? '/index.html' : url.pathname);
    } catch {
      return new Response('Bad request', { status: 400 });
    }
    if (rel.includes('\0')) return new Response('Bad request', { status: 400 });
    let file = path.normalize(path.join(RENDERER_DIR, rel));
    if (!file.startsWith(RENDERER_DIR + path.sep)) return new Response('Forbidden', { status: 403 });
    if (!fs.existsSync(file) || !fs.statSync(file).isFile()) file = path.join(RENDERER_DIR, 'index.html');

    try {
      const body = await fs.promises.readFile(file);
      const ext = path.extname(file).toLowerCase();
      return new Response(body, {
        headers: {
          'Content-Type': MIME[ext] ?? 'application/octet-stream',
          'Content-Security-Policy': csp(),
          'X-Content-Type-Options': 'nosniff',
          'Cache-Control': ext === '.html' ? 'no-cache' : 'max-age=31536000, immutable',
        },
      });
    } catch {
      return new Response('The web client is missing. Run: npm run renderer', { status: 500 });
    }
  });
}

function registerIpc() {
  ipcMain.on('desktop:config', (e) => {
    e.returnValue = isTrustedSender(e.senderFrame)
      ? {
          apiBase: config.get().apiBase,
          version: app.getVersion(),
          platform: process.platform,
          arch: process.arch,
          update: updater.state(),
        }
      : null;
  });

  ipcMain.on('desktop:set-theme', (e, value) => {
    if (!isTrustedSender(e.senderFrame)) return;
    if (['system', 'light', 'dark'].includes(value)) nativeTheme.themeSource = value;
  });

  ipcMain.on('desktop:set-locale', (e, value) => {
    if (!isTrustedSender(e.senderFrame)) return;
    i18n.setLocale(String(value));
    menu.build();
    tray.render();
  });

  ipcMain.handle(
    'desktop:set-api-base',
    trusted(async (e, value) => {
      const apiBase = config.normalizeServer(value);
      await config.update({ apiBase });
      BrowserWindow.fromWebContents(e.sender)?.reload();
    }),
  );

  ipcMain.handle('desktop:update-get', trusted(() => updater.state()));
  ipcMain.handle('desktop:update-check', trusted(() => updater.check()));
  ipcMain.handle('desktop:update-install', trusted(() => updater.install()));
  ipcMain.handle('desktop:update-auto', trusted((_e, enabled) => updater.setAuto(!!enabled)));
  ipcMain.handle('desktop:open-logs', trusted(() => menu.showLogs()));
  ipcMain.handle('desktop:prompts-ready', trusted((e) => ui.markReady(e.sender)));
  ipcMain.handle('desktop:settings-get', trusted(() => desktopSettings()));
  ipcMain.handle('desktop:settings-set', trusted((_e, patch) => updateDesktopSettings(patch)));
  ipcMain.handle('desktop:quit', trusted(() => quit()));
}

app.on('second-instance', () => showWindow());

app.on('web-contents-created', (_e, contents) => {
  contents.on('will-attach-webview', (e) => e.preventDefault());
});

app.whenReady().then(() => {
  config.load();
  log.info(`[app] Passtuck ${app.getVersion()} ${process.platform}-${process.arch} electron ${process.versions.electron}`);

  serveRenderer();
  session.defaultSession.setPermissionRequestHandler((_wc, permission, cb) => {
    cb(permission === 'clipboard-sanitized-write');
  });
  session.defaultSession.setPermissionCheckHandler((_wc, permission) => permission === 'clipboard-sanitized-write');

  registerIpc();
  menu.build();
  ui.bind({ get: () => (mainWindow && !mainWindow.isDestroyed() ? mainWindow : null), show: showWindow });
  const hidden = autostart.launchedAtLogin() && config.get().startHidden !== false;
  createWindow({ hidden });
  tray.create({ show: showWindow, quit });
  updater.setBeforeInstall(() => {
    quitting = true;
  });
  autostart.refresh();
  updater.start();

  app.on('activate', () => showWindow());
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
