let getWindow = () => null;
let showWindow = () => null;
let pending = null;
const ready = new WeakSet();

function bind(handlers) {
  getWindow = handlers.get;
  showWindow = handlers.show;
}

function deliverable(win) {
  return win && !win.isDestroyed() && win.isVisible() && ready.has(win.webContents);
}

function prompt(payload, { reveal = false } = {}) {
  const win = reveal ? showWindow() : getWindow();
  if (deliverable(win)) {
    win.webContents.send('desktop:prompt', payload);
    pending = null;
  } else {
    pending = payload;
  }
}

function flush() {
  const win = getWindow();
  if (!pending || !deliverable(win)) return;
  win.webContents.send('desktop:prompt', pending);
  pending = null;
}

function markReady(contents) {
  ready.add(contents);
  contents.once('did-start-loading', () => ready.delete(contents));
  const p = pending;
  pending = null;
  return p;
}

function clear(kind) {
  if (pending && (!kind || pending.kind === kind)) pending = null;
}

module.exports = { bind, prompt, flush, markReady, clear };
