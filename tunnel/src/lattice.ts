import { C, W } from './d3q19.ts';
import { fill, hold, macros, pressure, RING, scatter, shell, slide, step, total, walls } from './shaders.ts';
import type { Kind } from './shaders.ts';

export type Triple = [number, number, number];

// everything in cells and steps
export interface Motion {
  u: Triple; tau: number; les: number; bulk: number;
  acc: Triple; spin: Triple; dspin: Triple; pivot: Triple;
  gust: number; gustDir: Triple; gustLength: number; phase: number;
  ref: Triple; lo: Triple; hi: Triple;
  slip: number;               // 1: wall function, 2: no friction
  nest: number;               // stress here over stress in the coarser grid
}

export interface Links { cell: Uint32Array; what: Uint32Array }

export interface LatticeSpec {
  size: Triple; half: boolean;
  frame: boolean;             // steps with `accelerate` set feel acc and spin
  solid?: Uint8Array;         // bit 1: left out, bit 2: next to the body, 3 to 8: mixing length in 63rds of a cell
  links?: Links;
  watch?: Uint32Array;        // needed with links, in the same order
  wall?: Float32Array;        // normal and distance for each of them, for the wall function
  start?: Float32Array;
}

export const still = (): Motion => ({
  u: [0, 0, 0], tau: 0.8, les: 0, bulk: 1, acc: [0, 0, 0], spin: [0, 0, 0], dspin: [0, 0, 0], pivot: [0, 0, 0],
  gust: 0, gustDir: [0, 0, 1], gustLength: 1, phase: 0, ref: [0, 0, 0], lo: [0, 0, 0], hi: [0, 0, 0], nest: 1, slip: 0,
});

export const STRIDE = 256, BATCH = 512;
export const spread = (groups: number): [number, number] => [Math.min(groups, 32768), Math.ceil(groups / 32768)];

export class Lattice {
  readonly size: Triple;
  readonly cells: number;
  readonly half: boolean;
  steps = 0;
  watched = 0;
  readonly watchCount: number;
  readonly f: [GPUBuffer, GPUBuffer];
  readonly flag: GPUBuffer;
  readonly kind: Kind;
  accelerate: boolean;
  slides = false;
  readonly params: GPUBindGroup;
  private device: GPUDevice;
  private uniform: GPUBuffer;
  private groups: { step: GPUBindGroup[]; write: GPUBindGroup[]; read: GPUBindGroup[]; links?: GPUBindGroup; slide?: GPUBindGroup; hold?: GPUBindGroup; scatter?: GPUBindGroup; total?: GPUBindGroup; watch?: GPUBindGroup };
  private pipes: { step: GPUComputePipeline; frame?: GPUComputePipeline; shell: GPUComputePipeline; walls?: GPUComputePipeline; slide?: GPUComputePipeline; hold?: GPUComputePipeline; scatter?: GPUComputePipeline; total?: GPUComputePipeline; watch?: GPUComputePipeline };
  private linkGroups = 0;
  private ring?: GPUBuffer;
  private sums?: GPUBuffer;
  private slip?: GPUBuffer;
  private owned: GPUBuffer[] = [];
  private seen = 0;

  private constructor(device: GPUDevice, spec: LatticeSpec, f: [GPUBuffer, GPUBuffer], flag: GPUBuffer, uniform: GPUBuffer, params: GPUBindGroup,
    pipes: Lattice['pipes'], groups: Lattice['groups'], extra: { linkGroups: number; ring?: GPUBuffer; sums?: GPUBuffer; slip?: GPUBuffer; owned: GPUBuffer[] }) {
    this.device = device; this.size = spec.size; this.cells = spec.size[0] * spec.size[1] * spec.size[2];
    this.half = spec.half; this.kind = spec; this.f = f; this.flag = flag; this.uniform = uniform; this.params = params; this.accelerate = spec.frame; this.pipes = pipes; this.groups = groups;
    this.watchCount = spec.watch?.length ?? 0;
    Object.assign(this, extra);
  }

