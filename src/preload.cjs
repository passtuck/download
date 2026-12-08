const { contextBridge, ipcRenderer } = require('electron');

const config = ipcRenderer.sendSync('desktop:config') ?? { apiBase: '', version: '', platform: '', arch: '', update: null };

function channel(name) {
  const set = new Set();
  ipcRenderer.on(name, (_e, payload) => {
    for (const fn of set) {
      try {
        fn(payload);
      } catch {}
    }
  });
  return (fn) => {
    if (typeof fn !== 'function') return () => {};
    set.add(fn);
    return () => set.delete(fn);
  };
}

const onUpdateState = channel('desktop:update-state');
const onPrompt = channel('desktop:prompt');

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
    subscribe: onUpdateState,
  },
  prompts: {
    ready: () => ipcRenderer.invoke('desktop:prompts-ready'),
    subscribe: onPrompt,
  },
  settings: {
    get: () => ipcRenderer.invoke('desktop:settings-get'),
    set: (patch) => ipcRenderer.invoke('desktop:settings-set', patch && typeof patch === 'object' ? { ...patch } : {}),
  },
  quit: () => ipcRenderer.invoke('desktop:quit'),
});
