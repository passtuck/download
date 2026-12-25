import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { OWNER, REPO, ROOT, arg, c, done, electronBuilder, fail, flag, git, github, githubToken, isWindows, pkg, run, step } from './lib.mjs';

const ASSETS = [
  ['Windows', 'Passtuck-Setup-x64.exe'],
  ['macOS (Apple Silicon + Intel)', 'Passtuck-universal.dmg'],
  ['Linux AppImage', 'Passtuck-x86_64.AppImage'],
  ['Linux .deb (Ubuntu, Debian, Mint)', 'Passtuck-amd64.deb'],
  ['Linux .rpm (Fedora, openSUSE, RHEL)', 'Passtuck-x86_64.rpm'],
];

const repoPath = `/repos/${OWNER}/${REPO}`;
const RENDERER_ASSET = 'renderer.tar.gz';
const TAR = isWindows ? path.join(process.env.SystemRoot ?? 'C:\Windows', 'System32', 'tar.exe') : 'tar';

async function uploadFile(release, file) {
  const name = path.basename(file);
  await deleteAsset(release, name);
  const res = await fetch(`https://uploads.github.com${repoPath}/releases/${release.id}/assets?name=${encodeURIComponent(name)}`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${githubToken()}`,
      Accept: 'application/vnd.github+json',
      'Content-Type': 'application/octet-stream',
      'User-Agent': 'passtuck-release',
    },
    body: readFileSync(file),
  });
  if (!res.ok) fail(`Uploading ${name} failed: ${res.status} ${await res.text()}`);
  done(`Uploaded ${name}`);
}

async function uploadRenderer(release) {
  const archive = path.join(ROOT, 'release', RENDERER_ASSET);
  mkdirSync(path.dirname(archive), { recursive: true });
  await run(TAR, ['-czf', archive, '-C', path.join(ROOT, 'renderer'), '.'], { cwd: ROOT, label: 'tar' });
  await uploadFile(release, archive);
  rmSync(archive, { force: true });
}

async function deleteAsset(release, name) {
  const fresh = await github('GET', `${repoPath}/releases/${release.id}`);
  for (const a of fresh.assets.filter((x) => x.name === name)) await github('DELETE', `${repoPath}/releases/assets/${a.id}`);
}

async function fetchRenderer(tag) {
  const release = await findRelease(tag);
  const asset = release?.assets.find((a) => a.name === RENDERER_ASSET);
  if (!asset) fail(`No ${RENDERER_ASSET} in release ${tag}`);
  const res = await fetch(`https://api.github.com${repoPath}/releases/assets/${asset.id}`, {
    headers: { Authorization: `Bearer ${githubToken()}`, Accept: 'application/octet-stream', 'User-Agent': 'passtuck-release' },
  });
  if (!res.ok) fail(`Downloading the web client failed: ${res.status}`);
  const archive = path.join(ROOT, RENDERER_ASSET);
  writeFileSync(archive, Buffer.from(await res.arrayBuffer()));
  const target = path.join(ROOT, 'renderer');
  rmSync(target, { recursive: true, force: true });
  mkdirSync(target, { recursive: true });
  await run(TAR, ['-xzf', archive, '-C', target], { cwd: ROOT, label: 'tar' });
  rmSync(archive, { force: true });
  if (!existsSync(path.join(target, 'index.html'))) fail('The downloaded web client has no index.html');
  done(`Web client for ${tag} unpacked into renderer/`);
}

function bumpVersion(current, kind) {
  if (/^\d+\.\d+\.\d+(-[\w.]+)?$/.test(kind)) return kind;
  const [major, minor, patch] = current.split('-')[0].split('.').map(Number);
  if (kind === 'major') return `${major + 1}.0.0`;
  if (kind === 'minor') return `${major}.${minor + 1}.0`;
  if (kind === 'patch') return `${major}.${minor}.${patch + 1}`;
  fail(`Unknown version "${kind}". Use patch, minor, major or an exact x.y.z`);
}

