// node bench/tunnel.mjs exact|bodies|shedding|wing|section|aircraft|moving|speed, needs Chrome and a graphics card
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const slab = { slab: 1, levels: 5 };
const sets = {
  exact: [['vortex'], ['channel'], ['rounding'], ['mass'], ['frame'], ['empty', { path: 8 }]],
  bodies: [['ball', { re: 100 }], ['ball', { re: 300, cells: 4e5 }], ...[10, 20, 30, 40].map((alpha) => ['plate', { alpha }])],
  shedding: [['ball', { re: 300, cells: 1.2e6, time: 150 }]],
  wing: [['wing', { cells: 2e6, time: 16 }], ['wing', { cells: 6e6, time: 16 }], ['wing', { cells: 6e6, time: 16, alpha: 8 }], ['wing', { cells: 14e6, time: 12 }]],
  section: [['wing', { ...slab, cells: 3e5, time: 15 }], ['wing', { ...slab, cells: 8e5, time: 15 }], ['wing', { ...slab, cells: 2.4e6, time: 15 }]],
  aircraft: [['glider'], ['glider', { half: 0, alpha: 0 }], ['glider', { half: 0, alpha: 2, beta: 6 }], ['glider', { pitch: 3 }], ['glider', { gust: 2 }]],
  moving: [['unsteady', { k: 0.1, cycles: 2 }], ['unsteady', { k: 0.2, cycles: 2.5 }], ['unsteady', { gust: 1 }], ['smoke']],
  speed: [['speed']],
};
const name = process.argv[2] ?? 'exact';
if (!(name in sets)) { console.error(`one of ${Object.keys(sets).join(' ')}`); process.exit(2); }
const args = sets[name].map(([c, o]) => (o ? `${c}:${JSON.stringify(o)}` : c));
process.exit(spawnSync(process.execPath, [fileURLToPath(new URL('../tunnel/test/run.mjs', import.meta.url)), ...args], { stdio: 'inherit' }).status ?? 1);
