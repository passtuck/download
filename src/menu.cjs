const { app, Menu, shell } = require('electron');
const log = require('electron-log/main');
const path = require('node:path');
const updater = require('./updater.cjs');
const { t } = require('./i18n.cjs');

function showLogs() {
  const file = log.transports.file.getFile()?.path;
  if (file) shell.showItemInFolder(file);
  else shell.openPath(path.join(app.getPath('logs')));
}

function build() {
  if (process.platform !== 'darwin') {
    Menu.setApplicationMenu(null);
    return;
  }
  const template = [
    {
      label: app.name,
      submenu: [
        { role: 'about', label: t('about') },
        { label: t('checkForUpdates'), click: () => updater.check({ interactive: true }) },
        { type: 'separator' },
        { role: 'services' },
        { type: 'separator' },
        { role: 'hide' },
        { role: 'hideOthers' },
        { role: 'unhide' },
        { type: 'separator' },
        { role: 'quit' },
      ],
    },
    {
      role: 'editMenu',
    },
    {
      role: 'viewMenu',
      submenu: [
        { role: 'resetZoom' },
        { role: 'zoomIn' },
        { role: 'zoomOut' },
        { type: 'separator' },
        { role: 'togglefullscreen' },
      ],
    },
    { role: 'windowMenu' },
    {
      role: 'help',
      submenu: [
        { label: 'passtuck.com', click: () => shell.openExternal('https://passtuck.com') },
        { label: t('showLogs'), click: showLogs },
      ],
    },
  ];
  Menu.setApplicationMenu(Menu.buildFromTemplate(template));
}

function attachContextMenu(contents) {
  contents.on('context-menu', (_e, params) => {
    const items = [];
    if (params.isEditable) {
      items.push(
        { role: 'cut', label: t('cut'), enabled: params.editFlags.canCut },
        { role: 'copy', label: t('copy'), enabled: params.editFlags.canCopy },
        { role: 'paste', label: t('paste'), enabled: params.editFlags.canPaste },
        { type: 'separator' },
        { role: 'selectAll', label: t('selectAll'), enabled: params.editFlags.canSelectAll },
      );
    } else if (params.selectionText.trim()) {
      items.push({ role: 'copy', label: t('copy') });
    }
    if (items.length) Menu.buildFromTemplate(items).popup();
  });
}

module.exports = { build, attachContextMenu, showLogs };
