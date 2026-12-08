import { cpSync, existsSync, rmSync } from 'node:fs';
import path from 'node:path';
import { ROOT, arg, capture, done, fail, flag, npm, step } from './lib.mjs';

const target = path.join(ROOT, 'renderer');

if (flag('if-missing') && existsSync(path.join(target, 'index.html'))) {
  done('Web client already in renderer/');
  process.exit(0);
}

const appDir = path.resolve(ROOT, String(arg('app') ?? process.env.PASSTUCK_APP_DIR ?? '../app'));
if (!existsSync(path.join(appDir, 'package.json'))) {
  fail(`Web client sources not found at ${appDir}. Pass --app <dir> or set PASSTUCK_APP_DIR.`);
}

let commit = '';
try {
  commit = capture('git', ['rev-parse', '--short', 'HEAD'], { cwd: appDir });
} catch {}

if (!flag('no-build')) {
  step(`Building web client ${commit ? `@ ${commit}` : ''} from ${appDir}`);
  if (!existsSync(path.join(appDir, 'node_modules')) || flag('ci')) {
    await npm(['ci', '--no-audit', '--no-fund'], { cwd: appDir });
  }
  await npm(['run', 'build'], { cwd: appDir });
}

const dist = path.join(appDir, 'dist');
if (!existsSync(path.join(dist, 'index.html'))) fail(`No build output in ${dist}`);

rmSync(target, { recursive: true, force: true });
cpSync(dist, target, { recursive: true });
done(`Web client copied to renderer/${commit ? ` (app ${commit})` : ''}`);