function writeVersion(version) {
  for (const file of ['package.json', 'package-lock.json']) {
    const full = path.join(ROOT, file);
    if (!existsSync(full)) continue;
    const json = JSON.parse(readFileSync(full, 'utf8'));
    json.version = version;
    if (json.packages?.['']) json.packages[''].version = version;
    writeFileSync(full, `${JSON.stringify(json, null, 2)}\n`);
  }
  const cargo = path.join(ROOT, 'native', 'Cargo.toml');
  writeFileSync(cargo, readFileSync(cargo, 'utf8').replace(/^(\[workspace\.package\]\r?\nversion = ")[^"]+/m, `$1${version}`));
  const lock = path.join(ROOT, 'native', 'Cargo.lock');
  writeFileSync(lock, readFileSync(lock, 'utf8').replace(/^(name = "passtuck-(?:api|core|native)"\r?\nversion = ")[^"]+/gm, `$1${version}`));
}

function notes(tag) {
  const base = `https://github.com/${OWNER}/${REPO}/releases/download/${tag}`;
  const rows = ASSETS.map(([name, file]) => `| ${name} | [${file}](${base}/${file}) |`).join('\n');
  return [
    '## Download',
    '',
    '| Platform | File |',
    '| --- | --- |',
    rows,
    '',
    'Installed apps update themselves: Passtuck checks for new versions on start and every few hours, downloads them in the background and asks to restart.',
  ].join('\n');
}

async function findRelease(tag) {
  const releases = await github('GET', `${repoPath}/releases?per_page=50`);
  return releases.find((r) => r.tag_name === tag) ?? null;
}

async function draft(tag, sha) {
  const existing = await findRelease(tag);
  if (existing) {
    console.log(`${c.yellow('●')} Release ${tag} already exists (${existing.draft ? 'draft' : 'published'})`);
    return existing;
  }
  const created = await github('POST', `${repoPath}/releases`, {
    tag_name: tag,
    target_commitish: sha,
    name: `Passtuck ${tag.slice(1)}`,
    body: notes(tag),
    draft: true,
    prerelease: tag.includes('-'),
    generate_release_notes: true,
  });
  done(`Draft release ${tag} created`);
  return created;
}

async function publish(tag) {
  const found = await findRelease(tag);
  if (!found) fail(`Release ${tag} not found`);
  await deleteAsset(found, RENDERER_ASSET);
  const release = await github('GET', `${repoPath}/releases/${found.id}`);
  const names = new Set(release.assets.map((a) => a.name));
  const missing = ASSETS.map(([, file]) => file).filter((f) => !names.has(f));
  if (missing.length) console.log(`${c.yellow('●')} Not in this release: ${missing.join(', ')}`);
  if (!release.draft) {
    done(`Release ${tag} is already published`);
    return release;
  }
  const updated = await github('PATCH', `${repoPath}/releases/${release.id}`, {
    draft: false,
    make_latest: tag.includes('-') ? 'false' : 'true',
  });
  done(`Release ${tag} published: ${updated.html_url}`);
  return updated;
}

function ensureCleanMain() {
  const branch = git('rev-parse', '--abbrev-ref', 'HEAD');
  if (branch !== 'main') fail(`Releases are cut from main, you are on ${branch}`);
  if (git('status', '--porcelain')) fail('Working tree has uncommitted changes. Commit or stash them first.');
  git('fetch', '--quiet', '--tags', 'origin');
  const behind = Number(git('rev-list', '--count', 'HEAD..origin/main'));
  if (behind > 0) fail(`main is ${behind} commit(s) behind origin/main. Pull first.`);
}

