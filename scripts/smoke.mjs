import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { ROOT, done, fail, step } from './lib.mjs';

const stage = path.join(ROOT, 'release', 'stage');
const program =
  process.platform === 'win32'
    ? path.join(stage, 'app', 'Passtuck.exe')
    : process.platform === 'darwin'
      ? path.join(stage, 'Passtuck.app', 'Contents', 'MacOS', 'Passtuck')
      : path.join(stage, 'app', 'passtuck');
const picture = path.join(ROOT, 'release', `start-${process.platform}.png`);
const env = { ...process.env, PASSTUCK_DATA_DIR: mkdtempSync(path.join(os.tmpdir(), 'passtuck-')), PASSTUCK_DISABLE_UPDATES: '1' };

step(`Starting ${program}`);
if (process.platform === 'linux') {
  const xvfb = spawn('Xvfb', [':77', '-screen', '0', '1280x800x24'], { stdio: 'ignore' });
  process.on('exit', () => xvfb.kill());
  env.DISPLAY = ':77';
  await new Promise((r) => setTimeout(r, 1500));
}
let ended = null;
const app = spawn(program, [], { env, stdio: 'inherit' });
app.on('exit', (code, signal) => (ended = code ?? signal));
app.on('error', (err) => fail(err.message));
await new Promise((r) => setTimeout(r, 12_000));
if (process.platform === 'darwin') spawnSync('screencapture', ['-x', picture]);
if (process.platform === 'linux') spawnSync('import', ['-display', ':77', '-window', 'root', picture]);
if (ended !== null) fail(`The program ended by itself: ${ended}`);
app.kill();
done('The program starts and keeps running');
process.exit(0);
