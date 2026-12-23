import { FAR, MIRROR, OUT, WRAP } from '../src/shaders.ts';
import { Lattice, still } from '../src/lattice.ts';
import type { LatticeSpec, Motion, Triple } from '../src/lattice.ts';
import { cut } from '../src/voxel.ts';
import type { Mesh } from '../src/voxel.ts';
import { createTunnel, verdict } from '../src/index.ts';
import type { TunnelSpec } from '../src/index.ts';
import { box, prism, sphere, wing } from './shapes.ts';

export interface Row { name: string; value: string; limit?: string; ok?: boolean }

const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
if (!adapter) throw new Error('no adapter');
const wanted: GPUFeatureName[] = ['shader-f16', 'texture-formats-tier1', 'float32-filterable'];
export const device = await adapter.requestDevice({
  requiredFeatures: wanted.filter((f) => adapter.features.has(f)),
  requiredLimits: { maxBufferSize: adapter.limits.maxBufferSize, maxStorageBufferBindingSize: adapter.limits.maxStorageBufferBindingSize },
});
const errors: string[] = [];
device.addEventListener('uncapturederror', (e) => { if (errors.length < 3) errors.push(e.error.message.slice(0, 1500)); });

const inside = (l: { origin: number[]; spacing: number; size: number[] }, x: number, z: number) => x > l.origin[0] && z > l.origin[2] && x < l.origin[0] + l.size[0] * l.spacing && z < l.origin[2] + l.size[2] * l.spacing;
const near = (name: string, value: number, want: number, share: number, digits = 4): Row =>
  ({ name, value: value.toFixed(digits), limit: `${want} within ${100 * share} %`, ok: Math.abs(value / want - 1) <= share });
const below = (name: string, value: number, limit: number): Row => ({ name, value: value.toExponential(2), limit: `below ${limit}`, ok: value < limit });
const same = <T,>(n: number, v: T) => Array<T>(n).fill(v);

const body = (parts: Mesh[], size: Triple): Partial<LatticeSpec> & { volume: number } => {
  const c = cut(parts, [0, 0, 0], 1, size);
  return { solid: c.solid, links: { cell: c.cell, what: c.what }, watch: c.watch, wall: c.wall, volume: c.volume };
};
const around: Triple = [WRAP, WRAP, WRAP];

// velocity over the section y = 0 of a grid, one row of pixels per cell, all grids below each other
async function picture(grids: { velocity: GPUTexture; vortex: GPUTexture; size: number[] }[], zoom: number, q = false) {
  const canvas = document.querySelector('canvas')!, g = canvas.getContext('2d')!;
  canvas.width = 1530; canvas.height = 943;
  let top = 0;
  for (const { velocity, vortex, size: [nx, , nz] } of grids.toReversed()) {
    const thin = q && vortex.format === 'r16float', row = Math.ceil((nx * (thin ? 2 : 8)) / 256) * 256, b = device.createBuffer({ size: row * nz, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ }), e = device.createCommandEncoder();
    e.copyTextureToBuffer({ texture: q ? vortex : velocity, origin: [0, 1, 0] }, { buffer: b, bytesPerRow: row, rowsPerImage: 1 }, [nx, 1, nz]);
    device.queue.submit([e.finish()]); await b.mapAsync(GPUMapMode.READ);
    const v = new Float16Array(b.getMappedRange()), im = new ImageData(nx, nz);
    for (let z = 0; z < nz; z++) for (let x = 0; x < nx; x++) {
      const i = (z * row) / 2 + (thin ? 1 : 4) * x, o = 4 * (x + (nz - 1 - z) * nx), s = q ? Math.min(1, Math.max(0, 0.5 + v[i] / 100)) : Math.min(1, Math.hypot(v[i], v[i + 1], v[i + 2]) / 1.5);
      im.data.set([255 * s, 255 * (1 - Math.abs(2 * s - 1)), 255 * (1 - s), 255], o);
    }
    const t = new OffscreenCanvas(nx, nz); t.getContext('2d')!.putImageData(im, 0, 0);
    g.imageSmoothingEnabled = false; g.drawImage(t, 0, top, nx * zoom, nz * zoom); top += nz * zoom + 6;
    b.destroy();
  }
}

