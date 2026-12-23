// node scripts/check.mjs [--dist NAME] [--plan PLAN.mjs] [--out DIR] [--gpu] [--no-types] [--no-tests] [--no-build]
// types, unit tests, build; with --plan also pictures, in software unless --gpu. --dist a builds into _scratch/dist-a instead of dist/.
// A failed step does not stop the next one, the exit code tells.
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..');
const modules = join(app, '..', 'node_modules');
const argv = process.argv.slice(2);
const flag = (name) => {
  const i = argv.indexOf(name);
  return i < 0 ? null : argv[i + 1];
};
const name = flag('--dist');
const dist = name ? join(app, '..', '_scratch', `dist-${name}`) : join(app, 'dist');
const failed = [];

function step(title, args) {
  const t0 = Date.now();
  const r = spawnSync(process.execPath, args, { cwd: app, stdio: 'inherit' });
  console.log(`-- ${title}: ${r.status === 0 ? 'ok' : 'FAILED'} in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
  if (r.status !== 0) failed.push(title);
  return r.status === 0;
}

if (!argv.includes('--no-types')) step('types', [join(modules, 'typescript', 'bin', 'tsc'), '--noEmit']);
if (!argv.includes('--no-tests')) step('tests', [join(modules, 'vitest', 'vitest.mjs'), 'run']);
const built = !argv.includes('--no-build') && step('build', [join(modules, 'vite', 'bin', 'vite.js'), 'build', '--outDir', dist, '--emptyOutDir']);
const plan = flag('--plan');
if (plan && built) step('pictures', [join(app, 'scripts', 'shots.mjs'), plan, ...(argv.includes('--gpu') ? [] : ['--no-gpu']), '--dist', dist, ...(flag('--out') ? ['--out', flag('--out')] : [])]);
if (failed.length) console.log(`-- failed: ${failed.join(', ')}`);
process.exit(failed.length ? 1 : 0);
