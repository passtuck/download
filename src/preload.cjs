const { contextBridge, ipcRenderer } = require('electron');

const config = ipcRenderer.sendSync('desktop:config') ?? { apiBase: '', version: '', platform: '', arch: '', update: null };

const listeners = new Set();
ipcRenderer.on('desktop:update-state', (_e, state) => {
  for (const fn of listeners) {
    try {
      fn(state);
    } catch {}
  }
});

contextBridge.exposeInMainWorld('desktop', {
  apiBase: config.apiBase,
  version: config.version,
  platform: config.platform,
  arch: config.arch,
  setApiBase: (url) => ipcRenderer.invoke('desktop:set-api-base', String(url)),
  setTheme: (theme) => ipcRenderer.send('desktop:set-theme', String(theme)),
  setLocale: (locale) => ipcRenderer.send('desktop:set-locale', String(locale)),
  openLogs: () => ipcRenderer.invoke('desktop:open-logs'),
  updates: {
    initial: config.update,
    get: () => ipcRenderer.invoke('desktop:update-get'),
    check: () => ipcRenderer.invoke('desktop:update-check'),
    install: () => ipcRenderer.invoke('desktop:update-install'),
    setAuto: (enabled) => ipcRenderer.invoke('desktop:update-auto', !!enabled),
    subscribe: (fn) => {
      if (typeof fn !== 'function') return () => {};
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
  },
});