  static async create(device: GPUDevice, spec: LatticeSpec, motion: Motion) {
    const [nx, ny, nz] = spec.size, cells = nx * ny * nz;
    const S = GPUBufferUsage.STORAGE, D = GPUBufferUsage.COPY_DST, R = GPUBufferUsage.COPY_SRC;
    const owned: GPUBuffer[] = [];
    const buffer = (size: number, usage: number) => { const b = device.createBuffer({ size, usage }); owned.push(b); return b; };
    const load = (data: ArrayBufferView<ArrayBuffer>, usage = 0) => {
      const b = buffer(Math.max(16, Math.ceil(data.byteLength / 4) * 4), S | D | usage);
      device.queue.writeBuffer(b, 0, data);
      return b;
    };
    const bytes = cells * 19 * (spec.half ? 2 : 4);
    const f: [GPUBuffer, GPUBuffer] = [buffer(bytes, S | R), buffer(bytes, S | R)];
    const flags = new Uint8Array(Math.ceil(cells / 4) * 4);
    if (spec.solid) flags.set(spec.solid);
    for (let z = 0; z < nz; z++) for (let y = 0; y < ny; y++) {
      const row = (y + z * ny) * nx;
      if (z === 0 || y === 0 || z === nz - 1 || y === ny - 1) for (let x = 0; x < nx; x++) flags[row + x] |= 1;
      else { flags[row] |= 1; flags[row + nx - 1] |= 1; }
    }
    const flag = load(flags);
    const uniform = buffer(STRIDE * BATCH, GPUBufferUsage.UNIFORM | D);

    type Type = GPUBufferBindingType;
    const layout = (...types: Type[]) => device.createBindGroupLayout({
      entries: types.map((type, binding) => ({ binding, visibility: GPUShaderStage.COMPUTE, buffer: { type } })) });
    const ro: Type = 'read-only-storage', rw: Type = 'storage';
    const L = {
      params: device.createBindGroupLayout({ entries: [{ binding: 0, visibility: GPUShaderStage.COMPUTE, buffer: { type: 'uniform', hasDynamicOffset: true, minBindingSize: 144 } }] }),
      step: layout(ro, rw, ro), write: layout(rw), read: layout(ro), links: layout(ro, rw, rw, ro), slide: layout(ro, rw, ro), hold: layout(ro, ro, rw), scatter: layout(ro, rw), total: layout(ro, rw), watch: layout(ro, rw), start: layout(rw, ro),
    };
    const pipe = (code: string, layouts: GPUBindGroupLayout[], constants?: Record<string, number>) => device.createComputePipelineAsync({
      layout: device.createPipelineLayout({ bindGroupLayouts: layouts }), compute: { module: device.createShaderModule({ code }), entryPoint: 'main', constants } });
    const group = (l: GPUBindGroupLayout, ...bs: GPUBuffer[]) => device.createBindGroup({ layout: l, entries: bs.map((b, binding) => ({ binding, resource: { buffer: b } })) });
    const has = (spec.links?.cell.length ?? 0) > 0, watch = (spec.watch?.length ?? 0) > 0;
    const linkGroups = Math.ceil((spec.links?.cell.length ?? 0) / 64), wallGroups = spec.wall ? Math.ceil((spec.watch?.length ?? 0) / 64) : 0;
    const [pStep, pFrame, pShell, pFill, pSlide, pHold, pWalls, pScatter, pTotal, pWatch] = await Promise.all([
      pipe(step({ ...spec, frame: false }), [L.params, L.step]), spec.frame ? pipe(step(spec), [L.params, L.step]) : undefined, pipe(shell(spec), [L.params, L.write]),
      pipe(fill(spec), [L.params, L.start], { custom: spec.start ? 1 : 0 }),
      has && spec.wall ? pipe(slide(spec), [L.params, L.read, L.slide]) : undefined, has && spec.wall ? pipe(hold(spec), [L.params, L.write, L.hold], { base: linkGroups }) : undefined,
      has ? pipe(walls(spec), [L.params, L.read, L.links]) : undefined, has ? pipe(scatter(spec), [L.params, L.write, L.scatter]) : undefined,
      has ? pipe(total, [L.total]) : undefined, watch ? pipe(pressure(spec), [L.params, L.read, L.watch]) : undefined,
    ]);
    const params = device.createBindGroup({ layout: L.params, entries: [{ binding: 0, resource: { buffer: uniform, size: 144 } }] });
    const groups: Lattice['groups'] = {
      step: [group(L.step, f[0], f[1], flag), group(L.step, f[1], f[0], flag)],
      write: f.map((b) => group(L.write, b)), read: f.map((b) => group(L.read, b)),
    };
    const extra: { linkGroups: number; ring?: GPUBuffer; sums?: GPUBuffer; slip?: GPUBuffer; owned: GPUBuffer[] } = { linkGroups: 0, owned };
    if (spec.links && spec.watch && has) {
      const count = spec.links.cell.length, rows = new Uint32Array(3 * count), n = spec.watch.length, walls = new ArrayBuffer(32 * n), wf = new Float32Array(walls), wu = new Uint32Array(walls);
      for (let i = 0, k = 0; k < n; k++) {
        const first = i; let area = 0;
        for (; i < count && spec.links.cell[i] === spec.watch[k]; i++) {
          rows.set([spec.links.cell[i], spec.links.what[i], k], 3 * i);
          const d = spec.links.what[i] & 31;
          if (spec.wall) for (let a = 0; a < 3; a++) area -= 6 * W[d] * C[d][a] * spec.wall[4 * k + a];
        }
        if (spec.wall) wf.set(spec.wall.subarray(4 * k, 4 * k + 4), 8 * k);
        wu.set([spec.watch[k], first, i - first], 8 * k + 4); wf[8 * k + 7] = Math.max(area, 0);
      }
      const list = load(rows), back = buffer(count * 4, S), slip = buffer(n * 16, S | R);
      groups.scatter = group(L.scatter, list, back); extra.slip = slip;
      extra.linkGroups = linkGroups;
      const part = buffer((linkGroups + wallGroups) * 32, S);
      if (spec.wall) {
        const table = load(new Uint8Array(walls));
        groups.slide = group(L.slide, table, slip, flag); groups.hold = group(L.hold, table, slip, part);
      }
      extra.ring = buffer(16 + RING * 32, S | R | D);
      groups.links = group(L.links, list, back, part, slip);
      groups.total = group(L.total, part, extra.ring);
    }
    if (spec.watch && watch) {
      extra.sums = buffer(spec.watch.length * 16, S | R | D);
      groups.watch = group(L.watch, load(spec.watch as Uint32Array<ArrayBuffer>), extra.sums);
    }
    const lattice = new Lattice(device, spec, f, flag, uniform, params, { step: pStep, frame: pFrame, shell: pShell, walls: pWalls, slide: pSlide, hold: pHold, scatter: pScatter, total: pTotal, watch: pWatch }, groups, extra);
    lattice.write([motion]);
    const start = device.createBuffer({ size: spec.start ? spec.start.byteLength : 16, usage: S | D });
    if (spec.start) device.queue.writeBuffer(start, 0, spec.start as Float32Array<ArrayBuffer>);
    const e = device.createCommandEncoder(), p = e.beginComputePass();
    p.setPipeline(pFill); p.setBindGroup(0, params, [0]);
    for (const b of f) { p.setBindGroup(1, group(L.start, b, start)); p.dispatchWorkgroups(Math.ceil(nx / 64), ny, nz); }
    p.end(); device.queue.submit([e.finish()]);
    await device.queue.onSubmittedWorkDone();
    start.destroy();
    return lattice;
  }

