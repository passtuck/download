import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { ROOT, capture, done, fail, flag, isWindows, pkg, run, step } from './lib.mjs';

const NATIVE = path.join(ROOT, 'native');
const TARGET = process.env.CARGO_TARGET_DIR ?? path.join(NATIVE, 'target');
const STAGE = path.join(ROOT, 'release', 'stage');
const isMac = process.platform === 'darwin';
const { version } = pkg();

const cargoVersion = /^\[workspace\.package\]\nversion = "(.+)"$/m.exec(readFileSync(path.join(NATIVE, 'Cargo.toml'), 'utf8').replaceAll('\r', ''))?.[1];
if (cargoVersion !== version) fail(`native/Cargo.toml has version ${cargoVersion}, package.json has ${version}`);

const cargo = (...args) => run('cargo', ['build', '--release', '--locked', '-p', 'passtuck-native', ...args], { cwd: NATIVE });

function licenses(dir) {
  copyFileSync(path.join(ROOT, 'LICENSE'), path.join(dir, 'LICENSE'));
}

async function mac() {
  const targets = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];
  for (const target of targets) await cargo('--target', target);
  const app = path.join(STAGE, 'Passtuck.app');
  const contents = path.join(app, 'Contents');
  for (const dir of ['MacOS', 'Resources']) mkdirSync(path.join(contents, dir), { recursive: true });
  const program = path.join(contents, 'MacOS', 'Passtuck');
  await run('lipo', ['-create', '-output', program, ...targets.map((t) => path.join(TARGET, t, 'release', 'passtuck-native'))]);
  writeFileSync(path.join(contents, 'Info.plist'), readFileSync(path.join(NATIVE, 'packaging', 'Info.plist'), 'utf8').replaceAll('@VERSION@', version));
  const icons = path.join(STAGE, 'icon.iconset');
  mkdirSync(icons);
  for (const size of [16, 32, 128, 256, 512]) {
    for (const scale of [1, 2]) {
      const name = `icon_${size}x${size}${scale === 2 ? '@2x' : ''}.png`;
      capture('sips', ['-z', String(size * scale), String(size * scale), path.join(ROOT, 'build', 'icon.png'), '--out', path.join(icons, name)]);
    }
  }
  await run('iconutil', ['-c', 'icns', '-o', path.join(contents, 'Resources', 'icon.icns'), icons]);
  licenses(path.join(contents, 'Resources'));
  await run('codesign', ['--force', '--sign', '-', app]);
  await run('codesign', ['--verify', '--strict', app]);
  return [app, '--mac', '--universal'];
}

async function plain() {
  if (!flag('no-build')) await cargo();
  const dir = path.join(STAGE, 'app');
  mkdirSync(dir, { recursive: true });
  const [built, name] = isWindows ? ['passtuck-native.exe', 'Passtuck.exe'] : ['passtuck-native', 'passtuck'];
  cpSync(path.join(TARGET, 'release', built), path.join(dir, name));
  licenses(dir);
  return [dir, isWindows ? '--win' : '--linux'];
}

step(`Building Passtuck ${version} for ${process.platform}`);
rmSync(STAGE, { recursive: true, force: true });
const [prepackaged, ...platform] = await (isMac ? mac() : plain());
if (!flag('no-package')) {
  const cli = path.join(ROOT, 'node_modules', 'electron-builder', 'cli.js');
  if (!existsSync(cli)) fail('Run npm ci first');
  await run(process.execPath, [cli, '--config', 'native/packaging/builder.cjs', '--prepackaged', prepackaged, ...platform, '--publish', 'never'], { cwd: ROOT, label: 'electron-builder' });
}
done(`Packages are in ${path.join(ROOT, 'release')}`);
