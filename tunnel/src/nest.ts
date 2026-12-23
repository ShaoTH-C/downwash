import { STRIDE, spread } from './lattice.ts';
import type { Lattice, Triple } from './lattice.ts';
import { blend, gather, restrict } from './shaders.ts';

// `wrap`: both grids go around in y. The finer grid covers the cells from..to (exclusive) of the coarser one; a side with `open` false lies on a wall or a mirror
export interface Window { from: Triple; to: Triple; open: [Triple, Triple]; wrap?: boolean }

export function maps(win: Window, coarse: Triple, fine: Triple) {
  const { from, to, open } = win, [lo, hi] = open;
  const cellC = (x: number, y: number, z: number) => x + (y + z * coarse[1]) * coarse[0];
  const cellF = (x: number, y: number, z: number) => x + (y + z * fine[1]) * fine[0];
  const index = new Map<number, number>(), list: number[] = [], ghosts: number[] = [], down: number[] = [];
  const ref = (c: number) => { let i = index.get(c); if (i === undefined) { i = list.length; index.set(c, i); list.push(c); } return i; };
  const pick = (i: number, k: number): [number, number] => { const p = from[k] + (i - 1.5) / 2, near = Math.round(p); return [near, near + Math.sign(p - near)]; };
  const ghost = (x: number, y: number, z: number) => {
    const [a, b, c] = [pick(x, 0), pick(y, 1), pick(z, 2)];
    ghosts.push(cellF(x, y, z));
    for (let j = 0; j < 8; j++) {
      let v = b[(j >> 1) & 1];
      if (win.wrap) v = v === 0 ? coarse[1] - 2 : v === coarse[1] - 1 ? 1 : v;
      const mirror = v === 0;
      ghosts.push((ref(cellC(a[j & 1], mirror ? 1 : v, c[j >> 2])) | (mirror ? 0x80000000 : 0)) >>> 0);
    }
  };
  const start = [0, 1, 2].map((k) => (lo[k] ? 0 : 1)), end = [0, 1, 2].map((k) => (hi[k] ? fine[k] : fine[k] - 1));
  for (let z = start[2]; z < end[2]; z++) for (let y = start[1]; y < end[1]; y++) {
    const edge = z === 0 || y === 0 || z === fine[2] - 1 || y === fine[1] - 1;
    if (edge) for (let x = start[0]; x < end[0]; x++) ghost(x, y, z);
    else { if (lo[0]) ghost(0, y, z); if (hi[0]) ghost(fine[0] - 1, y, z); }
  }
  const covered: number[] = [];
  for (let z = from[2]; z < to[2]; z++) for (let y = from[1]; y < to[1]; y++) for (let x = from[0]; x < to[0]; x++) {
    let depth = 99;
    [x, y, z].forEach((v, k) => { if (lo[k]) depth = Math.min(depth, v - from[k]); if (hi[k]) depth = Math.min(depth, to[k] - 1 - v); });
    if (depth > 0) covered.push(cellC(x, y, z));
    if (depth < 2) down.push(cellC(x, y, z), cellF(2 * (x - from[0]) + 1, 2 * (y - from[1]) + 1, 2 * (z - from[2]) + 1));
  }
  return { list: new Uint32Array(list), ghosts: new Uint32Array(ghosts), down: new Uint32Array(down), covered: new Uint32Array(covered) };
}

export class Nest {
  private groups: { gather: GPUBindGroup[]; blend: GPUBindGroup; down: GPUBindGroup[]; coarse: GPUBindGroup[]; fineRead: GPUBindGroup[]; fineWrite: GPUBindGroup[] };
  private pipes: GPUComputePipeline[];
  private count: { list: number; ghosts: number; down: number };
  private owned: GPUBuffer[];
  readonly coarse: Lattice;
  readonly fine: Lattice;

  private constructor(coarse: Lattice, fine: Lattice, pipes: GPUComputePipeline[], groups: Nest['groups'], count: Nest['count'], owned: GPUBuffer[]) {
    this.coarse = coarse; this.fine = fine; this.pipes = pipes; this.groups = groups; this.count = count; this.owned = owned;
  }

