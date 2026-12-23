// node scripts/wasm.mjs [--from BRANCH [--with BRANCH:PATH,PATH]] [--jobs N] [--fast]
// Builds crates/wasm into src/engine/pkg. --from main builds a snapshot of that branch instead of the working tree.
import { spawnSync } from 'node:child_process';
import { mkdirSync, rmSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..');
const root = join(app, '..');
const out = join(app, 'src', 'engine', 'pkg');
const target = join(root, 'target');
const argv = process.argv.slice(2);
const from = argv.includes('--from') ? argv[argv.indexOf('--from') + 1] : null;
const jobs = argv.includes('--jobs') ? argv[argv.indexOf('--jobs') + 1] : '4';

function sh(cmd, args, more = {}) {
  const r = spawnSync(cmd, args, { cwd: root, stdio: 'inherit', ...more });
  if (r.status !== 0) process.exit(r.status ?? 1);
  return r;
}

let source = root;
if (from) {
  source = join(root, '_scratch', 'engine-src');
  rmSync(source, { recursive: true, force: true });
  mkdirSync(source, { recursive: true });
  const tar = sh('git', ['archive', '--format=tar', from, 'Cargo.toml', 'Cargo.lock', 'crates'], { stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28 });
  sh('tar', ['-x', '-f', '-'], { cwd: source, stdio: ['pipe', 'inherit', 'inherit'], input: tar.stdout });
  console.log(`engine of ${from} at ${sh('git', ['rev-parse', '--short', from], { stdio: ['ignore', 'pipe', 'inherit'] }).stdout.toString().trim()}`);
  // --with BRANCH:PATH,PATH lays files of another branch over the snapshot
  for (let i = argv.indexOf('--with'); i >= 0; i = argv.indexOf('--with', i + 1)) {
    const [branch, paths] = argv[i + 1].split(':');
    const more = sh('git', ['archive', '--format=tar', branch, ...paths.split(',')], { stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28 });
    sh('tar', ['-x', '-f', '-'], { cwd: source, stdio: ['pipe', 'inherit', 'inherit'], input: more.stdout });
    console.log(`with ${paths} of ${branch}`);
  }
}

// the network and the dense solver are written for SIMD
const env = { ...process.env, RUSTFLAGS: '-C target-feature=+simd128' };
sh('cargo', ['build', '--target', 'wasm32-unknown-unknown', '--release', '-p', 'wasm', '-j', jobs, '--manifest-path', join(source, 'Cargo.toml'), '--target-dir', target], { env });
mkdirSync(out, { recursive: true });
sh('wasm-bindgen', ['--target', 'web', '--out-dir', out, '--out-name', 'wasm', join(target, 'wasm32-unknown-unknown', 'release', 'wasm.wasm')]);
const file = join(out, 'wasm_bg.wasm');
if (!argv.includes('--fast')) sh('wasm-opt', ['-O3', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '--enable-simd', '-o', file, file]);
console.log(`${file} ${(statSync(file).size / 1024).toFixed(0)} KB`);
