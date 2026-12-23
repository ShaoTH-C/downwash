import { C, opposite } from './d3q19.ts';
import type { Triple } from './lattice.ts';

export interface Mesh { positions: Float32Array; normals: Float32Array; indices: Uint32Array }

export interface Cut {
  solid: Uint8Array;
  cell: Uint32Array;
  what: Uint32Array;          // direction, 32 when the cell behind is no fluid, distance in the upper half
  watch: Uint32Array;         // cells next to the surface
  wall: Float32Array;         // per watched cell: normal, distance to the surface
  volume: number;             // cells
  front: number;              // area seen from ahead, cells
  weights?: { index: Int32Array; weight: Float32Array };
}

export const NEAR = 4;

class Bag {
  data = new Float64Array(1 << 16);
  n = 0;
  add(v: number) {
    if (this.n === this.data.length) { const d = new Float64Array(2 * this.n); d.set(this.data); this.data = d; }
    this.data[this.n++] = v;
  }
}

// every line of cell centres along a direction, and where the triangle crosses it
function trace(p: Float64Array, index: Uint32Array, c: Triple | readonly [number, number, number], hit: (a: number, b: number, s: number, sign: number, t: number) => void) {
  const m = c.findIndex((v) => v !== 0), A = m === 0 ? 1 : 0, B = m === 2 ? 1 : 2, turn = m === 1 ? -1 : 1;
  const a = [0, 0, 0], b = [0, 0, 0], s = [0, 0, 0];
  for (let t = 0; t < index.length; t += 3) {
    for (let k = 0; k < 3; k++) {
      const i = 3 * index[t + k], w = p[i + m];
      s[k] = w; a[k] = p[i + A] - c[A] * w; b[k] = p[i + B] - c[B] * w;
    }
    const area = (a[1] - a[0]) * (b[2] - b[0]) - (a[2] - a[0]) * (b[1] - b[0]);
    if (area === 0) continue;
    const sign = area * turn > 0 ? 1 : -1;
    const first = Math.ceil(Math.min(a[0], a[1], a[2])), last = Math.ceil(Math.max(a[0], a[1], a[2])) - 1;
    for (let row = first; row <= last; row++) {
      let b0 = 0, s0 = 0, b1 = 0, s1 = 0, n = 0;
      for (let k = 0; k < 3; k++) {
        let i = k, j = (k + 1) % 3;
        if ((a[i] < row) === (a[j] < row)) continue;
        if (a[i] > a[j]) { const x = i; i = j; j = x; }
        const f = (row - a[i]) / (a[j] - a[i]), bb = b[i] + f * (b[j] - b[i]), ss = s[i] + f * (s[j] - s[i]);
        if (n++ === 0) { b0 = bb; s0 = ss; } else { b1 = bb; s1 = ss; }
      }
      if (n < 2) continue;
      if (b0 > b1) { let x = b0; b0 = b1; b1 = x; x = s0; s0 = s1; s1 = x; }
      const end = Math.ceil(b1);
      for (let col = Math.ceil(b0); col < end; col++) hit(row, col, s0 + ((col - b0) / (b1 - b0)) * (s1 - s0), sign, t);
    }
  }
}

