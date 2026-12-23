import { BATCH, Lattice, STRIDE, still } from './lattice.ts';
import type { Motion, Triple } from './lattice.ts';
import { Nest, maps } from './nest.ts';
import { bounds, cellsOf, plan } from './plan.ts';
import type { Level } from './plan.ts';
import { FAR, MIRROR, NEST, OUT, paint, RING, shrink, swirl, WRAP } from './shaders.ts';
import { check } from './checks.ts';
import type { Check } from './checks.ts';
import { C, W } from './d3q19.ts';
import { Smoke } from './smoke.ts';
import { attach, cut, mix, NEAR } from './voxel.ts';
import type { Cut, Mesh } from './voxel.ts';
import type { Job } from './voxel.worker.ts';

export type Vec3 = [number, number, number];

export interface Wave { amplitude: number; frequency: number }                  // degrees, Hz
export interface Wind { kind: 'gust'; direction: 'up' | 'side' | 'head'; size: number; length: number; at: number }   // m/s, m, m

export interface TunnelSpec {
  parts: Mesh[];
  speed: number; viscosity: number; density: number;
  alpha: number; beta: number;                        // degrees
  reference: { area: number; span: number; mac: number; at: Vec3 };
  cells: number;
  half: boolean;
  slab?: boolean;                                     // a section: the flow repeats in y, coefficients per slab
  levels?: number;                                    // nested grids, 1 to 5
  wake?: number;                                      // mean chords behind the aircraft in the finest grid
  bits?: 16 | 32;
  smagorinsky?: number;
  bulk?: number;
  walls?: 'model' | 'resolved' | 'free';
  pitch?: Wave;                                       // about reference.at, on top of alpha
  wind?: Wind[];                                      // one minus cosine, its front reaches reference.at after `at` metres; one across the stream, any number ahead
}

export interface Box { origin: Vec3; spacing: number; size: Vec3 }
export interface Grid extends Box { velocity: GPUTexture; vortex: GPUTexture }

export interface Coefficients { CL: number; CD: number; CY: number; Cl: number; Cm: number; Cn: number }
export interface Forces {
  t: Float64Array;                                    // seconds since the start
  force: Float32Array; moment: Float32Array;          // xyz per entry, N and N m, about reference.at
  coefficients: Float32Array;                         // CL CD CY Cl Cm Cn per entry
  mean: Coefficients;                                 // over the second half of the time since the last change
  drift: Coefficients;                                // last quarter minus the one before
}

const U = 0.07;
const NAMES = ['CL', 'CD', 'CY', 'Cl', 'Cm', 'Cn'] as const;
const named = (v: number[]) => Object.fromEntries(NAMES.map((n, i) => [n, v[i]])) as unknown as Coefficients;

