import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { ROOT, arg, c, done, fail, flag, githubToken, isWindows, run, step } from './lib.mjs';

const DISTRO = process.env.PASSTUCK_VM ?? 'passtuck-build';
const IMAGE = process.env.PASSTUCK_VM_IMAGE ?? 'Ubuntu-24.04';
const USER = 'builder';

if (!isWindows) fail('The build VM runs on Windows through WSL. On Linux, run: npm run build:linux');

function wslOut(args) {
  const res = spawnSync('wsl.exe', args, { encoding: 'buffer' });
  const raw = res.stdout ?? Buffer.alloc(0);
  const text = raw.includes(0) ? raw.toString('utf16le') : raw.toString('utf8');
  return { status: res.status, text: text.replace(/\0/g, '').trim() };
}

function exists() {
  return wslOut(['--list', '--quiet']).text.split(/\r?\n/).map((s) => s.trim()).includes(DISTRO);
}

function toWsl(winPath) {
  const res = wslOut(['-d', DISTRO, '-u', 'root', '-e', 'wslpath', '-a', winPath.replace(/\\/g, '/')]);
  if (res.status !== 0 || !res.text) fail(`Cannot map ${winPath} into the VM`);
  return res.text;
}

function bash(script, { user = USER, env = {} } = {}) {
  const names = Object.keys(env);
  const childEnv = { ...process.env, ...env };
  if (names.length) childEnv.WSLENV = [process.env.WSLENV, ...names.map((n) => `${n}/u`)].filter(Boolean).join(':');
  return new Promise((resolve, reject) => {
    const child = spawn('wsl.exe', ['-d', DISTRO, '-u', user, '--cd', '~', '-e', 'bash', '-c', 'f=$(mktemp) && cat > $f && bash -l $f </dev/null; rc=$?; rm -f $f; exit $rc'], {
      stdio: ['pipe', 'inherit', 'inherit'],
      env: childEnv,
    });
    child.on('error', reject);
    child.on('exit', (code) => (code === 0 ? resolve() : reject(new Error(`VM script exited with ${code}`))));
    child.stdin.end(`set -euo pipefail\n${script}\n`);
  });
}

async function setup() {
  if (!exists()) {
    step(`Installing ${IMAGE} as WSL distro "${DISTRO}"`);
    await run('wsl.exe', ['--install', IMAGE, '--name', DISTRO, '--no-launch', '--web-download']);
  }
  step(`Provisioning ${DISTRO}`);
  const script = toWsl(path.join(ROOT, 'vm', 'provision.sh'));
  await bash(`tr -d '\\r' < '${script}' > /tmp/provision.sh && BUILD_USER=${USER} bash /tmp/provision.sh`, { user: 'root' });
  await run('wsl.exe', ['--terminate', DISTRO]);
  done(`VM "${DISTRO}" is ready. Build Linux packages with: npm run vm:build`);
}

async function build() {
  if (!exists()) fail(`VM "${DISTRO}" not found. Run: npm run vm:setup`);
  const publish = flag('publish');
  const appDir = path.resolve(ROOT, String(arg('app') ?? process.env.PASSTUCK_APP_DIR ?? '../app'));
  const src = toWsl(ROOT);
  const appSrc = toWsl(appDir);
  const out = path.join(ROOT, 'release', 'linux');
  mkdirSync(out, { recursive: true });
  const outWsl = toWsl(out);

  step(`Building Linux packages in "${DISTRO}"${publish ? ' and publishing to GitHub' : ''}`);
  const env = publish ? { GH_TOKEN: githubToken() } : {};
  await bash(
    `
sync_dir() {
  rsync -a --delete --exclude node_modules --exclude dist --exclude release --exclude renderer "$1/" "$2/"
}
install_deps() {
  local sum
  sum="$(sha256sum package-lock.json | cut -d' ' -f1)"
  if [ ! -f node_modules/.lock.sha ] || [ "$(cat node_modules/.lock.sha)" != "$sum" ]; then
    npm ci --no-audit --no-fund
    echo "$sum" > node_modules/.lock.sha
  fi
}
mkdir -p ~/src/app ~/src/download
echo "→ syncing sources"
sync_dir '${appSrc}' ~/src/app
sync_dir '${src}' ~/src/download
cd ~/src/app
install_deps
npm run build
cd ~/src/download
install_deps
node scripts/renderer.mjs --app ../app --no-build
rm -rf release
node node_modules/electron-builder/cli.js --config electron-builder.config.cjs --linux --publish ${publish ? 'always' : 'never'}
rm -rf '${outWsl}'/*
cp release/*.AppImage release/*.deb release/*.rpm release/latest-linux*.yml '${outWsl}/' 2>/dev/null || true
ls -lh '${outWsl}'
`,
    { env },
  );
  done(`Linux packages are in ${path.relative(process.cwd(), out) || out}`);
}

async function shell() {
  if (!exists()) fail(`VM "${DISTRO}" not found. Run: npm run vm:setup`);
  await run('wsl.exe', ['-d', DISTRO, '--cd', '~']);
}

async function status() {
  if (!exists()) {
    console.log(`${c.yellow('●')} VM "${DISTRO}" is not installed. Run: npm run vm:setup`);
    return;
  }
  const state = wslOut(['--list', '--verbose']).text.split(/\r?\n/).find((l) => l.includes(DISTRO))?.trim();
  console.log(`${c.green('●')} ${state}`);
  await bash('echo "  $(lsb_release -ds 2>/dev/null || head -1 /etc/os-release), node $(node -v 2>/dev/null || echo missing), user $(whoami)"');
}

async function remove() {
  if (!flag('yes')) fail(`This deletes the VM "${DISTRO}" and everything in it. Re-run with --yes to confirm.`);
  await run('wsl.exe', ['--unregister', DISTRO]);
  done(`VM "${DISTRO}" removed`);
}

const commands = { setup, build, shell, status, remove };
const name = process.argv[2] ?? 'status';
if (!commands[name]) fail(`Unknown command "${name}". Use one of: ${Object.keys(commands).join(', ')}`);
await commands[name]().catch((err) => fail(err.message));