export function cut(parts: Mesh[], origin: Triple, spacing: number, size: Triple): Cut {
  const [nx, ny, nz] = size, cells = nx * ny * nz;
  const solid = new Uint8Array(cells), change = new Int8Array(cells), bag = new Bag();
  const strideOf = (c: readonly number[]) => c[0] + (c[1] + c[2] * ny) * nx;
  const inside = (x: number, y: number, z: number) => x > 0 && y > 0 && z > 0 && x < nx - 1 && y < ny - 1 && z < nz - 1;
  const grid = parts.map((part) => {
    const p = new Float64Array(part.positions.length);
    for (let i = 0; i < p.length; i++) p[i] = (part.positions[i] - origin[i % 3]) / spacing;
    return p;
  });
  for (const [k, part] of parts.entries()) {
    const p = grid[k];
    for (let d = 1; d < 19; d += 2) {
      const c = C[d], m = c.findIndex((v) => v !== 0), A = m === 0 ? 1 : 0, B = m === 2 ? 1 : 2, back = opposite(d), jump = strideOf(c);
      const at: Triple = [0, 0, 0];
      trace(p, part.indices, c, (a, b, s, sign) => {
        const k = Math.ceil(s);
        if (d === 1 && a >= 0 && b >= 0 && a < ny && b < nz && k < nx) change[Math.max(k, 0) + (a + b * ny) * nx] -= sign;
        at[m] = k; at[A] = a + c[A] * k; at[B] = b + c[B] * k;
        const n = at[0] + (at[1] + at[2] * ny) * nx, q = Math.round((k - s) * 65535);
        if (inside(at[0], at[1], at[2])) bag.add((n * 32 + back) * 65536 + q);
        if (inside(at[0] - c[0], at[1] - c[1], at[2] - c[2])) bag.add(((n - jump) * 32 + d) * 65536 + 65535 - q);
      });
    }
  }
  let volume = 0, front = 0;
  for (let row = 0; row < cells; row += nx) {
    let w = 0; const before = volume;
    for (let x = 0; x < nx; x++) { w += change[row + x]; if (w !== 0) { solid[row + x] = 1; volume++; } }
    if (volume > before) front++;
  }
  const sorted = bag.data.subarray(0, bag.n).sort();
  const cell = new Uint32Array(sorted.length + (sorted.length >> 1) + 64), what = new Uint32Array(cell.length), watch = new Uint32Array(sorted.length);
  let n = 0, w = 0;
  const jumps = C.map(strideOf), gap = new Int32Array(19);
  for (let i = 0; i < sorted.length;) {
    const at = Math.floor(sorted[i] / 2097152);
    gap.fill(-1);
    for (; i < sorted.length && Math.floor(sorted[i] / 2097152) === at; i++) {
      const low = sorted[i] - at * 2097152, d = Math.floor(low / 65536);
      if (gap[d] < 0) gap[d] = low % 65536;
    }
    if (solid[at]) continue;
    // a neighbour that is solid without a crossing: two surfaces inside one link, or a mesh with a hole
    for (let d = 1; d < 19; d++) if (gap[d] < 0 && solid[at + jumps[d]]) gap[d] = 32768;
    watch[w++] = at;
    for (let d = 1; d < 19; d++) {
      if (gap[d] < 0) continue;
      const alone = gap[opposite(d)] >= 0 ? 32 : 0;
      cell[n] = at; what[n++] = d | alone | (gap[d] * 65536);
    }
  }
  const cellsNear = watch.slice(0, w);
  return { solid, cell: cell.slice(0, n), what: what.slice(0, n), watch: cellsNear, wall: normals(parts, grid, size, cellsNear), volume, front };
}

// normal and distance of the surface as each cell sees it, from the triangles its links cross
function normals(parts: Mesh[], grid: Float64Array[], [nx, ny, nz]: Triple, watch: Uint32Array) {
  const slot = new Int32Array(nx * ny * nz).fill(-1), sum = new Float32Array(3 * watch.length), wall = new Float32Array(4 * watch.length);
  watch.forEach((c, i) => { slot[c] = i; });
  for (let i = 0; i < watch.length; i++) wall[4 * i + 3] = 9;
  for (const [part, { indices }] of parts.entries()) {
    const p = grid[part], n = new Float32Array(indices.length);
    for (let t = 0; t < indices.length; t += 3) {
      const [a, b, c] = [3 * indices[t], 3 * indices[t + 1], 3 * indices[t + 2]], u = [p[b] - p[a], p[b + 1] - p[a + 1], p[b + 2] - p[a + 2]], v = [p[c] - p[a], p[c + 1] - p[a + 1], p[c + 2] - p[a + 2]];
      const x = u[1] * v[2] - u[2] * v[1], y = u[2] * v[0] - u[0] * v[2], z = u[0] * v[1] - u[1] * v[0], l = Math.hypot(x, y, z) || 1;
      n.set([x / l, y / l, z / l], t);
    }
    for (let d = 1; d < 19; d += 2) {
      const c = C[d], m = c.findIndex((v) => v !== 0), A = m === 0 ? 1 : 0, B = m === 2 ? 1 : 2, at = [0, 0, 0];
      const see = (x: number, y: number, z: number, gap: number, t: number) => {
        if (x < 0 || y < 0 || z < 0 || x >= nx || y >= ny || z >= nz) return;
        const i = slot[x + (y + z * ny) * nx], out = -(c[0] * n[t] + c[1] * n[t + 1] + c[2] * n[t + 2]) * Math.sign(gap);
        if (i < 0 || out <= 0) return;
        const far = Math.abs(gap) * out;
        for (let k = 0; k < 3; k++) sum[3 * i + k] += n[t + k] / (far + 0.05);
        if (far < wall[4 * i + 3]) wall[4 * i + 3] = far;
      };
      trace(p, indices, c, (a, b, s, _, t) => {
        const k = Math.ceil(s);
        at[m] = k; at[A] = a + c[A] * k; at[B] = b + c[B] * k;
        see(at[0], at[1], at[2], Math.min(s - k, -1e-6), t);
        see(at[0] - c[0], at[1] - c[1], at[2] - c[2], s - k + 1, t);
      });
    }
  }
  for (let i = 0; i < watch.length; i++) {
    const l = Math.hypot(sum[3 * i], sum[3 * i + 1], sum[3 * i + 2]) || 1;
    for (let k = 0; k < 3; k++) wall[4 * i + k] = sum[3 * i + k] / l;
  }
  return wall;
}

