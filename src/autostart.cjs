const { app } = require('electron');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const HIDDEN_ARG = '--hidden';

function linuxFile() {
  const base = process.env.XDG_CONFIG_HOME || path.join(os.homedir(), '.config');
  return path.join(base, 'autostart', 'passtuck.desktop');
}

function linuxExec() {
  const bin = process.env.APPIMAGE || process.execPath;
  const quoted = bin.replace(/[\\"`$]/g, '\\$&').replace(/\\/g, '\\\\').replace(/%/g, '%%');
  return `"${quoted}" ${HIDDEN_ARG}`;
}

function supported() {
  if (!app.isPackaged && !process.env.PASSTUCK_FORCE_AUTOSTART) return false;
  return ['win32', 'darwin', 'linux'].includes(process.platform);
}

function enabled() {
  if (!supported()) return false;
  if (process.platform === 'linux') {
    try {
      return fs.readFileSync(linuxFile(), 'utf8').includes('X-Passtuck-Autostart=true');
    } catch {
      return false;
    }
  }
  return app.getLoginItemSettings({ args: [HIDDEN_ARG] }).openAtLogin;
}

async function set(on) {
  if (!supported()) return false;
  if (process.platform === 'linux') {
    const file = linuxFile();
    if (on) {
      await fs.promises.mkdir(path.dirname(file), { recursive: true });
      await fs.promises.writeFile(
        file,
        [
          '[Desktop Entry]',
          'Type=Application',
          'Name=Passtuck',
          `Exec=${linuxExec()}`,
          'Icon=passtuck',
          'Terminal=false',
          'X-GNOME-Autostart-enabled=true',
          'X-Passtuck-Autostart=true',
          '',
        ].join('\n'),
      );
    } else {
      await fs.promises.rm(file, { force: true });
    }
    return enabled();
  }
  app.setLoginItemSettings({ openAtLogin: !!on, args: [HIDDEN_ARG] });
  return enabled();
}

function launchedAtLogin() {
  if (process.argv.includes(HIDDEN_ARG)) return true;
  if (process.platform === 'darwin') return app.getLoginItemSettings().wasOpenedAtLogin === true;
  return false;
}

function refresh() {
  if (supported() && process.platform === 'linux' && enabled()) set(true).catch(() => {});
}

module.exports = { supported, enabled, set, launchedAtLogin, refresh };
