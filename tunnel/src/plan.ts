import type { Triple } from './lattice.ts';
import type { Mesh } from './voxel.ts';
import type { Window } from './nest.ts';

export interface Level { origin: Triple; spacing: number; size: Triple; window?: Window }

// room around the aircraft in mean chords: ahead, behind, side, above and below; the coarsest box adds shares of the span
const ROOM = [
  { ahead: 0.25, behind: 0.6, side: 0.25, up: 0.3 },
  { ahead: 0.7, behind: 3, side: 0.7, up: 0.9 },
  { ahead: 1.6, behind: 6, side: 1.7, up: 2.2 },
  { ahead: 4, behind: 9, side: 4, up: 4.5 },
  { ahead: 8, behind: 14, side: 8, up: 8 },
  { ahead: 20, behind: 24, side: 20, up: 20 },
];

export function bounds(parts: Mesh[], half: boolean): [Triple, Triple] {
  const lo: Triple = [Infinity, Infinity, Infinity], hi: Triple = [-Infinity, -Infinity, -Infinity];
  for (const { positions } of parts) for (let i = 0; i < positions.length; i++) { lo[i % 3] = Math.min(lo[i % 3], positions[i]); hi[i % 3] = Math.max(hi[i % 3], positions[i]); }
  if (half) lo[1] = 0;
  return [lo, hi];
}

export const cellsOf = (levels: Level[]) => levels.reduce((n, l) => n + l.size[0] * l.size[1] * l.size[2], 0);

// levels from the coarsest to the finest, `h` is the spacing of the finest
export function layout([lo, hi]: [Triple, Triple], mac: number, half: boolean, depth: number, h: number, wake: number, slab: boolean): Level[] {
  const outer = slab ? 0 : 0.3 * (hi[1] - lo[1]) * (half ? 2 : 1), levels: Level[] = [];
  for (let i = depth - 1; i >= 0; i--) {
    const spacing = h * 2 ** i, room = ROOM[slab && i > 2 ? i + 1 : i], r = { ...room, behind: Math.max(room.behind, wake + 0.6 * i) }, add = i === depth - 1 ? outer : 0;
    const a = [lo[0] - r.ahead * mac - add, half ? 0 : lo[1] - r.side * mac - add, lo[2] - r.up * mac - add];
    const b = [hi[0] + r.behind * mac + add, hi[1] + r.side * mac + add, hi[2] + r.up * mac + add];
    const up = levels.at(-1);
    if (!up) {
      const n = a.map((v, k) => (slab && k === 1 ? 2 : Math.ceil((b[k] - v) / spacing / 4) * 4));
      const origin = a.map((v, k) => (k === 1 && half ? 0 : (v + b[k] - n[k] * spacing) / 2) - spacing / 2) as Triple;
      levels.push({ origin, spacing, size: n.map((v) => v + 2) as Triple });
      continue;
    }
    const from = a.map((v, k) => (k === 1 && (half || slab) ? 1 : Math.max(4, Math.floor((v - up.origin[k]) / up.spacing + 0.5)))) as Triple;
    const to = b.map((v, k) => (slab && k === 1 ? up.size[1] - 1 : Math.min(up.size[k] - 4, Math.ceil((v - up.origin[k]) / up.spacing + 0.5)))) as Triple;
    levels.push({ spacing, origin: from.map((v, k) => up.origin[k] + up.spacing * (v - 0.75)) as Triple, size: from.map((v, k) => 2 * (to[k] - v) + 2) as Triple,
      window: { from, to, open: [[1, half || slab ? 0 : 1, 1], [1, slab ? 0 : 1, 1]], wrap: slab } });
  }
  return levels;
}

export function plan(parts: Mesh[], mac: number, half: boolean, budget: number, depth: number, wake: number, slab = false): Level[] {
  const box = bounds(parts, half);
  let small = mac / 1000, big = mac;
  for (let i = 0; i < 40; i++) {
    const h = Math.sqrt(small * big);
    if (cellsOf(layout(box, mac, half, depth, h, wake, slab)) > budget) small = h; else big = h;
  }
  return layout(box, mac, half, depth, big, wake, slab);
}
