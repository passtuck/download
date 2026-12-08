import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const OWNER = 'passtuck';
export const REPO = 'download';
export const isWindows = process.platform === 'win32';

const color = (code) => (s) => (process.stdout.isTTY ? `\x1b[${code}m${s}\x1b[0m` : s);
export const c = { bold: color(1), dim: color(2), red: color(31), green: color(32), yellow: color(33), cyan: color(36) };

export function step(message) {
  console.log(`\n${c.cyan('▸')} ${c.bold(message)}`);
}

export function done(message) {
  console.log(`${c.green('✔')} ${message}`);
}

export function fail(message) {
  console.error(`${c.red('✖')} ${message}`);
  process.exit(1);
}

export function pkg() {
  return JSON.parse(readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
}

export function run(cmd, args, opts = {}) {
  const { label, ...rest } = opts;
  return new Promise((resolve, reject) => {
    console.log(c.dim(`$ ${label ?? cmd} ${args.join(' ')}`));
    const child = spawn(cmd, args, { stdio: 'inherit', ...rest });
    child.on('error', reject);
    child.on('exit', (code) => (code === 0 ? resolve() : reject(new Error(`${label ?? cmd} exited with ${code}`))));
  });
}

function npmCli() {
  if (process.env.npm_execpath && /npm-cli\.js$/.test(process.env.npm_execpath)) return process.env.npm_execpath;
  const base = path.dirname(process.execPath);
  const candidates = [
    path.join(base, 'node_modules', 'npm', 'bin', 'npm-cli.js'),
    path.join(base, '..', 'lib', 'node_modules', 'npm', 'bin', 'npm-cli.js'),
  ];
  return candidates.find((p) => existsSync(p)) ?? fail('Cannot locate npm-cli.js');
}

export function npm(args, opts = {}) {
  return run(process.execPath, [npmCli(), ...args], { label: 'npm', ...opts });
}

export function electronBuilder(args, opts = {}) {
  return run(process.execPath, [path.join(ROOT, 'node_modules', 'electron-builder', 'cli.js'), '--config', 'electron-builder.config.cjs', ...args], {
    label: 'electron-builder',
    cwd: ROOT,
    ...opts,
  });
}

export function capture(cmd, args, opts = {}) {
  const res = spawnSync(cmd, args, { encoding: 'utf8', ...opts });
  if (res.status !== 0) {
    const err = new Error(`${cmd} ${args.join(' ')} failed: ${(res.stderr || res.stdout || '').trim()}`);
    err.status = res.status;
    throw err;
  }
  return (res.stdout ?? '').trim();
}

export function git(...args) {
  return capture('git', args, { cwd: ROOT });
}

export function githubToken() {
  if (process.env.GH_TOKEN) return process.env.GH_TOKEN;
  if (process.env.GITHUB_TOKEN) return process.env.GITHUB_TOKEN;
  const res = spawnSync('git', ['credential', 'fill'], {
    input: 'protocol=https\nhost=github.com\n\n',
    encoding: 'utf8',
    env: { ...process.env, GIT_TERMINAL_PROMPT: '0' },
  });
  const token = /^password=(.+)$/m.exec(res.stdout ?? '')?.[1]?.trim();
  if (!token) fail('No GitHub token. Set GH_TOKEN or sign in to GitHub with git.');
  return token;
}

export async function github(method, route, body, token = githubToken()) {
  const res = await fetch(`https://api.github.com${route}`, {
    method,
    headers: {
      Accept: 'application/vnd.github+json',
      Authorization: `Bearer ${token}`,
      'X-GitHub-Api-Version': '2022-11-28',
      'User-Agent': 'passtuck-release',
      ...(body ? { 'Content-Type': 'application/json' } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (res.status === 204) return null;
  const data = await res.json().catch(() => null);
  if (!res.ok) {
    const err = new Error(`GitHub ${method} ${route}: ${res.status} ${data?.message ?? ''}`);
    err.status = res.status;
    throw err;
  }
  return data;
}

export function arg(name, fallback = undefined) {
  const i = process.argv.indexOf(`--${name}`);
  if (i === -1) return fallback;
  const next = process.argv[i + 1];
  return next && !next.startsWith('--') ? next : true;
}

export function flag(name) {
  return process.argv.includes(`--${name}`);
}
