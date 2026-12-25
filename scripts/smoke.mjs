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
if (process.platform === 'darwin') {
  const bundle = path.join(stage, 'Passtuck.app');
  const look = (name) => spawnSync('screencapture', ['-x', path.join(ROOT, 'release', `${name}-darwin.png`)]);
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  await wait(1500);
  spawnSync('open', ['-n', bundle, '--env', `PASSTUCK_DATA_DIR=${env.PASSTUCK_DATA_DIR}`, '--args', '--hidden'], { stdio: 'inherit' });
  await wait(6000);
  look('hidden');
  spawnSync('open', [bundle], { stdio: 'inherit' });
  await wait(4000);
  look('reopened');
  const running = spawnSync('pgrep', ['-x', 'Passtuck'], { encoding: 'utf8' }).stdout.trim().split('\n').filter(Boolean);
  if (running.length !== 1) fail(`Expected one running program, found ${running.length}`);
  process.kill(Number(running[0]));
}
done('The program starts and keeps running');
process.exit(0);
