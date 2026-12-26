// Writes public/licenses.txt: every library that ends up in the app, with its license texts.
// Rust crates and npm packages are found by themselves; licenses/*.txt holds what they do not know.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const root = join(import.meta.dirname, '..');
const LICENSE = /^(licen[cs]e|copying|notice|copyright|unlicense)/i;
const targets = { darwin: 'aarch64-apple-darwin', win32: 'x86_64-pc-windows-msvc', linux: 'x86_64-unknown-linux-gnu' };

function texts(dir) {
  const files = readdirSync(dir, { withFileTypes: true }).filter((f) => f.isFile() && LICENSE.test(f.name) && !/\.(rs|js|html|tmpl)$/.test(f.name));
  return files.map((f) => readFileSync(join(dir, f.name), 'utf8').replace(/\r\n/g, '\n').trim()).filter(Boolean);
}

/** Crates linked into the program, without build tools, tests and our own. */
function crates() {
  const args = ['metadata', '--format-version=1', '--locked', '--filter-platform', targets[process.platform]];
  const meta = JSON.parse(execFileSync('cargo', args, { cwd: root, maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] }));
  const packages = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const macro = (id) => packages.get(id).targets.some((t) => t.kind.includes('proc-macro'));
  const seen = new Set();
  const queue = [meta.packages.find((p) => p.name === 'batch-stt').id];
  while (queue.length) {
    const id = queue.pop();
    if (seen.has(id) || macro(id)) continue;
    seen.add(id);
    for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) queue.push(d.pkg);
  }
  return [...seen].map((id) => packages.get(id)).filter((p) => p.source).map((p) => {
    const dir = dirname(p.manifest_path);
    const above = p.source.startsWith('git+') ? texts(join(dir, '..')) : [];
    return { name: p.name, version: p.version, license: p.license ?? 'see text', url: p.repository ?? p.homepage ?? `https://crates.io/crates/${p.name}`, by: p.authors, texts: [...texts(dir), ...above] };
  });
}

/** npm packages whose code is in the bundle: the dependencies, and Svelte's runtime. */
function modules() {
  const own = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  return [...Object.keys(own.dependencies), 'svelte', 'esm-env'].map((name) => {
    const dir = join(root, 'node_modules', name);
    const p = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
    const url = typeof p.repository === 'string' ? p.repository : (p.repository?.url ?? `https://www.npmjs.com/package/${name}`);
    return { name, version: p.version, license: p.license, url: url.replace(/^git\+|\.git$/g, ''), by: [], texts: texts(dir) };
  });
}

const found = [...crates(), ...modules()].sort((a, b) => a.name.localeCompare(b.name));
const common = join(root, 'licenses/common');
for (const p of found) {
  if (p.texts.length) continue;
  // Some packages only name their license. Then licenses/common has the text of the package or the standard one.
  const id = [p.name, ...p.license.split(/\s+(?:OR|AND)\s+|\//).map((s) => s.replace(/[()]/g, '').trim())].find((s) => existsSync(join(common, `${s}.txt`)));
  if (!id) throw new Error(`No license text for ${p.name} (${p.license}). Add licenses/common/<license>.txt`);
  const by = id !== p.name && p.by.length ? `Copyright: ${p.by.join(', ')}\n\n` : '';
  p.texts = [by + readFileSync(join(common, `${id}.txt`), 'utf8').trim()];
}

// The same text is printed once, below everything it applies to.
const groups = new Map();
for (const p of found) for (const text of new Set(p.texts)) groups.set(text, [...(groups.get(text) ?? []), p]);
const line = '-'.repeat(72);
const label = (p) => `${p.name} ${p.version} (${p.license})\n  ${p.url}`;
// Each platform has its own engine, see whisper/src/lib.rs.
const absent = process.platform === 'darwin' ? 'whisper.cpp.txt' : 'mlx.txt';
const extra = readdirSync(join(root, 'licenses')).filter((f) => f.endsWith('.txt') && f !== absent).sort().map((f) => readFileSync(join(root, 'licenses', f), 'utf8').trim());
const parts = [
  'BatchSTT contains software by others. The source code of each is at the address given.',
  ...extra,
  ...[...groups].map(([text, list]) => `${list.map(label).join('\n')}\n\n${text}`),
];
mkdirSync(join(root, 'public'), { recursive: true });
writeFileSync(join(root, 'public/licenses.txt'), parts.join(`\n\n${line}\n\n`) + '\n');
console.log(`licenses.txt: ${found.length} libraries`);
