const { app, Menu, Tray, nativeImage } = require('electron');
const path = require('node:path');
const updater = require('./updater.cjs');
const { t } = require('./i18n.cjs');

let tray = null;
let handlers = { show: () => {}, quit: () => {} };

function icon() {
  const file = path.join(__dirname, '..', 'build', process.platform === 'darwin' ? 'trayTemplate.png' : 'icon.png');
  let image = nativeImage.createFromPath(file);
  if (image.isEmpty()) image = nativeImage.createFromPath(path.join(__dirname, '..', 'build', 'icon.png'));
  const size = process.platform === 'win32' ? 16 : process.platform === 'darwin' ? 18 : 22;
  const resized = image.resize({ width: size, height: size, quality: 'best' });
  if (process.platform === 'darwin') resized.setTemplateImage(file.endsWith('Template.png'));
  return resized;
}

function render() {
  if (!tray) return;
  const state = updater.state();
  const items = [
    { label: t('trayOpen'), click: () => handlers.show() },
    { type: 'separator' },
  ];
  if (state.status === 'downloaded') {
    items.push({ label: t('trayRestart', { version: state.version ?? '' }), click: () => updater.install() });
  } else if (state.supported) {
    items.push({
      label: state.status === 'downloading' ? t('trayDownloading', { percent: state.percent }) : t('checkForUpdates'),
      enabled: state.status !== 'checking' && state.status !== 'downloading',
      click: () => updater.check({ interactive: true }),
    });
  }
  items.push({ type: 'separator' }, { label: t('trayQuit'), click: () => handlers.quit() });
  tray.setContextMenu(Menu.buildFromTemplate(items));
  tray.setToolTip(state.status === 'downloaded' ? `Passtuck · ${t('trayRestart', { version: state.version ?? '' })}` : `Passtuck ${app.getVersion()}`);
}

function create(options) {
  handlers = options;
  if (tray) return tray;
  tray = new Tray(icon());
  tray.on('click', () => handlers.show());
  tray.on('double-click', () => handlers.show());
  updater.onState(render);
  render();
  return tray;
}

function destroy() {
  tray?.destroy();
  tray = null;
}

module.exports = { create, render, destroy };
