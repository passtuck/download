const { app, screen } = require('electron');
const path = require('node:path');
const { readJson, writeJson } = require('./config.cjs');

const DEFAULTS = { width: 1100, height: 720 };

const file = () => path.join(app.getPath('userData'), 'window.json');

function visible(bounds) {
  return screen.getAllDisplays().some(({ workArea: a }) => {
    const x = Math.max(a.x, bounds.x);
    const y = Math.max(a.y, bounds.y);
    const w = Math.min(a.x + a.width, bounds.x + bounds.width) - x;
    const h = Math.min(a.y + a.height, bounds.y + bounds.height) - y;
    return w >= 120 && h >= 80;
  });
}

function restore() {
  const saved = readJson(file(), null);
  if (!saved || typeof saved.width !== 'number' || typeof saved.height !== 'number') return { ...DEFAULTS };
  const state = { width: saved.width, height: saved.height, maximized: !!saved.maximized };
  if (typeof saved.x === 'number' && typeof saved.y === 'number' && visible(saved)) {
    state.x = saved.x;
    state.y = saved.y;
  }
  return state;
}

function track(win) {
  let timer = null;
  const save = () => {
    if (win.isDestroyed()) return;
    const bounds = win.getNormalBounds();
    writeJson(file(), { ...bounds, maximized: win.isMaximized() }).catch(() => {});
  };
  const schedule = () => {
    clearTimeout(timer);
    timer = setTimeout(save, 400);
  };
  win.on('resize', schedule);
  win.on('move', schedule);
  win.on('maximize', schedule);
  win.on('unmaximize', schedule);
  win.on('close', () => {
    clearTimeout(timer);
    save();
  });
}

module.exports = { restore, track };
