import { spawnSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { ROOT, done, fail } from './lib.mjs';

const files = [
  ...readdirSync(path.join(ROOT, 'src')).map((f) => path.join('src', f)),
  ...readdirSync(path.join(ROOT, 'scripts')).map((f) => path.join('scripts', f)),
  'electron-builder.config.cjs',
].filter((f) => /\.(c|m)?js$/.test(f));

for (const file of files) {
  const res = spawnSync(process.execPath, ['--check', path.join(ROOT, file)], { encoding: 'utf8' });
  if (res.status !== 0) fail(`${file}\n${res.stderr}`);
}

const config = createRequire(import.meta.url)(path.join(ROOT, 'electron-builder.config.cjs'));
for (const key of ['appId', 'productName', 'publish', 'win', 'linux', 'mac']) {
  if (!config[key]) fail(`electron-builder config is missing "${key}"`);
}

done(`${files.length} files OK, electron-builder config OK`);