  get now() { return this.f[this.steps & 1]; }

  write(motions: Motion[]) {
    this.slides = motions[0].slip > 0;
    const data = new ArrayBuffer(STRIDE * motions.length);
    motions.forEach((m, i) => {
      const f = new Float32Array(data, i * STRIDE, 36), u = new Uint32Array(data, i * STRIDE, 36);
      f.set([...m.u, m.tau, ...m.acc, m.les, ...m.spin, m.slip, ...m.dspin, 0, ...m.pivot, m.gust, ...m.ref, m.phase]);
      u.set([...m.lo, 0, ...m.hi, 0], 24);
      f[27] = m.nest; f[31] = m.bulk;
      f.set([...m.gustDir, m.gustLength], 32);
    });
    this.device.queue.writeBuffer(this.uniform, 0, data);
  }

  encode(p: GPUComputePassEncoder, slot: number, watch = false) {
    const { groups: G, pipes: P } = this, k = this.steps & 1, [nx, ny, nz] = this.size, wide = Math.max(nx, ny, nz);
    p.setBindGroup(0, this.params, [slot * STRIDE]);
    p.setPipeline(P.shell); p.setBindGroup(1, G.write[k]);
    p.dispatchWorkgroups(Math.ceil(wide / 16), Math.ceil(wide / 16), 6);
    if (P.walls && P.scatter && P.total && G.links && G.scatter && G.total) {
      if (this.slides && P.slide && G.slide) { p.setPipeline(P.slide); p.setBindGroup(1, G.read[k]); p.setBindGroup(2, G.slide); p.dispatchWorkgroups(...spread(Math.ceil(this.watchCount / 64))); }
      p.setPipeline(P.walls); p.setBindGroup(1, G.read[k]); p.setBindGroup(2, G.links); p.dispatchWorkgroups(...spread(this.linkGroups));
      p.setPipeline(P.scatter); p.setBindGroup(1, G.write[k]); p.setBindGroup(2, G.scatter); p.dispatchWorkgroups(...spread(this.linkGroups));
    }
    p.setPipeline(this.accelerate && P.frame ? P.frame : P.step); p.setBindGroup(1, G.step[k]);
    p.dispatchWorkgroups(Math.ceil(nx / 256), ny, nz);
    this.steps++;
    if (P.total && G.total) {
      if (this.slides && P.hold && G.hold) { p.setPipeline(P.hold); p.setBindGroup(1, G.write[this.steps & 1]); p.setBindGroup(2, G.hold); p.dispatchWorkgroups(...spread(Math.ceil(this.watchCount / 64))); }
      p.setPipeline(P.total); p.setBindGroup(0, G.total); p.dispatchWorkgroups(1);
      p.setBindGroup(0, this.params, [slot * STRIDE]);
    }
    if (watch && P.watch && G.watch) {
      p.setPipeline(P.watch); p.setBindGroup(1, G.read[this.steps & 1]); p.setBindGroup(2, G.watch);
      p.dispatchWorkgroups(...spread(Math.ceil(this.watchCount / 64)));
      this.watched++;
    }
  }