  static async create(device: GPUDevice, coarse: Lattice, fine: Lattice, map: ReturnType<typeof maps>) {
    const owned: GPUBuffer[] = [], S = GPUBufferUsage.STORAGE;
    const buffer = (size: number) => { const b = device.createBuffer({ size, usage: S | GPUBufferUsage.COPY_DST }); owned.push(b); return b; };
    const load = (d: Uint32Array<ArrayBuffer>) => { const b = buffer(d.byteLength); device.queue.writeBuffer(b, 0, d); return b; };
    const layout = (...types: GPUBufferBindingType[]) => device.createBindGroupLayout({
      entries: types.map((type, binding) => ({ binding, visibility: GPUShaderStage.COMPUTE, buffer: { type } })) });
    const ro = 'read-only-storage', rw = 'storage';
    const params = device.createBindGroupLayout({ entries: [{ binding: 0, visibility: GPUShaderStage.COMPUTE, buffer: { type: 'uniform', hasDynamicOffset: true, minBindingSize: 144 } }] });
    const L = { read: layout(ro), write: layout(rw), two: layout(ro, rw), blend: layout(ro, ro, ro) };
    const pipe = (code: string, last: GPUBindGroupLayout, first: GPUBindGroupLayout, constants?: Record<string, number>) => device.createComputePipelineAsync({
      layout: device.createPipelineLayout({ bindGroupLayouts: [params, first, last] }), compute: { module: device.createShaderModule({ code }), entryPoint: 'main', constants } });
    const group = (l: GPUBindGroupLayout, ...bs: GPUBuffer[]) => device.createBindGroup({ layout: l, entries: bs.map((b, binding) => ({ binding, resource: { buffer: b } })) });
    const pipes = await Promise.all([
      pipe(gather(coarse.kind), L.two, L.read), pipe(blend(fine.kind), L.blend, L.write, { late: 0 }), pipe(blend(fine.kind), L.blend, L.write, { late: 1 }),
      pipe(restrict(fine.kind, coarse.kind), L.two, L.read)]);
    const list = load(map.list), ghosts = load(map.ghosts), down = load(map.down), m = [0, 1].map(() => buffer(map.list.length * 48));
    return new Nest(coarse, fine, pipes, {
      gather: m.map((b) => group(L.two, list, b)), blend: group(L.blend, ghosts, m[0], m[1]), down: coarse.f.map((b) => group(L.two, down, b)),
      coarse: coarse.f.map((b) => group(L.read, b)), fineRead: fine.f.map((b) => group(L.read, b)), fineWrite: fine.f.map((b) => group(L.write, b)),
    }, { list: map.list.length, ghosts: map.ghosts.length / 9, down: map.down.length / 2 }, owned);
  }

  // moments of the coarser grid, 0 at the start of its step and 1 at the end
  gather(p: GPUComputePassEncoder, when: 0 | 1) {
    p.setPipeline(this.pipes[0]); p.setBindGroup(0, this.coarse.params, [0]); p.setBindGroup(1, this.groups.coarse[this.coarse.steps & 1]); p.setBindGroup(2, this.groups.gather[when]);
    p.dispatchWorkgroups(...spread(Math.ceil(this.count.list / 64)));
  }

  ghosts(p: GPUComputePassEncoder, slot: number, late: boolean) {
    p.setPipeline(this.pipes[late ? 2 : 1]); p.setBindGroup(0, this.fine.params, [slot * STRIDE]);
    p.setBindGroup(1, this.groups.fineWrite[this.fine.steps & 1]); p.setBindGroup(2, this.groups.blend);
    p.dispatchWorkgroups(...spread(Math.ceil(this.count.ghosts / 64)));
  }

  restrict(p: GPUComputePassEncoder, slot: number) {
    p.setPipeline(this.pipes[3]); p.setBindGroup(0, this.fine.params, [slot * STRIDE]);
    p.setBindGroup(1, this.groups.fineRead[this.fine.steps & 1]); p.setBindGroup(2, this.groups.down[this.coarse.steps & 1]);
    p.dispatchWorkgroups(...spread(Math.ceil(this.count.down / 64)));
  }

  dispose() { for (const b of this.owned) b.destroy(); }
}