async function waitForRelease(tag) {
  step(`Waiting for CI to build and publish ${tag}`);
  const started = Date.now();
  let last = '';
  while (Date.now() - started < 60 * 60 * 1000) {
    const runs = await github('GET', `${repoPath}/actions/runs?event=push&per_page=10`).catch(() => null);
    const runInfo = runs?.workflow_runs?.find((r) => r.head_branch === tag);
    const status = runInfo ? `${runInfo.status}${runInfo.conclusion ? `/${runInfo.conclusion}` : ''}` : 'queued';
    if (status !== last) {
      console.log(`  ${c.dim(new Date().toLocaleTimeString())} ${status}${runInfo ? ` ${c.dim(runInfo.html_url)}` : ''}`);
      last = status;
    }
    if (runInfo?.status === 'completed') {
      if (runInfo.conclusion !== 'success') fail(`CI finished with ${runInfo.conclusion}: ${runInfo.html_url}`);
      const release = await findRelease(tag);
      done(`Released: ${release?.html_url ?? tag}`);
      return;
    }
    await new Promise((r) => setTimeout(r, 20_000));
  }
  fail('Timed out waiting for CI');
}

async function cut() {
  const kind = process.argv[2] && !process.argv[2].startsWith('--') ? process.argv[2] : 'patch';
  const local = flag('local');
  ensureCleanMain();

  const current = pkg().version;
  const version = bumpVersion(current, kind);
  const tag = `v${version}`;
  if (git('tag', '--list', tag)) fail(`Tag ${tag} already exists`);

  step(`Releasing ${c.bold(tag)} (was ${current})${local ? ' — building on this machine and the Linux VM' : ' — building in GitHub Actions'}`);
  if (version !== current) {
    writeVersion(version);
    git('add', 'package.json', 'package-lock.json', 'native/Cargo.toml', 'native/Cargo.lock');
    git('commit', '--quiet', '-m', local ? `Release ${version} [skip ci]` : `Release ${version}`);
  } else if (local) {
    git('commit', '--quiet', '--allow-empty', '-m', `Release ${version} [skip ci]`);
  }
  git('tag', '-a', tag, '-m', `Passtuck ${version}`);
  const sha = git('rev-parse', 'HEAD');

  if (!local) {
    await run('git', ['push', '--atomic', 'origin', 'main', tag], { cwd: ROOT });
    done(`Pushed ${tag}. CI builds Windows, macOS and Linux and publishes the release.`);
    console.log(`  ${c.dim(`https://github.com/${OWNER}/${REPO}/actions`)}`);
    if (flag('wait')) await waitForRelease(tag);
    return;
  }

  await run('git', ['push', '--atomic', 'origin', 'main', tag], { cwd: ROOT });
  await draft(tag, sha);
  await buildLocal(tag);
}

async function buildLocal(tag) {
  const env = { ...process.env, GH_TOKEN: githubToken() };
  const platform = isWindows ? 'Windows' : process.platform === 'darwin' ? 'macOS' : 'Linux';
  step(`Building ${platform} packages for ${tag}`);
  await run(process.execPath, [path.join(ROOT, 'scripts', 'renderer.mjs')], { label: 'renderer', cwd: ROOT });
  await electronBuilder([isWindows ? '--win' : process.platform === 'darwin' ? '--mac' : '--linux', '--publish', 'always'], { env });

  if (isWindows && !flag('no-linux')) {
    await run(process.execPath, [path.join(ROOT, 'scripts', 'vm.mjs'), 'build', '--publish'], { label: 'vm build', cwd: ROOT, env });
  }

  if (process.platform !== 'darwin' && !flag('no-mac')) await macViaCi(tag);

  await publish(tag);
}

async function macViaCi(tag) {
  const release = await findRelease(tag);
  if (!release) fail(`Release ${tag} not found`);
  if (!existsSync(path.join(ROOT, 'renderer', 'index.html'))) fail('renderer/ is empty. Run: npm run renderer');
  await uploadRenderer(release);
  try {
    await buildMacInCi(tag);
  } finally {
    await deleteAsset(release, RENDERER_ASSET);
  }
}

async function buildMacInCi(tag) {
  step(`Building macOS for ${tag} in GitHub Actions`);
  const workflowRuns = `${repoPath}/actions/workflows/release.yml/runs?event=workflow_dispatch&per_page=20`;
  const before = new Set(((await github('GET', workflowRuns).catch(() => null))?.workflow_runs ?? []).map((r) => r.id));
  await github('POST', `${repoPath}/actions/workflows/release.yml/dispatches`, { ref: 'main', inputs: { tag, platforms: 'mac' } });
  let runInfo = null;
  let last = '';
  const started = Date.now();
  while (Date.now() - started < 60 * 60 * 1000) {
    await new Promise((r) => setTimeout(r, 15_000));
    const runs = await github('GET', workflowRuns).catch(() => null);
    runInfo = runs?.workflow_runs?.find((r) => !before.has(r.id)) ?? runInfo;
    const status = runInfo ? `${runInfo.status}${runInfo.conclusion ? `/${runInfo.conclusion}` : ''}` : 'queued';
    if (status !== last) {
      console.log(`  ${c.dim(new Date().toLocaleTimeString())} ${status}${runInfo ? ` ${c.dim(runInfo.html_url)}` : ''}`);
      last = status;
    }
    if (runInfo?.status === 'completed') {
      if (runInfo.conclusion !== 'success') {
        throw new Error(`macOS build ${runInfo.conclusion}: ${runInfo.html_url}
Retry with: node scripts/release.mjs mac --tag ${tag}   (or publish without macOS using --no-mac)`);
      }
      done('macOS build uploaded');
      return;
    }
  }
  throw new Error('Timed out waiting for the macOS build');
}

const commands = {
  draft: async () => {
    const tag = String(arg('tag') ?? process.env.GITHUB_REF_NAME ?? '');
    if (!tag.startsWith('v')) fail('Pass --tag vX.Y.Z');
    const sha = String(arg('sha') ?? process.env.GITHUB_SHA ?? git('rev-parse', 'HEAD'));
    const release = await draft(tag, sha);
    if (process.env.GITHUB_OUTPUT) {
      writeFileSync(process.env.GITHUB_OUTPUT, `skip=${release.draft ? 'false' : 'true'}\n`, { flag: 'a' });
    }
  },
  resume: async () => {
    const tag = String(arg('tag') ?? `v${pkg().version}`);
    const release = await findRelease(tag);
    if (!release) fail(`No release ${tag} to resume. Start one with: npm run release -- --local`);
    if (!release.draft) fail(`Release ${tag} is already published`);
    if (git('rev-parse', 'HEAD') !== git('rev-list', '-n', '1', tag)) fail(`Check out ${tag} before resuming it`);
    await buildLocal(tag);
  },
  mac: async () => {
    const tag = String(arg('tag') ?? `v${pkg().version}`);
    await macViaCi(tag);
  },
  upload: async () => {
    const tag = String(arg('tag') ?? '');
    if (!tag.startsWith('v')) fail('Pass --tag vX.Y.Z');
    const release = await findRelease(tag);
    if (!release) fail(`Release ${tag} not found`);
    const files = process.argv.slice(3).filter((a) => !a.startsWith('--') && a !== tag && existsSync(a));
    if (!files.length) fail('No files to upload');
    for (const file of files) await uploadFile(release, file);
  },
  'fetch-renderer': async () => {
    const tag = String(arg('tag') ?? '');
    if (!tag.startsWith('v')) fail('Pass --tag vX.Y.Z');
    await fetchRenderer(tag);
  },
  publish: async () => {
    const tag = String(arg('tag') ?? process.env.GITHUB_REF_NAME ?? '');
    if (!tag.startsWith('v')) fail('Pass --tag vX.Y.Z');
    await publish(tag);
  },
};

const sub = process.argv[2];
if (sub && !commands[sub] && !sub.startsWith('--') && !/^(patch|minor|major|\d+\.\d+\.\d+(-[\w.]+)?)$/.test(sub)) {
  fail(`Unknown command "${sub}". Use patch, minor, major, x.y.z or one of: ${Object.keys(commands).join(', ')}`);
}
await (commands[sub] ?? cut)().catch((err) => fail(err.message));