  async run(motions: Motion[], watchEvery = 0) {
    for (let from = 0; from < motions.length; from += BATCH) {
      const part = motions.slice(from, from + BATCH);
      this.write(part);
      const e = this.device.createCommandEncoder(), p = e.beginComputePass();
      part.forEach((_, i) => this.encode(p, i, watchEvery > 0 && (this.steps + 1) % watchEvery === 0));
      p.end(); this.device.queue.submit([e.finish()]);
      await this.device.queue.onSubmittedWorkDone();
    }
  }

  copyRing(e: GPUCommandEncoder, to: GPUBuffer) { if (this.ring) e.copyBufferToBuffer(this.ring, 0, to, 0, this.ring.size); }

  private async fetch(source: GPUBuffer, size: number) {
    const to = this.device.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
    const e = this.device.createCommandEncoder();
    e.copyBufferToBuffer(source, 0, to, 0, size);
    this.device.queue.submit([e.finish()]);
    await to.mapAsync(GPUMapMode.READ);
    const data = to.getMappedRange().slice(0);
    to.destroy();
    return data;
  }

  // rows of force xyz and moment xyz, one per step since the last call; never more than RING steps apart
  async loads() {
    if (!this.ring) return [];
    return this.unroll(await this.fetch(this.ring, this.ring.size));
  }

  unroll(data: ArrayBuffer) {
    const count = new Uint32Array(data, 0, 1)[0], f = new Float32Array(data, 16);
    const rows: number[][] = [];
    for (let i = Math.max(this.seen, count - RING); i < count; i++) {
      const k = 8 * (i % RING);
      rows.push([f[k], f[k + 1], f[k + 2], f[k + 4], f[k + 5], f[k + 6]]);
    }
    this.seen = count;
    return rows;
  }

  async watchedMean() {
    if (!this.sums || !this.watched) return new Float32Array(4 * this.watchCount);
    const n = this.watched;
    return new Float32Array(await this.fetch(this.sums, this.sums.size)).map((v) => v / n);
  }

  // slip velocity xyz and one cell in wall units, per watched cell
  async slips() { return this.slip ? new Float32Array(await this.fetch(this.slip, this.slip.size)) : new Float32Array(0); }

  forget() {
    if (!this.sums) return;
    const e = this.device.createCommandEncoder();
    e.clearBuffer(this.sums);
    this.device.queue.submit([e.finish()]);
    this.watched = 0;
  }

  // velocity and density deviation of every cell, for checks
  async macros() {
    const S = GPUBufferUsage.STORAGE, out = this.device.createBuffer({ size: this.cells * 16, usage: S | GPUBufferUsage.COPY_SRC });
    const pipe = await this.device.createComputePipelineAsync({ layout: 'auto', compute: { module: this.device.createShaderModule({ code: macros(this.kind) }), entryPoint: 'main' } });
    const e = this.device.createCommandEncoder(), p = e.beginComputePass();
    p.setPipeline(pipe);
    p.setBindGroup(1, this.device.createBindGroup({ layout: pipe.getBindGroupLayout(1), entries: [{ binding: 0, resource: { buffer: this.now } }, { binding: 1, resource: { buffer: out } }] }));
    p.dispatchWorkgroups(Math.ceil(this.size[0] / 64), this.size[1], this.size[2]);
    p.end(); this.device.queue.submit([e.finish()]);
    const data = new Float32Array(await this.fetch(out, out.size));
    out.destroy();
    return data;
  }

  dispose() { for (const b of this.owned) b.destroy(); }
}