// for every vertex the cells in front of it that carry its pressure
export function attach(parts: Mesh[], origin: Triple, spacing: number, size: Triple, watch: Uint32Array, half: boolean) {
  const [nx, ny, nz] = size, where = new Map<number, number>();
  watch.forEach((c, i) => where.set(c, i));
  const count = parts.reduce((s, p) => s + p.positions.length / 3, 0);
  const index = new Int32Array(count * NEAR).fill(-1), weight = new Float32Array(count * NEAR);
  let v = 0;
  for (const part of parts) for (let i = 0; i < part.positions.length; i += 3, v++) {
    const mirrored = half && part.positions[i + 1] < 0 ? -1 : 1;
    const x = (part.positions[i] - origin[0]) / spacing, y = (mirrored * part.positions[i + 1] - origin[1]) / spacing, z = (part.positions[i + 2] - origin[2]) / spacing;
    const n = [part.normals[i], mirrored * part.normals[i + 1], part.normals[i + 2]];
    const X = Math.round(x), Y = Math.round(y), Z = Math.round(z);
    const best: [number, number][] = [];
    for (let c = Z - 2; c <= Z + 2; c++) for (let b = Y - 2; b <= Y + 2; b++) for (let a = X - 2; a <= X + 2; a++) {
      if (a < 0 || b < 0 || c < 0 || a >= nx || b >= ny || c >= nz) continue;
      const k = where.get(a + (b + c * ny) * nx);
      if (k === undefined) continue;
      const dx = a - x, dy = b - y, dz = c - z, out = dx * n[0] + dy * n[1] + dz * n[2], off = dx * dx + dy * dy + dz * dz;
      if (out > 0.3 * Math.sqrt(off)) best.push([off - 0.5 * out * out, k]);
    }
    best.sort((p, q) => p[0] - q[0]);
    let sum = 0;
    for (const [d] of best.slice(0, NEAR)) sum += 1 / (d + 0.1);
    best.slice(0, NEAR).forEach(([d, k], j) => { index[v * NEAR + j] = k; weight[v * NEAR + j] = 1 / (d + 0.1) / sum; });
  }
  // vertices inside another part or a sharp edge take the value of a neighbour
  let base = 0;
  for (const { indices, positions } of parts) {
    for (let again = true, round = 0; again && round < 12; round++) {
      again = false;
      for (let t = 0; t < indices.length; t++) {
        const a = NEAR * (base + indices[t]), b = NEAR * (base + indices[t % 3 === 2 ? t - 2 : t + 1]);
        if (index[a] >= 0 === index[b] >= 0) continue;
        const [to, from] = index[a] < 0 ? [a, b] : [b, a];
        index.copyWithin(to, from, from + NEAR); weight.copyWithin(to, from, from + NEAR); again = true;
      }
    }
    base += positions.length / 3;
  }
  return { index, weight };
}

// mixing length of a turbulent layer of the given thickness (cells), Escudier 1966: 0.41 y up to 0.09 of the thickness
export function mix(c: Cut, [nx, ny, nz]: Triple, thickness: number) {
  const reach = Math.min(12, Math.ceil(thickness)), most = 0.09 * thickness, away = new Float32Array(nx * ny * nz).fill(99), { watch, wall, solid } = c;
  for (let k = 0; k < watch.length; k++) {
    const x = watch[k] % nx, y = Math.floor(watch[k] / nx) % ny, z = Math.floor(watch[k] / (nx * ny)), n = wall.subarray(4 * k, 4 * k + 4);
    for (let s = 0; s <= reach; s++) for (let q = 0; q < 8; q++) {
      const a = Math.floor(x + s * n[0]) + (q & 1), b = Math.floor(y + s * n[1]) + ((q >> 1) & 1), d = Math.floor(z + s * n[2]) + (q >> 2);
      if (a < 0 || b < 0 || d < 0 || a >= nx || b >= ny || d >= nz) continue;
      const i = a + (b + d * ny) * nx, off = (a - x) * n[0] + (b - y) * n[1] + (d - z) * n[2] + n[3];
      if (off > 0 && off < away[i]) away[i] = off;
    }
  }
  for (let i = 0; i < away.length; i++) if (away[i] < thickness && !(solid[i] & 1)) solid[i] |= Math.min(63, Math.round(63 * Math.min(0.41 * away[i], most))) << 2;
}
