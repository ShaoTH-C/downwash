import type { Grid } from './tunnel.ts';

const lit = (v: number) => (Number.isInteger(v) ? `${v}.0` : String(v));
const vec = (v: readonly number[]) => `vec3f(${v.map(lit).join(',')})`;

const code = (grids: Grid[], half: boolean, count: number, length: number) => `
struct Step { dt: f32, speed: f32, head: u32, _a: u32 };
@group(0) @binding(0) var<uniform> s: Step;
@group(0) @binding(1) var<storage, read_write> puff: array<vec4f>;
@group(0) @binding(2) var<storage, read> seeds: array<vec4f>;
@group(0) @binding(3) var out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var linear: sampler;
${grids.map((_, i) => `@group(0) @binding(${5 + i}) var v${i}: texture_3d<f32>;`).join('\n')}
fn wind(at: vec3f) -> vec4f {
  var p = at;
  ${half ? 'p.y = abs(p.y);' : ''}
  var v = vec4f(0.0, 0.0, 0.0, -1.0);
  ${grids.map((g, i) => {
    const size = vec(g.size.map((n) => n * g.spacing)), rim = vec(g.size.map((n) => 0.5 / n));
    return { i, line: `{ let q = (p - ${vec(g.origin)}) / ${size}; if (all(q ${half ? '* vec3f(1.0, 0.0, 1.0) ' : ''}>= ${half ? `${rim} * vec3f(1.0, 0.0, 1.0)` : rim}) && all(q <= 1.0 - ${rim})) { let c = textureSampleLevel(v${i}, linear, q, 0.0); v = vec4f(c.xyz, length(c.xyz)); } }` };
  }).toReversed().map(({ line }, k) => (k ? `if (v.w < 0.0) ${line}` : line)).join('\n  ')}
  ${half ? 'if (at.y < 0.0) { v.y = -v.y; }' : ''}
  return v;
}
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let line = id.x / ${length}u; let k = id.x % ${length}u;
  if (line >= ${count}u) { return; }
  var p = puff[id.x];
  if (k == s.head) { let start = seeds[line].xyz; p = vec4f(start, wind(start).w); }
  else if (p.w > 0.0) {
    let a = wind(p.xyz); let b = wind(p.xyz + 0.5 * s.dt * s.speed * a.xyz);
    p = vec4f(p.xyz + s.dt * s.speed * b.xyz, select(min(a.w, b.w), -1.0, min(a.w, b.w) < 0.02));
  }
  puff[id.x] = p;
  textureStore(out, vec2u((s.head + ${length}u - k) % ${length}u, line), p);
}`;

// Lines of smoke: every sample() moves what is in the air and lets out one more puff at each seed.
export class Smoke {
  readonly texture: GPUTexture;                       // a row per seed, the youngest puff first: position in metres and speed over U, negative where there is none
  private device: GPUDevice;
  private pipe: GPUComputePipeline;
  private group: GPUBindGroup;
  private step: GPUBuffer;
  private puffs: GPUBuffer;
  private seeds: GPUBuffer;
  private head = 0;
  private last: number;
  private total: number;
  private length: number;

  private constructor(device: GPUDevice, grids: Grid[], pipe: GPUComputePipeline, count: number, length: number, t: number) {
    const S = GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST;
    this.device = device; this.pipe = pipe; this.last = t; this.length = length; this.total = count * length;
    this.texture = device.createTexture({ size: [length, count], format: 'rgba32float', usage: GPUTextureUsage.STORAGE_BINDING | GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_SRC });
    this.step = device.createBuffer({ size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    this.puffs = device.createBuffer({ size: 16 * this.total, usage: S });
    this.seeds = device.createBuffer({ size: 16 * count, usage: S });
    device.queue.writeBuffer(this.puffs, 0, new Float32Array(4 * this.total).fill(-1));
    const buffers = [this.step, this.puffs, this.seeds].map((buffer) => ({ buffer }));
    this.group = device.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [...buffers, this.texture.createView(), device.createSampler({ magFilter: 'linear', minFilter: 'linear' }), ...grids.map((g) => g.velocity.createView())]
      .map((resource, binding) => ({ binding, resource })) });
  }

  static async create(device: GPUDevice, grids: Grid[], half: boolean, seeds: Float32Array, length: number, t: number) {
    const count = seeds.length / 3, module = device.createShaderModule({ code: code(grids, half, count, length) });
    const smoke = new Smoke(device, grids, await device.createComputePipelineAsync({ layout: 'auto', compute: { module, entryPoint: 'main' } }), count, length, t);
    smoke.move(seeds);
    return smoke;
  }

  move(seeds: Float32Array) {
    this.device.queue.writeBuffer(this.seeds, 0, Float32Array.from({ length: (seeds.length / 3) * 4 }, (_, i) => (i % 4 === 3 ? 0 : seeds[3 * (i >> 2) + (i % 4)])));
  }

  draw(p: GPUComputePassEncoder, t: number, speed: number) {
    const data = new ArrayBuffer(16);
    this.head = (this.head + 1) % this.length;
    new Float32Array(data).set([t - this.last, speed]); new Uint32Array(data)[2] = this.head;
    this.last = t;
    this.device.queue.writeBuffer(this.step, 0, data);
    p.setPipeline(this.pipe); p.setBindGroup(0, this.group); p.dispatchWorkgroups(Math.ceil(this.total / 64));
  }

  dispose() { this.texture.destroy(); this.step.destroy(); this.puffs.destroy(); this.seeds.destroy(); }
}