function voxels(job: Job): Promise<Cut> {
  if (typeof Worker === 'undefined') {
    const c = cut(job.parts, job.origin, job.spacing, job.size);
    if (job.layer) mix(c, job.size, job.layer);
    return Promise.resolve({ ...c, weights: attach(job.parts, job.origin, job.spacing, job.size, c.watch, job.half) });
  }
  return new Promise((done, fail) => {
    const w = new Worker(new URL('./voxel.worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (e: MessageEvent<Cut>) => { done(e.data); w.terminate(); };
    w.onerror = (e) => { fail(new Error(e.message)); w.terminate(); };
    w.postMessage(job);
  });
}

export class Tunnel {
  readonly box: { origin: Vec3; size: Vec3 };
  readonly levels: Grid[];
  readonly fields: { velocity: GPUTexture; vortex: GPUTexture };
  readonly cells: number;
  readonly bits: 16 | 32;
  t = 0;
  private device: GPUDevice;
  private spec: TunnelSpec;
  private grids: Lattice[];
  private nests: Nest[];
  private plan: Level[];
  private cut: Cut;
  private pictures: ((p: GPUComputePassEncoder) => void)[];
  private staging: GPUBuffer[];
  private smokes: Smoke[] = [];
  private turn = 0;
  private cost = 0;                                   // ms per coarse step
  private last = 1;
  private busy = false;
  private wind: Vec3;
  private goal: Vec3;
  private left = 0;                                   // coarse steps until the wind has turned
  private rows: number[][] = [];                      // t, force, moment since the last call of forces()
  private log: number[][] = [];                       // t and coefficients, bins of one coarse step
  private since = 0;

  private constructor(device: GPUDevice, spec: TunnelSpec, levels: Level[], grids: Lattice[], nests: Nest[], c: Cut, textures: { velocity: GPUTexture; vortex: GPUTexture }[], pictures: Tunnel['pictures']) {
    this.device = device; this.spec = spec; this.plan = levels; this.grids = grids; this.nests = nests; this.cut = c; this.pictures = pictures;
    this.bits = grids[0].half ? 16 : 32;
    this.levels = levels.map((l, i) => ({ origin: l.origin.map((v) => v + l.spacing / 2) as Vec3, spacing: l.spacing, size: l.size.map((v) => v - 2) as Vec3, ...textures[i] }));
    const { origin, spacing, size } = this.levels[0];
    this.box = { origin, size: size.map((v) => v * spacing) as Vec3 };
    this.fields = textures[0];
    this.cells = cellsOf(levels);
    this.wind = this.goal = direction(spec.alpha, spec.beta);
    this.staging = [0, 1].map(() => device.createBuffer({ size: 16 + RING * 32, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST }));
    this.write();
  }

  static async create(device: GPUDevice, spec: TunnelSpec) {
    spec = { ...spec, wind: spec.wind?.filter((w) => w.kind === 'gust') };
    const bits = spec.bits ?? (device.features.has('shader-f16') ? 16 : 32), half = bits === 16;
    const most = Math.min(device.limits.maxStorageBufferBindingSize, device.limits.maxBufferSize, 0.95e9);
    const depth = spec.levels ?? 4, levels = plan(spec.parts, spec.reference.mac, spec.half, Math.min(spec.cells, most / (19 * bits / 8)), depth, spec.wake ?? 0.6, spec.slab);
    if (spec.slab) spec = { ...spec, reference: { ...spec.reference, area: spec.reference.mac * 2 * levels[0].spacing } };
    const fine = levels[depth - 1], { mac } = spec.reference, layer = wallsOf(spec) === 'model' ? (0.37 * mac * reynolds(spec) ** -0.2) / fine.spacing : 0;
    const c = await voxels({ parts: spec.parts, origin: fine.origin, spacing: fine.spacing, size: fine.size, half: spec.half, layer });
    const wind = direction(spec.alpha, spec.beta), grids: Lattice[] = [], nests: Nest[] = [];
    const tables = levels.slice(1).map((l, i) => maps(l.window!, levels[i].size, l.size));
    for (const [i, l] of levels.entries()) {
      const solid = i === depth - 1 ? c.solid : new Uint8Array(l.size[0] * l.size[1] * l.size[2]);
      if (i < depth - 1) for (const n of tables[i].covered) solid[n] = 1;
      near(solid, l, fine, c.watch);
      grids.push(await Lattice.create(device, { size: l.size, half, frame: true, solid, ...(i === depth - 1 ? { links: { cell: c.cell, what: c.what }, watch: c.watch, wall: c.wall } : {}) }, motionOf(spec, levels, i, stateAt(spec, wind, [0, 0, 0], 0))));
    }
    for (let i = 1; i < depth; i++) nests.push(await Nest.create(device, grids[i - 1], grids[i], tables[i - 1]));
    const { textures, pictures } = await gallery(device, spec, levels, grids);
    return new Tunnel(device, spec, levels, grids, nests, c, textures, pictures);
  }

  private get modelled() { return wallsOf(this.spec) === 'model'; }
  private get finest() { return this.grids[this.grids.length - 1]; }
  private get per() { return 2 ** (this.grids.length - 1); }
  private get dt() { const l = this.plan[this.plan.length - 1]; return (U * l.spacing) / this.spec.speed; }

  private get moving() { return this.left > 0 || !!this.spec.pitch || !!this.spec.wind?.length; }

  private write(count = 1) {
    const from = this.wind, turning = this.left > 0, moving = this.moving, T = this.dt * this.per;
    const step = turning ? this.goal.map((v, i) => (v - from[i]) / this.left) as Vec3 : [0, 0, 0] as Vec3;
    this.grids.forEach((g, i) => {
      g.accelerate = moving;
      const sub = 2 ** i, m: Motion[] = [];
      for (let k = 0; k < (moving ? count * sub : 1); k++) {
        const f = (k + 0.5) / sub, w = from.map((v, a) => v + step[a] * f) as Vec3;
        m.push(motionOf(this.spec, this.plan, i, stateAt(this.spec, w, step.map((v) => v / T) as Vec3, this.t + f * T)));
      }
      g.write(m);
    });
    if (turning) { this.wind = from.map((v, i) => v + step[i] * count) as Vec3; this.left -= count; if (this.left === 0) this.wind = this.goal; }
    return moving;
  }

  private step(p: GPUComputePassEncoder, i: number, k: number, moving: boolean) {
    const g = this.grids[i], nest = this.nests[i];
    if (nest) nest.gather(p, 0);
    g.encode(p, moving ? k : 0, i === this.grids.length - 1 && g.steps % 8 === 7);
    if (!nest) return;
    nest.gather(p, 1);
    for (const late of [false, true]) {
      const slot = moving ? 2 * k + (late ? 1 : 0) : 0;
      nest.ghosts(p, slot, late);
      this.step(p, i + 1, 2 * k + (late ? 1 : 0), moving);
    }
    nest.restrict(p, 0);
  }

  // one submission; resolves when the card is done with it
  async advance(budgetMs: number) {
    if (this.busy) throw new Error('advance() is still running');
    this.busy = true;
    try {
      const room = Math.min(budgetMs, 15), most = Math.floor(BATCH / this.per);
      let n = this.cost ? Math.floor(room / this.cost) : 1;
      n = Math.max(1, Math.min(n, most, 2 * this.last));
      if (this.left > 0) n = Math.min(n, this.left);
      const turned = this.left > 0, moving = this.write(n), e = this.device.createCommandEncoder(), p = e.beginComputePass();
      for (let k = 0; k < n; k++) this.step(p, 0, k, moving);
      p.end();
      const to = this.staging[this.turn++ % 2];
      this.finest.copyRing(e, to);
      const t0 = performance.now();
      this.device.queue.submit([e.finish()]);
      await to.mapAsync(GPUMapMode.READ);
      const ms = (performance.now() - t0) / n;
      this.cost = this.cost ? 0.8 * this.cost + 0.2 * ms : ms;
      this.last = n;
      this.record(this.finest.unroll(to.getMappedRange()));
      to.unmap();
      if (turned && this.left === 0) { this.write(); this.since = this.t; }
      return { steps: n * this.per, t: this.t };
    } finally { this.busy = false; }
  }

  private record(rows: number[][]) {
    const h = this.plan[this.plan.length - 1].spacing, dt = this.dt, F = (this.spec.density * h ** 4) / dt ** 2, per = this.per;
    for (let i = 0; i < rows.length; i += per) {
      const n = Math.min(per, rows.length - i), s = [0, 0, 0, 0, 0, 0];
      for (let j = 0; j < n; j++) rows[i + j].forEach((v, k) => { s[k] += (v / n) * F * (k > 2 ? h : 1); });
      if (this.spec.half) for (let k = 0; k < 6; k++) s[k] = k === 1 || k === 3 || k === 5 ? 0 : 2 * s[k];
      this.t += n * dt;
      this.rows.push([this.t, ...s]);
      this.log.push([this.t, ...this.coefficients(s, stateAt(this.spec, this.wind, [0, 0, 0], this.t).wind)]);
    }
  }

  private coefficients(s: number[], w: Vec3) {
    const { area, span, mac } = this.spec.reference, q = 0.5 * this.spec.density * this.spec.speed ** 2;
    const side = Math.hypot(w[0], w[2]), up = [-w[2] / side, 0, w[0] / side], drag = s[0] * w[0] + s[1] * w[1] + s[2] * w[2], lift = s[0] * up[0] + s[2] * up[2];
    const right = [w[1] * up[2] - w[2] * up[1], w[2] * up[0] - w[0] * up[2], w[0] * up[1] - w[1] * up[0]].map((v) => -v);
    const across = s[0] * right[0] + s[1] * right[1] + s[2] * right[2];
    return [lift / (q * area), drag / (q * area), across / (q * area), -s[3] / (q * area * span), s[4] / (q * area * mac), -s[5] / (q * area * span)];
  }

  private average(a: number, b: number) {
    const sum = [0, 0, 0, 0, 0, 0]; let n = 0;
    for (let i = this.log.length - 1; i >= 0 && this.log[i][0] > a; i--) if (this.log[i][0] <= b) { n++; for (let k = 0; k < 6; k++) sum[k] += this.log[i][k + 1]; }
    return sum.map((v) => (n ? v / n : 0));
  }

  forces(): Promise<Forces> {
    const rows = this.rows, n = rows.length;
    this.rows = [];
    const t = new Float64Array(n), force = new Float32Array(3 * n), moment = new Float32Array(3 * n), coefficients = new Float32Array(6 * n);
    rows.forEach((r, i) => { t[i] = r[0]; force.set(r.slice(1, 4), 3 * i); moment.set(r.slice(4, 7), 3 * i); coefficients.set(this.log[this.log.length - n + i].slice(1), 6 * i); });
    return Promise.resolve({ t, force, moment, coefficients, ...this.stats() });
  }

  private stats() {
    const T = this.t - this.since, f = this.spec.pitch?.frequency, w = f ? Math.max(1, Math.floor(0.25 * T * f)) / f : 0.25 * T;
    const late = this.average(this.t - w, this.t), before = this.average(this.t - 2 * w, this.t - w);
    return { mean: named(this.average(this.t - 2 * w, this.t)), drift: named(late.map((v, i) => v - before[i])) };
  }

  sample() {
    const e = this.device.createCommandEncoder(), p = e.beginComputePass();
    for (const draw of this.pictures) draw(p);
    for (const m of this.smokes) m.draw(p, this.t, this.spec.speed);
    p.end(); this.device.queue.submit([e.finish()]);
  }

  // smoke let out at the seeds, xyz each; `length` puffs per line, one more with every sample()
  async smoke(seeds: Float32Array, length = 256) {
    const m = await Smoke.create(this.device, this.levels, this.spec.half, seeds, length, this.t);
    this.smokes.push(m);
    return m;
  }

  clear(m: Smoke) { this.smokes = this.smokes.filter((o) => o !== m); m.dispose(); }

  // mean pressure coefficient at every vertex, part after part
  async surface() {
    const mean = await this.finest.watchedMean(), { index, weight } = this.cut.weights!, out = new Float32Array(index.length / NEAR);
    for (let v = 0; v < out.length; v++) for (let j = 0; j < NEAR; j++) {
      const k = index[v * NEAR + j];
      if (k >= 0) out[v] += (weight[v * NEAR + j] * mean[4 * k + 3]) / (1.5 * U * U);
    }
    return out;
  }

  // pressure and wall-function friction added up over the cells at the surface, coefficients along x and z
  async split() {
    const mean = await this.finest.watchedMean(), slip = await this.finest.slips(), { wall, watch, cell, what } = this.cut, h = this.plan.at(-1)!.spacing;
    const nu = (this.spec.viscosity * U) / (this.spec.speed * h), scale = (this.spec.half ? 2 : 1) / (0.5 * U * U * (this.spec.reference.area / h ** 2)), out = [0, 0, 0, 0, 0];
    for (let k = 0, i = 0; k < watch.length; k++) {
      let a = 0;
      for (; i < cell.length && cell[i] === watch[k]; i++) { const d = what[i] & 31; for (let j = 0; j < 3; j++) a -= 6 * W[d] * C[d][j] * wall[4 * k + j]; }
      const p = (mean[4 * k + 3] / 3) * a * scale, v = Math.hypot(slip[4 * k], slip[4 * k + 1], slip[4 * k + 2]) || 1, f = ((slip[4 * k + 3] * nu) ** 2 * a * scale) / v;
      out[0] -= p * wall[4 * k]; out[1] -= p * wall[4 * k + 2]; out[2] += f * slip[4 * k]; out[3] += f * slip[4 * k + 2]; out[4] += (a * scale * U * U) / 2;
    }
    return { pressure: [out[0], out[1]], friction: [out[2], out[3]], wetted: out[4] };
  }

  // each with its value, its limits and a state; the verdict is the worst of them
  async checks(): Promise<Check[]> {
    const { mac } = this.spec.reference, fine = this.plan.at(-1)!, re = reynolds(this.spec), cells = mac / fine.spacing, tau = motionOf(this.spec, this.plan, this.plan.length - 1, stateAt(this.spec, this.wind, [0, 0, 0], this.t)).tau;
    const [lo, hi] = bounds(this.spec.parts, this.spec.half), { origin, size } = this.box, { volume, front, wall, cell, what } = this.cut;
    let wet = 0;
    for (let i = 0, k = 0; i < cell.length; i++) { while (this.cut.watch[k] !== cell[i]) k++; const d = what[i] & 31; for (let j = 0; j < 3; j++) wet -= 6 * W[d] * C[d][j] * wall[4 * k + j]; }
    const path = ((this.t - this.since) * this.spec.speed) / mac, f = this.stats(), slips = this.modelled ? await this.finest.slips() : null;
    const plus: number[] = [];
    if (slips) for (let k = 3; k < slips.length; k += 4) if (slips[k] > 0) plus.push(slips[k]);
    plus.sort((a, b) => a - b);
    const drift = Math.max(Math.abs(f.drift.CL) / Math.max(Math.abs(f.mean.CL), 0.1), Math.abs(f.drift.CD) / Math.max(Math.abs(f.mean.CD), 0.02));
    return [
      // with the wall function the lift still moves by 10 % with the position in the grid at 94 cells
      check('chord', cells, this.modelled ? 200 : 20, this.modelled ? 60 : 12, true),
      check('thickness', (2 * volume) / wet, 8, 4, true),
      check('relaxation', tau - 0.5, 1e-3, 1e-5, true),
      check('mach', U * Math.sqrt(3), 0.15, 0.3, false),
      this.modelled ? check('wall', plus.length ? plus[Math.floor(0.9 * plus.length)] : null, 100, 300, false) : check('layer', (5 * cells) / Math.sqrt(re), 6, 3, true),
      check('blockage', (front * fine.spacing ** 2) / (size[1] * size[2]), 0.02, 0.05, false),
      check('ahead', (lo[0] - origin[0]) / mac, 4, 2.5, true),
      check('behind', (origin[0] + size[0] - hi[0]) / mac, 8, 5, true),
      check('time', path, 20, 10, true),
      check('drift', path > 1 ? drift : null, 0.02, 0.05, false),
    ];
  }

  set(change: { alpha?: number; beta?: number; speed?: number }) {
    const turn = change.alpha !== undefined || change.beta !== undefined;
    this.spec = { ...this.spec, ...change };
    if (turn) {
      const l = this.plan[0];
      this.goal = direction(this.spec.alpha, this.spec.beta);
      // the wind turns while it covers half a mean chord
      this.left = Math.max(1, Math.round((0.5 * this.spec.reference.mac) / (U * l.spacing)));
    }
    this.finest.forget();
    this.since = this.t;
    if (!turn) this.write();
  }

  dispose() {
    for (const o of [...this.grids, ...this.nests]) o.dispose();
    for (const l of this.levels) { l.velocity.destroy(); l.vortex.destroy(); }
    for (const m of this.smokes) m.dispose();
    for (const b of this.staging) b.destroy();
  }
}

function direction(alpha: number, beta: number): Vec3 {
  const a = (alpha * Math.PI) / 180, b = (beta * Math.PI) / 180;
  return [Math.cos(a) * Math.cos(b), -Math.sin(b), Math.sin(a) * Math.cos(b)];
}

const reynolds = (s: TunnelSpec) => (s.speed * s.reference.mac) / s.viscosity;
const wallsOf = (s: TunnelSpec) => s.walls ?? (reynolds(s) < 5000 ? 'resolved' : 'model');

interface State { wind: Vec3; acc: Vec3; rate: number; turn: number; t: number }

// the stream at time t in the frame of the aircraft, in units of the speed; acc and turn per second
function stateAt(spec: TunnelSpec, wind: Vec3, acc: Vec3, t: number): State {
  let rate = 0, turn = 0, w = wind, more = 1, grow = 0;
  for (const g of spec.wind ?? []) if (g.direction === 'head') {
    const x = (spec.speed * t - g.at) / g.length, k = (2 * Math.PI * spec.speed) / g.length;
    if (x > 0 && x < 1) { more += (0.5 * g.size * (1 - Math.cos(2 * Math.PI * x))) / spec.speed; grow += (0.5 * g.size * k * Math.sin(2 * Math.PI * x)) / spec.speed; }
  }
  if (spec.pitch) {
    const o = 2 * Math.PI * spec.pitch.frequency, A = (spec.pitch.amplitude * Math.PI) / 180, a = A * Math.sin(o * t);
    rate = A * o * Math.cos(o * t); turn = -A * o * o * Math.sin(o * t);
    w = [w[0] * Math.cos(a) - w[2] * Math.sin(a), w[1], w[2] * Math.cos(a) + w[0] * Math.sin(a)];
  }
  return { wind: w.map((v) => v * more) as Vec3, acc: acc.map((v, i) => v + grow * w[i]) as Vec3, rate, turn, t };
}

function motionOf(spec: TunnelSpec, levels: Level[], i: number, { wind, acc, rate, turn, t }: State): Motion {
  const l = levels[i], nu = (h: number) => (spec.viscosity * U) / (spec.speed * h), tau = 0.5 + 3 * nu(l.spacing), above = i ? 0.5 + 3 * nu(levels[i - 1].spacing) : 1;
  const cs = spec.smagorinsky ?? (reynolds(spec) < 1000 ? 0 : 0.1);
  const lo: Triple = [FAR, FAR, FAR], hi: Triple = [FAR, FAR, FAR];
  if (i) { lo.fill(NEST); hi.fill(NEST); }
  // a face lets the stream out when it leaves at more than 17 degrees
  else wind.forEach((w, k) => { if (w < -0.3) lo[k] = OUT; if (w > 0.3) hi[k] = OUT; });
  if (spec.half) lo[1] = MIRROR;
  if (spec.slab) lo[1] = hi[1] = WRAP;
  const dt = (U * l.spacing) / spec.speed, at = spec.reference.at.map((v, k) => (v - l.origin[k]) / l.spacing) as Triple;
  const g = spec.wind?.find((w) => w.direction !== 'head'), size = Math.hypot(...wind), side = Math.hypot(wind[0], wind[2]);
  const gust: Partial<Motion> = g ? { gust: (g.size * U) / spec.speed, gustLength: g.length / l.spacing, gustDir: g.direction === 'side' ? [0, 1, 0] : [-wind[2] / side, 0, wind[0] / side],
    phase: (at[0] * wind[0] + at[1] * wind[1] + at[2] * wind[2]) / size + (spec.speed * t - g.at) / l.spacing } : {};
  return { ...still(), u: wind.map((v) => v * U) as Triple, acc: acc.map((v) => v * U * dt) as Triple, spin: [0, rate * dt, 0], dspin: [0, turn * dt * dt, 0], pivot: at, ...gust, tau, les: 18 * Math.SQRT2 * cs * cs, bulk: spec.bulk ?? 1, slip: { model: 1, resolved: 0, free: 2 }[wallsOf(spec)], lo, hi,
    ref: at, nest: i ? (tau - 1) / (2 * (above - 1)) : 1 };
}

// marks what lies within two cells of the surface, where shear would pass for a vortex
function near(flags: Uint8Array, level: Level, fine: Level, watch: Uint32Array) {
  const [nx, ny, nz] = level.size, [fx, fy] = fine.size, done = new Set<number>(), k = fine.spacing / level.spacing;
  const at = (i: number, a: number) => Math.round((fine.origin[a] - level.origin[a]) / level.spacing + i * k);
  for (const w of watch) {
    const x = at(w % fx, 0), y = at(Math.floor(w / fx) % fy, 1), z = at(Math.floor(w / (fx * fy)), 2), n = x + (y + z * ny) * nx;
    if (k < 1) { if (done.has(n)) continue; done.add(n); }
    for (let c = -2; c <= 2; c++) for (let b = -2; b <= 2; b++) for (let a = -2; a <= 2; a++) {
      if (a * a + b * b + c * c > 6 || x + a < 0 || x + a >= nx || y + b < 0 || y + b >= ny || z + c < 0 || z + c >= nz) continue;
      flags[n + a + (b + c * ny) * nx] |= 2;
    }
  }
}

async function gallery(device: GPUDevice, spec: TunnelSpec, levels: Level[], grids: Lattice[]) {
  const usage = GPUTextureUsage.STORAGE_BINDING | GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_SRC;
  const format: GPUTextureFormat = device.features.has('texture-formats-tier1') ? 'r16float' : 'rgba16float';
  const textures = levels.map((l) => {
    const size = l.size.map((v) => v - 2);
    return { velocity: device.createTexture({ size, dimension: '3d', format: 'rgba16float', usage }), vortex: device.createTexture({ size, dimension: '3d', format, usage }) };
  });
  const C = GPUShaderStage.COMPUTE, params = device.createBindGroupLayout({ entries: [{ binding: 0, visibility: C, buffer: { type: 'uniform', hasDynamicOffset: true, minBindingSize: 144 } }] });
  const write = (f: GPUTextureFormat): GPUBindGroupLayoutEntry => ({ binding: 0, visibility: C, storageTexture: { format: f, viewDimension: '3d' } });
  const paintL = device.createBindGroupLayout({ entries: [0, 1].map((binding): GPUBindGroupLayoutEntry => ({ binding, visibility: C, buffer: { type: 'read-only-storage' } })).concat({ ...write('rgba16float'), binding: 2 }) });
  const texL = (f: GPUTextureFormat) => device.createBindGroupLayout({ entries: [{ binding: 0, visibility: C, texture: { sampleType: 'unfilterable-float', viewDimension: '3d' } }, { ...write(f), binding: 1 }] });
  const shrinkL = texL('rgba16float');
  const swirlL = device.createBindGroupLayout({ entries: [{ binding: 0, visibility: C, texture: { sampleType: 'unfilterable-float', viewDimension: '3d' } }, { ...write(format), binding: 1 }, { binding: 2, visibility: C, buffer: { type: 'read-only-storage' } }] });
  const pipe = (code: string, bindGroupLayouts: GPUBindGroupLayout[], constants?: Record<string, number>) => device.createComputePipelineAsync({
    layout: device.createPipelineLayout({ bindGroupLayouts }), compute: { module: device.createShaderModule({ code }), entryPoint: 'main', constants } });
  const pair = (layout: GPUBindGroupLayout, a: GPUTexture, b: GPUTexture) => device.createBindGroup({ layout, entries: [{ binding: 0, resource: a.createView() }, { binding: 1, resource: b.createView() }] });
  const groups = (t: GPUTexture) => [t.width, t.height, t.depthOrArrayLayers].map((v) => Math.ceil(v / 4)) as Triple;
  const pictures: Tunnel['pictures'] = [];
  for (const [i, g] of grids.entries()) {
    const p1 = await pipe(paint(g.kind), [params, paintL]), out = textures[i].velocity;
    const b = g.f.map((f) => device.createBindGroup({ layout: paintL, entries: [{ binding: 0, resource: { buffer: f } }, { binding: 1, resource: { buffer: g.flag } }, { binding: 2, resource: out.createView() }] }));
    pictures.push((p) => { p.setPipeline(p1); p.setBindGroup(0, g.params, [0 * STRIDE]); p.setBindGroup(1, b[g.steps & 1]); p.dispatchWorkgroups(...groups(out)); });
  }
  for (let i = levels.length - 1; i > 0; i--) {
    const { from } = levels[i].window!, p2 = await pipe(shrink, [shrinkL], { x: from[0] - 1, y: from[1] - 1, z: from[2] - 1 }), b = pair(shrinkL, textures[i].velocity, textures[i - 1].velocity), t = textures[i].velocity;
    pictures.push((p) => { p.setPipeline(p2); p.setBindGroup(0, b); p.dispatchWorkgroups(...groups(t).map((v) => Math.ceil(v / 2)) as Triple); });
  }
  for (const [i, t] of textures.entries()) {
    const p3 = await pipe(swirl(format, levels[i].size), [swirlL], { cells: spec.reference.mac / levels[i].spacing });
    const b = device.createBindGroup({ layout: swirlL, entries: [{ binding: 0, resource: t.velocity.createView() }, { binding: 1, resource: t.vortex.createView() }, { binding: 2, resource: { buffer: grids[i].flag } }] });
    pictures.push((p) => { p.setPipeline(p3); p.setBindGroup(0, b); p.dispatchWorkgroups(...groups(t.vortex)); });
  }
  return { textures, pictures };
}

export const createTunnel = (device: GPUDevice, spec: TunnelSpec) => Tunnel.create(device, spec);
