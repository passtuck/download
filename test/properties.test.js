const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const os = require('node:os');
const path = require('node:path');
const { after, test } = require('node:test');
const fc = require('fast-check');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'passtuck-test-'));
const load = Module._load;
Module._load = (name, ...rest) => (name === 'electron' ? { app: { isPackaged: true, getPath: () => dir } } : load(name, ...rest));
Object.defineProperty(process, 'platform', { value: 'linux' });
process.env.XDG_CONFIG_HOME = dir;

const config = require('../src/config.cjs');
const autostart = require('../src/autostart.cjs');

const runs = Number(process.env.PROPERTY_RUNS ?? 200);

after(() => fs.rmSync(dir, { recursive: true, force: true }));

test('server address is a secure origin or is refused', () => {
  fc.assert(
    fc.property(fc.oneof(fc.string(), fc.anything(), fc.webUrl({ validSchemes: ['http', 'https', 'ftp', 'file'] })), (value) => {
      let origin;
      try {
        origin = config.normalizeServer(value);
      } catch {
        return;
      }
      const url = new URL(origin);
      assert.equal(url.origin, origin);
      assert.ok(url.protocol === 'https:' || ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname));
    }),
    { numRuns: runs * 5 },
  );
});

test('a damaged settings file falls back to defaults', () => {
  const file = path.join(dir, 'broken.json');
  fc.assert(
    fc.property(fc.string(), (text) => {
      fs.writeFileSync(file, text);
      const fallback = {};
      let expected = fallback;
      try {
        expected = JSON.parse(text);
      } catch {}
      assert.deepEqual(config.readJson(file, fallback), expected);
    }),
    { numRuns: runs },
  );
});

test('autostart keeps any program path intact on one line', async () => {
  const file = path.join(dir, 'autostart', 'passtuck.desktop');
  await fc.assert(
    fc.asyncProperty(fc.stringMatching(/^[\x20-\x7e]{1,40}$/), async (name) => {
      const bin = `/opt/${name}`;
      process.env.APPIMAGE = bin;
      await autostart.set(true);
      const lines = fs.readFileSync(file, 'utf8').split('\n').filter((l) => l.startsWith('Exec='));
      assert.equal(lines.length, 1);
      const value = lines[0].slice(5).replaceAll('\\\\', '\\');
      const quoted = value.match(/^"((?:[^"\\`$]|\\["\\`$])*)" --hidden$/);
      assert.ok(quoted, value);
      assert.equal(quoted[1].replaceAll('%%', '%').replace(/\\(["\\`$])/g, '$1'), bin);
    }),
    { numRuns: runs },
  );
});