const cases: Record<string, (o: Record<string, number>) => Promise<Row[]>> = {
  async vortex() {
    const rows: Row[] = [], n = 64, size: Triple = [n + 2, n + 2, 6], k = (2 * Math.PI) / n, U = 0.04;
    for (const [half, tau] of [[false, 0.56], [false, 0.9], [true, 0.56]] as const) {
      const start = new Float32Array(4 * size[0] * size[1] * size[2]), nu = (tau - 0.5) / 3;
      for (let z = 0; z < size[2]; z++) for (let y = 0; y < size[1]; y++) for (let x = 0; x < size[0]; x++) {
        const i = 4 * (x + (y + z * size[1]) * size[0]);
        start[i] = U * Math.sin(k * x) * Math.cos(k * y); start[i + 1] = -U * Math.cos(k * x) * Math.sin(k * y);
        start[i + 3] = 0.75 * U * U * (Math.cos(2 * k * x) + Math.cos(2 * k * y));
      }
      const m: Motion = { ...still(), tau, lo: around, hi: around };
      const l = await Lattice.create(device, { size, half, frame: false, start }, m);
      const energy = async () => {
        const v = await l.macros(); let e = 0, mass = 0;
        for (let z = 1; z < size[2] - 1; z++) for (let y = 1; y <= n; y++) for (let x = 1; x <= n; x++) {
          const i = 4 * (x + (y + z * size[1]) * size[0]); e += v[i] ** 2 + v[i + 1] ** 2; mass += v[i + 3];
        }
        return [e, mass / (n * n * 4)];
      };
      const wait = Math.round(0.1 / (nu * k * k)), span = Math.round(0.5 / (nu * k * k));
      await l.run(same(wait, m)); const [a, ma] = await energy();
      await l.run(same(span, m)); const [b, mb] = await energy();
      rows.push(near(`vortex decay, tau ${tau}, ${half ? 16 : 32} bit: nu/nu0`, Math.log(a / b) / (4 * k * k * span) / nu, 1, 0.01));
      if (half) rows.push({ name: `  mean density change, ${span} steps`, value: (mb - ma).toExponential(2) });
      else rows.push(below('  mean density change', Math.abs(mb - ma), 1e-6));
      l.dispose();
    }
    return rows;
  },

  async channel() {
    const rows: Row[] = [];
    for (const tau of [0.56, 0.8]) {
      const errs: number[] = [], ns = [16, 32, 64];
      for (const n of ns) {
        // walls along (2, 1, 0), shifted by an odd amount so that no distance repeats
        const size: Triple = [2 * n + 2, n + 2, 3], nu = (tau - 0.5) / 3, lo = 0.217 * n, thick = 0.4 * n;
        const slab = (b: number) => prism([[-9, b - 4.5], [2 * n + 9, b + n + 4.5], [2 * n + 9, b + n + 4.5 + thick], [-9, b - 4.5 + thick]], -3, 6, (x, y, z) => [x, y, z]);
        const parts = [-2, -1, 0, 1].map((i) => slab(lo + i * n));
        const width = ((n - thick) * 2) / Math.sqrt(5), peak = 0.05 * (16 / n), g = (8 * nu * peak) / width ** 2;
        const m: Motion = { ...still(), tau, acc: [(2 * g) / Math.sqrt(5), g / Math.sqrt(5), 0], lo: around, hi: around };
        const { volume: _, ...b } = body(parts, size);
        const l = await Lattice.create(device, { size, half: false, frame: true, ...b }, m);
        await l.run(same(Math.round((1.6 * width ** 2) / nu / 2), m));
        const v = await l.macros(); let e = 0, w = 0;
        for (let y = 1; y <= n; y++) for (let x = 1; x <= 2 * n; x++) {
          const i = x + (y + size[1]) * size[0];
          if (b.solid?.[i]) continue;
          let s = (y - x / 2 - lo - thick) % n; if (s < 0) s += n;
          s *= 2 / Math.sqrt(5);
          const exact = (g / (2 * nu)) * s * (width - s), u = (2 * v[4 * i] + v[4 * i + 1]) / Math.sqrt(5);
          e += (u - exact) ** 2; w += exact ** 2;
        }
        errs.push(Math.sqrt(e / w)); l.dispose();
      }
      ns.forEach((n, i) => rows.push({ name: `channel at 26.6 deg, tau ${tau}, ${(0.6 * n * 0.894).toFixed(1)} cells: error`, value: errs[i].toExponential(2) }));
      const order = Math.log2(errs[0] / errs[2]) / 2;
      rows.push({ name: '  order', value: order.toFixed(2), limit: 'above 1.8', ok: order > 1.8 });
    }
    return rows;
  },

  // the conversion to 16 bit has to round, a plain cut to zero damps the flow
  async rounding() {
    const out = device.createBuffer({ size: 32, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_SRC }), to = device.createBuffer({ size: 32, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
    const code = `enable f16; @group(0) @binding(0) var<storage, read_write> o: array<f32, 8>; @group(0) @binding(1) var<storage, read_write> h: array<f16, 8>;
      override a: f32; @compute @workgroup_size(1) fn main() { for (var i = 0u; i < 4u; i++) { h[i] = f16(a + f32(i) * 0.00025); h[i + 4u] = f16(-a - f32(i) * 0.00025); }
      for (var i = 0u; i < 8u; i++) { o[i] = f32(h[i]); } }`;
    const pipe = await device.createComputePipelineAsync({ layout: 'auto', compute: { module: device.createShaderModule({ code }), entryPoint: 'main', constants: { a: 1 } } });
    const h = device.createBuffer({ size: 16, usage: GPUBufferUsage.STORAGE });
    const e = device.createCommandEncoder(), p = e.beginComputePass();
    p.setPipeline(pipe); p.setBindGroup(0, device.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: out } }, { binding: 1, resource: { buffer: h } }] }));
    p.dispatchWorkgroups(1); p.end(); e.copyBufferToBuffer(out, 0, to, 0, 32); device.queue.submit([e.finish()]);
    await to.mapAsync(GPUMapMode.READ);
    return [{ name: 'f16 of 1, 1.00025, 1.0005, 1.00075 and negative', value: [...new Float32Array(to.getMappedRange())].map((v) => v.toFixed(6)).join(' ') }];
  },

  // drag of a sphere in a free stream, Johnson and Patel 1999
  async sphere({ re = 100, d = 20, long = 240, wide = 160, time = 60, half = 1, u = 0.07 }) {
    const size: Triple = [long + 2, wide + 2, wide + 2], at = [0.3 * long + 0.31, wide / 2 + 0.63, wide / 2 + 0.44];
    const { volume: _, ...b } = body([sphere(at, d / 2)], size);
    const m: Motion = { ...still(), u: [u, 0, 0], tau: 0.5 + (3 * u * d) / re, lo: [FAR, FAR, FAR], hi: [OUT, FAR, FAR], ref: at as Triple };
    const l = await Lattice.create(device, { size, half: half === 1, frame: false, ...b }, m);
    const rows: number[][] = [], steps = Math.round((time * d) / u), scale = 1 / (0.5 * u * u * Math.PI * (d / 2) ** 2);
    const t = performance.now();
    for (let k = 0; k < steps; k += 256) { for (let j = 0; j < 256; j += 32) await l.run(same(32, m)); rows.push(...await l.loads()); }
    const speed = (l.cells * l.steps) / (performance.now() - t) / 1000;
    l.dispose();
    const mean = (from: number, to: number, k: number) => { const r = rows.slice(Math.floor(from * rows.length), Math.floor(to * rows.length)); return (scale * r.reduce((s, v) => s + v[k], 0)) / r.length; };
    const cd = mean(0.6, 1, 0), out: Row[] = [near(`sphere, Re ${re}, ${d} cells, ${half ? 16 : 32} bit: drag`, cd, re === 100 ? 1.09 : 0.656, 0.05)];
    out.push({ name: '  drag, 40 to 60 % and 80 to 100 % of the time', value: `${mean(0.4, 0.6, 0).toFixed(4)} ${mean(0.8, 1, 0).toFixed(4)}` });
    out.push({ name: '  blockage, tau, M cells/s', value: `${((100 * Math.PI * d * d) / 4 / wide ** 2).toFixed(2)} % ${m.tau.toFixed(4)} ${speed.toFixed(0)}` });
    if (re >= 280) {
      const from = Math.floor(rows.length * 0.6), my = mean(0.6, 1, 1), mz = mean(0.6, 1, 2), lift = rows.slice(from).map((r) => [scale * r[1] - my, scale * r[2] - mz]);
      let best = 0, st = 0, amp = 0;
      for (let f = 0.05; f < 0.3; f += 0.001) {
        let e = 0;
        for (const k of [0, 1]) { let c = 0, s = 0; lift.forEach((v, i) => { const a = (2 * Math.PI * f * u * i) / d, w = 1 - Math.cos((2 * Math.PI * i) / lift.length); c += w * v[k] * Math.cos(a); s += w * v[k] * Math.sin(a); }); e += c * c + s * s; }
        if (e > best) { best = e; st = f; amp = (2 * Math.sqrt(e)) / lift.length; }
      }
      out.push(near('  Strouhal number', st, 0.137, 0.05), { name: '  mean side force, amplitude', value: `${Math.hypot(my, mz).toFixed(4)} ${amp.toFixed(4)}` });
    }
    return out;
  },

  async speed() {
    const rows: Row[] = [];
    for (const [nx, ny, nz] of [[192, 128, 80], [256, 192, 128], [384, 192, 192]] as Triple[]) for (const half of [true, false]) {
      const size: Triple = [nx, ny, nz], bytes = 2 * 19 * nx * ny * nz * (half ? 2 : 4), name = `${((nx * ny * nz) / 1e6).toFixed(1)} M cells, ${half ? 16 : 32} bit`;
      if (bytes > 2e9) { rows.push({ name, value: `not run, ${(bytes / 1e9).toFixed(2)} GB` }); continue; }
      const { volume: _, ...b } = body([sphere([nx / 3, ny / 2, nz / 2], nz / 5)], size);
      const m: Motion = { ...still(), u: [0.07, 0, 0], tau: 0.5005, les: 0.4, hi: [OUT, FAR, FAR] };
      const l = await Lattice.create(device, { size, half, frame: false, ...b }, m), chunk = Math.max(8, Math.round(2.4e7 / l.cells));
      await l.run(same(chunk, m));
      const n = Math.round(4e9 / l.cells / chunk), t = performance.now();
      for (let i = 0; i < n; i++) await l.run(same(chunk, m));
      const s = (performance.now() - t) / 1000;
      rows.push({ name, value: `${((l.cells * n * chunk) / s / 1e6).toFixed(0)} M/s, ${((n * chunk) / s).toFixed(0)} steps/s, ${(bytes / 1e6).toFixed(0)} MB, ${b.links?.cell.length} links, ${((1000 * s) / n).toFixed(1)} ms per submission` });
      l.dispose();
    }
    return rows;
  },

  // how long a coarse sphere survives a relaxation time close to one half
  async stable({ d = 14, tau = 0.514, bulk = 1, les = 0, plain = 0, half = 1, u = 0.07, steps = 3000 }) {
    const size: Triple = [96, 80, 80], at = [30.31, 40.63, 40.44], { volume: _, watch: _w, ...b } = body([sphere(at, d / 2)], size);
    if (plain) for (let i = 0; i < b.links!.what.length; i++) b.links!.what[i] |= 32;
    const m: Motion = { ...still(), u: [u, 0, 0], tau, bulk, les, hi: [OUT, FAR, FAR], ref: at as Triple };
    const l = await Lattice.create(device, { size, half: half === 1, frame: false, ...b }, m), rows: number[][] = [];
    while (l.steps < steps) { await l.run(same(100, m)); rows.push(...await l.loads()); if (!Number.isFinite(rows.at(-1)![0])) break; }
    const scale = 1 / (0.5 * u * u * Math.PI * (d / 2) ** 2), tail = rows.slice(-300).map((r) => r[0] * scale), mean = tail.reduce((a, v) => a + v, 0) / tail.length;
    l.dispose();
    return [{ name: `tau ${tau} bulk ${bulk} les ${les} plain ${plain} ${half ? 16 : 32} bit`, value: `${l.steps} steps, drag ${mean.toFixed(3)} rms ${Math.sqrt(tail.reduce((a, v) => a + (v - mean) ** 2, 0) / tail.length).toFixed(3)}` }];
  },

  // the same through the library: a sphere of 1 m in nested grids
  async ball({ re = 100, cells = 3e5, levels = 4, time = 40, bits = 16, kick = 0, wake = 3 }) {
    const spec: TunnelSpec = { parts: [sphere([0.013, 0.021, 0.017], 0.5)], speed: 1, viscosity: 1 / re, density: 1, alpha: 0, beta: 0, reference: { area: Math.PI / 4, span: 1, mac: 1, at: [0, 0, 0] }, cells, half: false, levels, wake, bits: bits as 16 | 32, smagorinsky: 0 };
    const T = await createTunnel(device, spec), t0 = performance.now(); let steps = 0;
    if (kick) { T.set({ alpha: 10 }); while (T.t < kick) await T.advance(15); T.set({ alpha: 0 }); }
    while (T.t < time) steps += (await T.advance(15)).steps;
    const f = await T.forces(), s = (performance.now() - t0) / 1000, d = 1 / T.levels.at(-1)!.spacing;
    const out = [near(`sphere, Re ${re}, ${d.toFixed(1)} cells, ${levels} grids, ${bits} bit: drag`, f.mean.CD, re === 100 ? 1.09 : 0.656, 0.05),
      { name: '  lift, side, drift of the drag', value: [f.mean.CL, f.mean.CY, f.drift.CD].map((v) => v.toFixed(4)).join(' ') },
      { name: '  cells, steps/s, blockage', value: `${(T.cells / 1e6).toFixed(2)} M ${(steps / s).toFixed(0)} ${((100 * Math.PI) / 4 / T.box.size[1] / T.box.size[2]).toFixed(2)} %` }];
    if (re >= 280) {
      const n = f.t.length, from = Math.floor(n / 2), dt = (f.t[n - 1] - f.t[from]) / (n - 1 - from); let best = 0, st = 0;
      for (let q = 0.05; q < 0.3; q += 0.001) {
        let e = 0;
        for (const k of [0, 2]) { let c = 0, w = 0; const mean = k ? f.mean.CY : f.mean.CL; for (let i = from; i < n; i++) { const a = 2 * Math.PI * q * (i - from) * dt, h = (1 - Math.cos((2 * Math.PI * (i - from)) / (n - from))) * (f.coefficients[6 * i + k] - mean); c += h * Math.cos(a); w += h * Math.sin(a); } e += c * c + w * w; }
        if (e > best) { best = e; st = q; }
      }
      out.push({ name: '  lift over the last fifth', value: Array.from({ length: 16 }, (_, i) => f.coefficients[6 * Math.floor(n * (0.8 + i / 80))].toFixed(4)).join(' ') });
      out.push(near('  Strouhal number', st, 0.137, 0.05));
    }
    T.dispose();
    return out;
  },

  // flat plate of aspect ratio 2 at Re 300, values read from figure 7 of Taira and Colonius 2009
  async plate({ alpha = 10, cells = 4e5, time = 25, wake = 1.5, thick = 0.037 }) {
    const spec: TunnelSpec = { parts: [box([-0.5, -1, -thick / 2], [0.5, 1, thick / 2])], speed: 1, viscosity: 1 / 300, density: 1, alpha, beta: 0, reference: { area: 2, span: 2, mac: 1, at: [0, 0, 0] }, cells, half: true, wake };
    const T = await createTunnel(device, spec);
    while (T.t < time) await T.advance(15);
    const f = await T.forces(), k = [10, 20, 30, 40].indexOf(alpha);
    const out = [near(`plate AR 2, Re 300, ${alpha} deg, ${(1 / T.levels.at(-1)!.spacing).toFixed(0)} cells per chord: lift`, f.mean.CL, [0.375, 0.48, 0.57, 0.635][k], 0.1), near('  drag', f.mean.CD, [0.28, 0.378, 0.533, 0.69][k], 0.1), { name: '  drift of lift and drag', value: `${f.drift.CL.toFixed(4)} ${f.drift.CD.toFixed(4)}` }];
    T.dispose();
    return out;
  },

  // the two metre glider of the start document, parts as `plane.shape` gives them
  async glider({ alpha = 4, beta = 0, speed = 12, cells = 8e5, chords = 12, pitch = 0, gust = 0, half = 1, look = 0 }) {
    const g = await (await fetch('/test/glider.json')).json() as { parts: { positions: number[]; normals: number[]; indices: number[] }[]; area: number; span: number; mac: number; macAt: Triple };
    const parts = g.parts.map((p) => ({ positions: Float32Array.from(p.positions), normals: Float32Array.from(p.normals), indices: Uint32Array.from(p.indices) }));
    const spec: TunnelSpec = { parts, speed, viscosity: 1.46e-5, density: 1.225, alpha, beta, reference: { area: g.area, span: g.span, mac: g.mac, at: g.macAt }, cells, half: half === 1,
      ...(pitch ? { pitch: { amplitude: pitch, frequency: speed / (8 * g.mac) } } : {}), ...(gust ? { wind: [{ kind: 'gust' as const, direction: 'up' as const, size: gust, length: 6 * g.mac, at: 8 * g.mac }] } : {}) };
    const t0 = performance.now(), T = await createTunnel(device, spec), made = performance.now() - t0;
    while (T.t * speed < chords * g.mac) await T.advance(12);
    const f = await T.forces(), n = f.t.length, cp = await T.surface(), checks = await T.checks();
    T.sample(); await picture(T.levels, 2, look === 1);
    T.dispose();
    return [{ name: `glider, ${alpha} deg, beta ${beta}, ${speed} m/s, ${(g.mac / T.levels.at(-1)!.spacing).toFixed(0)} cells per chord: CL CD CY Cl Cm Cn`, value: [f.mean.CL, f.mean.CD, f.mean.CY, f.mean.Cl, f.mean.Cm, f.mean.Cn].map((v) => v.toFixed(4)).join(' ') },
      { name: '  CL over time', value: Array.from({ length: 16 }, (_, i) => f.coefficients[6 * Math.floor(((i + 1) * n) / 16 - 1)].toFixed(3)).join(' ') },
      { name: '  cells, made in, cp from to, verdict', value: `${(T.cells / 1e6).toFixed(2)} M ${made.toFixed(0)} ms ${cp.reduce((a, v) => Math.min(a, v), 9).toFixed(2)} ${cp.reduce((a, v) => Math.max(a, v), -9).toFixed(2)} ${verdict(checks)}` },
      { name: '  checks not ok', value: checks.filter((c) => c.state !== 'ok').map((c) => `${c.id} ${c.value?.toPrecision(3)} ${c.state}`).join(', ') }];
  },

  async wing({ re = 1e5, alpha = 4, cells = 8e5, levels = 4, time = 12, aspect = 6, thickness = 0.12, half = 1, les = 0.1, bits = 16, turn = 0, bulk = 1, model = 1, wake = 0.6, slab = 0, zoom = 3, q = 0 }) {
    const spec: TunnelSpec = { parts: [wing(1, aspect, thickness)], speed: 10, viscosity: 10 / re, density: 1.225, alpha: turn ? 0 : alpha, beta: 0, reference: { area: aspect, span: aspect, mac: 1, at: [0.25, 0, 0] }, cells, half: half === 1 && !slab, slab: slab === 1, levels, bits: bits as 16 | 32, smagorinsky: les, bulk, wake, walls: (['resolved', 'model', 'free'] as const)[model] };
    const t0 = performance.now(), T = await createTunnel(device, spec), made = performance.now() - t0, out: Row[] = [];
    if (turn) { while (T.t * 10 < turn) await T.advance(15); T.set({ alpha }); await T.forces(); }
    let steps = 0, worst = 0; const t1 = performance.now(), begin = T.t;
    while ((T.t - begin) * 10 < time) { const a = performance.now(); steps += (await T.advance(12)).steps; worst = Math.max(worst, performance.now() - a); }
    const s = (performance.now() - t1) / 1000, f = await T.forces(), n = f.t.length;
    out.push({ name: `wing AR ${aspect}, Re ${re}, ${alpha} deg: CL CD Cm`, value: [f.mean.CL, f.mean.CD, f.mean.Cm].map((v) => v.toFixed(4)).join(' ') });
    out.push({ name: '  drift', value: [f.drift.CL, f.drift.CD, f.drift.Cm].map((v) => v.toFixed(4)).join(' ') });
    out.push({ name: '  CL over time', value: Array.from({ length: 12 }, (_, i) => f.coefficients[6 * Math.floor(((i + 1) * n) / 12 - 1)].toFixed(3)).join(' ') });
    out.push({ name: '  cells per chord, cells, steps/s, made in, worst ms', value: `${(1 / T.levels.at(-1)!.spacing).toFixed(1)} ${(T.cells / 1e6).toFixed(2)} M ${(steps / s).toFixed(0)} ${made.toFixed(0)} ms ${worst.toFixed(0)}` });
    out.push({ name: '  grids', value: T.levels.map((l) => l.size.join('x')).join(' ') });
    const cp = await T.surface(), p = spec.parts[0].positions, at = (y: number, x: number, up: boolean) => { let best = 0, d = 9; for (let i = 0; i < cp.length; i++) { const e = Math.abs(p[3 * i] - x) + Math.abs(p[3 * i + 1] - y); if ((p[3 * i + 2] > 0) === up && e < d) { d = e; best = i; } } return cp[best].toFixed(2); };
    out.push({ name: '  cp near the tip at 5, 30, 70 % upper / lower', value: [0.05, 0.3, 0.7].map((x) => `${at(aspect / 2, x, true)}/${at(aspect / 2, x, false)}`).join(' ') });
    const parts = await T.split(), checks = await T.checks();
    out.push({ name: `  checks: ${verdict(checks)}`, value: checks.map((c) => `${c.id} ${c.value?.toPrecision(3)} ${c.state}`).join(', ') });
    out.push({ name: '  surface sums: pressure x z, friction x z, area', value: [...parts.pressure, ...parts.friction, parts.wetted].map((v) => v.toFixed(4)).join(' ') });
    out.push({ name: '  force on x and z over CL area', value: [0, 2].map((k) => { let a = 0, m = 0; for (let i = n >> 1; i < n; i++) { a += f.force[3 * i + k]; m++; } return (a / m / (0.5 * 1.225 * 100 * aspect)).toFixed(4); }).join(' ') });
    T.sample();
    await picture(zoom > 4 ? T.levels.slice(-1) : T.levels, zoom, q === 1);
    T.dispose();
    return out;
  },

  // no body: a uniform stream seen from an oscillating frame, and a gust on its way through
  async frame({ n = 48, tau = 0.505, period = 800, A = 0.2, les = 0.25 }) {
    const size: Triple = [n, 3, n], u = 0.07, w = 2 * Math.PI / period, around: Triple = [0, 2, 0], c = (n - 1) / 2;
    const at = (t: number): Motion => { const a = A * Math.sin(w * t); return { ...still(), tau, les, lo: around, hi: [1, 2, 0], u: [u * Math.cos(a), 0, u * Math.sin(a)], spin: [0, A * w * Math.cos(w * t), 0], dspin: [0, -A * w * w * Math.sin(w * t), 0], pivot: [c, 0, c] }; };
    const l = await Lattice.create(device, { size, half: true, frame: true }, at(0)), rows: Row[] = [];
    let worst = 0;
    for (let k = 0; k < 8; k++) {
      await l.run(Array.from({ length: 300 }, (_, i) => at(l.steps + i + 0.5)));
      const v = await l.macros(), m = at(l.steps); let e = 0, count = 0;
      for (let z = 1; z < n - 1; z++) for (let x = 1; x < n - 1; x++) { const i = x + (1 + z * 3) * n; e += (v[4 * i] - m.u[0] + m.spin[1] * (z - c)) ** 2 + (v[4 * i + 2] - m.u[2] - m.spin[1] * (x - c)) ** 2; count++; }
      worst = Math.max(worst, Math.sqrt(e / count) / u);
    }
    rows.push(below('uniform stream in a pitching frame, error over speed', worst, 0.01));
    l.dispose();
    const L = 40, G = 0.2 * u, ride = (t: number): Motion => ({ ...still(), tau, lo: around, hi: [1, 2, 0], u: [u, 0, 0], gust: G, gustLength: L, gustDir: [0, 0, 1], phase: u * t - 5 });
    const b = await Lattice.create(device, { size, half: true, frame: true }, ride(0)); let e = 0, top = 0;
    for (let k = 0; k < 12; k++) {
      await b.run(Array.from({ length: 100 }, (_, i) => ride(b.steps + i + 0.5)));
      const v = await b.macros(), x = (u * b.steps - 5 - Math.floor(c)) / L, want = x > 0 && x < 1 ? 0.5 * (1 - Math.cos(2 * Math.PI * x)) : 0, got = v[4 * (Math.floor(c) + (1 + Math.floor(c) * 3) * n) + 2] / G;
      e = Math.max(e, Math.abs(got - want)); top = Math.max(top, got);
    }
    rows.push(below('gust at the middle of the box, largest error over its size', e, 0.05), { name: '  largest value seen', value: top.toFixed(3) });
    b.dispose();
    return rows;
  },

  // the same through all grids of the tunnel, with a speck for an aircraft and its walls switched off
  async empty({ wall = 0, bits = 16, k = 0.2, amplitude = 2, levels = 5, cells = 3e5, path = 16 }) {
    const speed = 10, f = (k * speed) / Math.PI, spec: TunnelSpec = { parts: [wing(1, 6, 0.12)], speed, viscosity: 1e-4, density: 1, alpha: 0, beta: 0, reference: { area: 6, span: 6, mac: 1, at: [0.25, 0, 0] }, cells, half: false, slab: true, levels, bits: bits as 16 | 32, walls: 'free', pitch: { amplitude, frequency: f } };
    spec.parts[0].positions = spec.parts[0].positions.map((v, i) => (i % 3 === 1 ? v : i % 3 === 0 ? 0.02 * v : 0.00123 + 1e-4 * v));
    const T = await createTunnel(device, spec), grids = (T as unknown as { grids: Lattice[] }).grids, rows: Row[] = [], A = (amplitude * Math.PI) / 180, w = 2 * Math.PI * f;
    if (!wall) Object.assign((grids.at(-1) as unknown as { pipes: object }).pipes, { walls: undefined, hold: undefined });
    for (let stop = path / 4; stop <= path; stop += path / 4) {
      while (T.t * speed < stop) await T.advance(15);
      const a = A * Math.sin(w * T.t), q = (A * w * Math.cos(w * T.t)) / speed;
      const each: string[] = [];
      for (const [i, g] of grids.entries()) {
        const v = await g.macros(), [nx, ny, nz] = g.size, { origin: o, spacing: h } = T.levels[i]; let up = 0, along = 0, rms = 0, n = 0;
        for (let z = 2; z < nz - 2; z++) for (let x = 2; x < nx - 2; x++) {
          const c = x + (1 + z * ny) * nx, X = o[0] + (x - 0.5) * h - 0.25, Z = o[2] + (z - 0.5) * h;
          if (Math.hypot(X, Z) < 0.2 || (i < grids.length - 1 && inside(T.levels[i + 1], X + 0.25, Z))) continue;
          const du = v[4 * c] / 0.07 - Math.cos(a) + q * Z, dw = v[4 * c + 2] / 0.07 - Math.sin(a) - q * X;
          up += dw; along += du; rms += du * du + dw * dw; n++;
        }
        each.push(`${(along / n / A).toFixed(3)} ${(up / n / A).toFixed(3)} ${(Math.sqrt(rms / n) / A).toFixed(3)}`);
      }
      rows.push({ name: `after ${stop} chords, mean error along, up, rms over amplitude`, value: each.join(' | ') });
    }
    T.dispose();
    return rows;
  },

  // smoke behind a wing, seen from behind and from above; ahead of it a puff rides with the stream
  async smoke({ alpha = 8, path = 5, count = 120, length = 256 }) {
    const speed = 10, spec: TunnelSpec = { parts: [wing(1, 6, 0.12)], speed, viscosity: 1e-4, density: 1.225, alpha, beta: 0, reference: { area: 6, span: 6, mac: 1, at: [0.25, 0, 0] }, cells: 8e5, half: true };
    const T = await createTunnel(device, spec), seeds = Float32Array.from({ length: 3 * count }, (_, i) => [-0.6, 6.8 * ((i / 3 | 0) / (count - 1) - 0.5), -0.05][i % 3]);
    while (T.t * speed < 4) await T.advance(12);
    const m = await T.smoke(seeds, length); let n = 0; const from = T.t;
    while ((T.t - from) * speed < path) { await T.advance(12); T.sample(); n++; }
    const row = Math.ceil((length * 16) / 256) * 256, to = device.createBuffer({ size: row * count, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ }), e = device.createCommandEncoder();
    e.copyTextureToBuffer({ texture: m.texture }, { buffer: to, bytesPerRow: row }, [length, count]); device.queue.submit([e.finish()]);
    await to.mapAsync(GPUMapMode.READ);
    const v = new Float32Array(to.getMappedRange()), canvas = document.createElement('canvas'), g = canvas.getContext('2d')!; canvas.width = 1400; canvas.height = 900;
    g.fillStyle = '#111'; g.fillRect(0, 0, 1400, 900); g.fillStyle = '#8cf';
    let live = 0, wrong = 0;
    for (let j = 0; j < count; j++) for (let i = 0; i < length; i++) {
      const [x, y, z, w] = v.subarray((j * row) / 4 + 4 * i, (j * row) / 4 + 4 * i + 4);
      if (w < 0) continue;
      live++;
      const o = ((count - 1 - j) * row) / 4 + 4 * i; if (v[o + 3] > 0) wrong = Math.max(wrong, Math.abs(v[o + 1] + y));
      g.fillRect(100 + 180 * (x + 0.6), 620 - 80 * y, 2, 2); g.fillRect(700 + 100 * y, 200 - 100 * (z - 0.14 * x), 2, 2);
    }
    document.body.replaceChildren(canvas);
    T.dispose();
    return [{ name: 'puffs in the air, samples', value: `${live} ${n}` }, below('  left against right, metres', wrong, 1e-3)];
  },

  // section in pitch or gust against thin-section theory (Theodorsen 1935, Sears 1941 through Kuessner's function)
  async unsteady({ bits = 16, k = 0.2, amplitude = 2, cells = 3e5, cycles = 3, gust = 0, length = 8, alpha = 0, model = 1, levels = 5 }) {
    const speed = 10, f = (k * speed) / Math.PI, spec: TunnelSpec = { parts: [wing(1, 6, 0.12)], speed, viscosity: 1e-4, density: 1.225, alpha, beta: 0, reference: { area: 6, span: 6, mac: 1, at: [0.25, 0, 0] }, cells, half: false, slab: true, levels, bits: bits as 16 | 32,
      walls: (['resolved', 'model', 'free'] as const)[model], ...(gust ? { wind: [{ kind: 'gust' as const, direction: 'up' as const, size: gust, length, at: 10 }] } : { pitch: { amplitude, frequency: f } }) };
    const T = await createTunnel(device, spec), end = gust ? (10 + 2 * length) / speed : cycles / f;
    while (T.t < end) await T.advance(15);
    const r = await T.forces(), n = r.t.length, rows: Row[] = [];
    if (gust) {
      let top = 0, when = 0;
      for (let i = 0; i < n; i++) if (r.t[i] * speed > 9 && r.coefficients[6 * i] > top) { top = r.coefficients[6 * i]; when = r.t[i] * speed; }
      const kuessner = (s: number) => (s < 0 ? 0 : 1 - 0.5 * Math.exp(-0.13 * s) - 0.5 * Math.exp(-s)), wg = (x: number) => (x > 0 && x < length ? (0.5 * gust * (1 - Math.cos((2 * Math.PI * x) / length))) / speed : 0);
      let best = 0, there = 0;
      for (let x = 0; x < 2 * length; x += 0.05) { let c = 0; for (let y = 0; y < x; y += 0.02) c += 2 * Math.PI * kuessner(2 * (x - y)) * (wg(y + 0.02) - wg(y)); if (c > best) { best = c; there = 10 + x - 0.25; } }
      rows.push({ name: `gust ${gust} m/s, ${length} chords: lift at the peak, chords travelled`, value: `${top.toFixed(3)} at ${when.toFixed(1)}, thin section ${best.toFixed(3)} at ${there.toFixed(1)}` });
    } else {
      const w = 2 * Math.PI * f, A = (amplitude * Math.PI) / 180, from = r.t.findIndex((t) => t > end - 1 / f);
      const fit = (c: number) => { let a = 0, b = 0; for (let i = from; i < n; i++) { a += r.coefficients[6 * i + c] * Math.sin(w * r.t[i]); b += r.coefficients[6 * i + c] * Math.cos(w * r.t[i]); } return [(2 * a) / (n - from), (2 * b) / (n - from)]; };
      // C(k) after R. T. Jones, pitch about the quarter chord
      const F = 1 - (0.165 * k * k) / (k * k + 0.0455 ** 2) - (0.335 * k * k) / (k * k + 0.09), G = -(0.165 * 0.0455 * k) / (k * k + 0.0455 ** 2) - (0.335 * 0.3 * k) / (k * k + 0.09);
      const re = Math.PI * 0.5 * k * k + 2 * Math.PI * (F - G * k), im = Math.PI * k + 2 * Math.PI * (G + F * k), [a, b] = fit(0);
      rows.push({ name: `pitch ${amplitude} deg, k ${k}: lift per radian, phase`, value: `${(Math.hypot(a, b) / A).toFixed(3)} at ${((Math.atan2(b, a) * 180) / Math.PI).toFixed(1)} deg, thin section ${Math.hypot(re, im).toFixed(3)} at ${((Math.atan2(im, re) * 180) / Math.PI).toFixed(1)} deg` });
      const [c, d] = fit(4); rows.push({ name: '  moment per radian, in and out of phase', value: `${(c / A).toFixed(3)} ${(d / A).toFixed(3)}, thin section ${((Math.PI * 3 * k * k) / 16).toFixed(3)} ${(-Math.PI * k / 2).toFixed(3)}` });
    }
    rows.push({ name: '  CL over time', value: Array.from({ length: 24 }, (_, i) => r.coefficients[6 * Math.floor(((i + 1) * n) / 24 - 1)].toFixed(3)).join(' ') });
    rows.push({ name: '  mean CL CD, made of', value: `${r.mean.CL.toFixed(4)} ${r.mean.CD.toFixed(4)} ${n} entries` });
    T.dispose();
    return rows;
  },

  // a uniform stream along walls without friction should go on for ever; what it loses is the friction of the grid
  async glide({ tau = 0.5005, slip = 2, les = 0 }) {
    const rows: Row[] = [], n = 24, u = 0.07;
    for (const m of [1, 2, 4, 8, 1e6]) {
      const flat = m === 1e6, long = flat ? 16 : m * n, size: Triple = [long + 2, n + 2, 3], thick = 6.4, L = Math.hypot(m, 1), e = flat ? 9 : 6 * m;
      const slab = (b: number) => prism([[-e, b - 6], [long + e, b + (flat ? -6 : n + 6)], [long + e, b + (flat ? -6 : n + 6) + thick], [-e, b - 6 + thick]], -3, 6, (x, y, z) => [x, y, z]);
      const parts = flat ? [slab(10.217)] : [-2, -1, 0, 1, 2].map((i) => slab(4.217 + i * n));
      const M: Motion = { ...still(), u: [(u * m) / L, u / L, 0], tau, slip, les, lo: around, hi: around }, { volume: _, ...b } = body(parts, size);
      const l = await Lattice.create(device, { size, half: false, frame: false, ...b }, M), steps = 2000;
      const see = async () => {
      const v = await l.macros(); let sum = 0, normal = 0, count = 0;
      for (let y = 1; y <= n; y++) for (let x = 1; x <= long; x++) { const i = x + (y + size[1]) * size[0]; if (b.solid![i]) continue; count++; sum += (v[4 * i] * m + v[4 * i + 1]) / L; normal += Math.abs(v[4 * i + 1] * m - v[4 * i]) / L; }
      return [sum / count / u, normal / count / u]; };
      await l.run(same(500, M)); const [a] = await see(); await l.run(same(steps, M)); const [c, cross] = await see();
      // both walls slow the layer between them
      const width = ((n - thick) * m) / L;
      rows.push({ name: `glide, slope 1:${flat ? 'inf' : m}, slip ${slip}`, value: `mean ${a.toFixed(4)} ${c.toFixed(4)}  Cf ${(((a - c) * width) / (u * steps)).toExponential(2)}  cross flow ${cross.toExponential(1)}` });
      l.dispose();
    }
    return rows;
  },

  async mass() {
    const rows: Row[] = [], n = 48, size: Triple = [n + 2, n + 2, n + 2];
    for (const half of [false, true]) {
      const { volume, ...b } = body([sphere([24.3, 25.1, 24.8], 8)], size);
      const m: Motion = { ...still(), u: [0.05, 0.02, 0], tau: 0.53, lo: around, hi: around };
      const l = await Lattice.create(device, { size, half, frame: false, ...b }, m);
      const sum = async () => {
        const v = await l.macros(); let s = 0;
        for (let z = 1; z <= n; z++) for (let y = 1; y <= n; y++) for (let x = 1; x <= n; x++) { const i = x + (y + z * (n + 2)) * (n + 2); if (!b.solid?.[i]) s += v[4 * i + 3]; }
        return s / n ** 3;
      };
      if (!half) rows.push(near('sphere volume in cells', volume, (4 / 3) * Math.PI * 512, 0.02, 0));
      const a = await sum(); await l.run(same(1000, m)); const c = await sum();
      rows.push({ name: `density drift past a cut sphere, 1000 steps, ${half ? 16 : 32} bit`, value: (c - a).toExponential(2) });
      l.dispose();
    }
    return rows;
  },
};

Object.assign(globalThis, {
  run: async (name: string, o: Record<string, number>) => {
    errors.length = 0;
    const rows = await cases[name](o).catch((e: Error): Row[] => [{ name: 'failed', value: String(e.stack), ok: false }]);
    return [...rows, ...errors.map((value) => ({ name: 'device error', value, ok: false }))];
  },
});
export { cases, FAR, MIRROR, OUT };
