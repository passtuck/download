import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { OWNER, REPO, ROOT, arg, c, done, fail, flag, git, github, githubToken, pkg, run, step } from './lib.mjs';

const ASSETS = [
  ['Windows', 'Passtuck-Setup-x64.exe'],
  ['macOS (Apple Silicon + Intel)', 'Passtuck-universal.dmg'],
  ['Linux AppImage', 'Passtuck-x86_64.AppImage'],
  ['Linux .deb (Ubuntu, Debian, Mint)', 'Passtuck-amd64.deb'],
  ['Linux .rpm (Fedora, openSUSE, RHEL)', 'Passtuck-x86_64.rpm'],
];

const repoPath = `/repos/${OWNER}/${REPO}`;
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

async function deleteAsset(release, name) {
  const fresh = await github('GET', `${repoPath}/releases/${release.id}`);
  for (const a of fresh.assets.filter((x) => x.name === name)) await github('DELETE', `${repoPath}/releases/assets/${a.id}`);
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
    'Passtuck checks for new versions on start and every few hours. On Windows and with the AppImage it downloads them in the background and asks to restart; on macOS and with deb or rpm it offers the download page.',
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
  const release = await github('GET', `${repoPath}/releases/${found.id}`);
  const names = new Set(release.assets.map((a) => a.name));
  const missing = ASSETS.map(([, file]) => file).filter((f) => !names.has(f));
  if (missing.length) fail(`Not uploaded: ${missing.join(', ')}`);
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
  ensureCleanMain();

  const current = pkg().version;
  const version = bumpVersion(current, kind);
  const tag = `v${version}`;
  if (git('tag', '--list', tag)) fail(`Tag ${tag} already exists`);

  step(`Releasing ${c.bold(tag)} (was ${current}) — building in GitHub Actions`);
  if (version !== current) {
    writeVersion(version);
    git('add', 'package.json', 'package-lock.json', 'native/Cargo.toml', 'native/Cargo.lock');
    git('commit', '--quiet', '-m', `Release ${version}`);
  }
  git('tag', '-a', tag, '-m', `Passtuck ${version}`);
  await run('git', ['push', '--atomic', 'origin', 'main', tag], { cwd: ROOT });
  done(`Pushed ${tag}. CI builds Windows, macOS and Linux and publishes the release.`);
  console.log(`  ${c.dim(`https://github.com/${OWNER}/${REPO}/actions`)}`);
  if (flag('wait')) await waitForRelease(tag);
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
  upload: async () => {
    const tag = String(arg('tag') ?? '');
    if (!tag.startsWith('v')) fail('Pass --tag vX.Y.Z');
    const release = await findRelease(tag);
    if (!release) fail(`Release ${tag} not found`);
    const files = process.argv.slice(3).filter((a) => !a.startsWith('--') && a !== tag && existsSync(a));
    if (!files.length) fail('No files to upload');
    for (const file of files) await uploadFile(release, file);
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
