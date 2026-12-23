import type { Grid } from 'tunnel';
import {
  abs, Break, cameraPosition, cameraProjectionMatrix, cameraViewMatrix, Discard, dot, float, Fn, If, interleavedGradientNoise, Loop, max, min, mix, normalize,
  positionWorld, screenCoordinate, smoothstep, storage, texture3D, uniform, varying, vec2, vec3, vec4, vertexIndex, instancedArray, instanceIndex, int,
} from 'three/tsl';
import * as THREE from 'three/webgpu';
import { fill } from './buffers';

export type Axis = 'x' | 'y' | 'z';
const LINES = 60;
const POINTS = 420;

// the seeds stand on a line between two points y, z
export interface Rake {
  from: [number, number];
  to: [number, number];
}

export type Tone = 'speed' | 'pressure';

export const SPEED = 1.5; // times the free stream
export const PRESSURE = 1; // cp

// viridis as a polynomial (M. Zucker, CC0), sRGB
const VIRIDIS: [number, number, number][] = [
  [0.27773, 0.00541, 0.3341], [0.10509, 1.40461, 1.38459], [-0.33086, 0.21485, 0.0951], [-4.63423, -5.7991, -19.33244],
  [6.22827, 14.17993, 56.69055], [4.77638, -13.74515, -65.35303], [-5.43546, 4.64585, 26.31244],
];
const BLUE = new THREE.Color('#2166ac');
const RED = new THREE.Color('#b2182b');
const WHITE = new THREE.Color('#f7f7f7');

function css(at: (t: number) => string) {
  return `linear-gradient(to right, ${Array.from({ length: 13 }, (_, i) => at(i / 12)).join(', ')})`;
}

export const legend: Record<Tone, string> = {
  speed: css((t) => `rgb(${[0, 1, 2].map((k) => Math.round(255 * VIRIDIS.reduceRight((a, c) => a * t + c[k], 0))).join(' ')})`),
  pressure: css((t) => {
    const v = 2 * t - 1;
    return `#${WHITE.clone().lerp(v > 0 ? RED : BLUE, Math.abs(v)).getHexString()}`;
  }),
};

type Num = THREE.Node<'float'>;
type V3 = THREE.Node<'vec3'>;
type V4 = THREE.Node<'vec4'>;

function speedColour(speed: Num): V3 {
  const t = speed.div(SPEED).clamp(0, 1);
  const c = VIRIDIS.slice(0, -1).reduceRight<V3>((a, k) => a.mul(t).add(vec3(...k)), vec3(...VIRIDIS[6]));
  return c.clamp(0, 1).pow(vec3(2.2));
}

export function pressureColour(cp: Num): V3 {
  const v = cp.div(PRESSURE).clamp(-1, 1);
  const rgb = (c: THREE.Color) => vec3(c.r, c.g, c.b);
  return mix(rgb(WHITE), v.greaterThan(0).select(rgb(RED), rgb(BLUE)), abs(v));
}

// a texture that three.js did not make
class GridTexture extends THREE.ExternalTexture {
  is3DTexture = true;

  constructor(source: GPUTexture) {
    super(source);
    this.type = THREE.HalfFloatType;
    this.minFilter = this.magFilter = THREE.LinearFilter;
    this.generateMipmaps = false;
  }
}

export class FlowView {
  group = new THREE.Group();
  threshold = uniform(2);
  tone = uniform(0);
  private faded = uniform(0);
  private back = uniform(new THREE.Color());
  low: THREE.Vector3;
  high: THREE.Vector3;
  private textures: GridTexture[] = [];
  // the slice covers the second finest grid, further out the flow is uniform
  private near: THREE.Box3;
  private vortices: THREE.Mesh;
  private slice: THREE.Mesh;
  private boxes: THREE.LineSegments;
  private lines: THREE.LineSegments;
  private march: THREE.ComputeNode;
  private rake = { from: uniform(new THREE.Vector2()), to: uniform(new THREE.Vector2()) };

  constructor(levels: Grid[], half: boolean) {
    const grids = levels.map((g) => {
      const velocity = new GridTexture(g.velocity);
      const vortex = new GridTexture(g.vortex);
      this.textures.push(velocity, vortex);
      const from = new THREE.Vector3(...g.origin);
      const size = new THREE.Vector3(...g.size).multiplyScalar(g.spacing);
      return { velocity, vortex, from, size, to: from.clone().add(size), h: g.spacing };
    });
    const [outer] = grids;
    this.low = outer.from.clone();
    this.high = outer.to.clone();
    if (half) this.low.y = -outer.to.y;

    const inner = grids[Math.max(0, grids.length - 2)];
    this.near = new THREE.Box3(inner.from.clone().setY(half ? -inner.to.y : inner.from.y), inner.to);

    // the finest grid that holds the point; the left half of a half model is the mirror image
    const finest = (what: 'velocity' | 'vortex') => Fn(([at]: [V3]): V4 => {
      const p = (half ? vec3(at.x, abs(at.y), at.z) : at).toVar();
      const out = vec4(0).toVar();
      const spacing = float(outer.h).toVar();
      const read = (k: number) => () => {
        const g = grids[k];
        out.assign(texture3D(g[what] as unknown as THREE.Data3DTexture, p.sub(vec3(g.from.x, g.from.y, g.from.z)).div(vec3(g.size.x, g.size.y, g.size.z)), 0));
        spacing.assign(g.h);
      };
      const inside = (k: number) => {
        const g = grids[k];
        const lo = vec3(g.from.x + g.h, half ? -1 : g.from.y + g.h, g.from.z + g.h);
        const hi = vec3(g.to.x - g.h, g.to.y - g.h, g.to.z - g.h);
        return p.greaterThan(lo).all().and(p.lessThan(hi).all());
      };
      let chain = If(inside(grids.length - 1), read(grids.length - 1));
      for (let k = grids.length - 2; k > 0; k--) chain = chain.ElseIf(inside(k), read(k));
      chain.Else(read(0));
      return what === 'vortex' ? vec4(out.x, spacing, 0, 0) : out;
    });
    const swirl = finest('vortex');
    const wind = finest('velocity');

    const march = Fn((): V4 => {
      const ray = normalize(positionWorld.sub(cameraPosition)).toVar();
      const inv = vec3(1).div(ray);
      const a = vec3(this.low.x, this.low.y, this.low.z).sub(cameraPosition).mul(inv);
      const b = vec3(this.high.x, this.high.y, this.high.z).sub(cameraPosition).mul(inv);
      const near = min(a, b);
      const far = max(a, b);
      const end = min(far.x, min(far.y, far.z)).toVar();
      const t = max(0, max(near.x, max(near.y, near.z))).toVar();
      t.addAssign(interleavedGradientNoise(screenCoordinate.xy).mul(outer.h * 0.7));
      const before = t.toVar();
      const hit = float(0).toVar();
      Loop(700, () => {
        If(t.greaterThan(end), () => { Break(); });
        const s = swirl(cameraPosition.add(ray.mul(t))).toVar();
        If(s.x.greaterThan(this.threshold), () => {
          hit.assign(1);
          Break();
        });
        before.assign(t);
        t.addAssign(s.y.mul(0.7));
      });
      Discard(hit.lessThan(0.5));
      Loop(6, () => {
        const mid = before.add(t).mul(0.5).toVar();
        If(swirl(cameraPosition.add(ray.mul(mid))).x.greaterThan(this.threshold), () => { t.assign(mid); }).Else(() => { before.assign(mid); });
      });
      const p = cameraPosition.add(ray.mul(t)).toVar();
      const e = swirl(p).y.toVar();
      const slope = (d: V3) => swirl(p.add(d.mul(e))).x.sub(swirl(p.sub(d.mul(e))).x);
      const normal = normalize(vec3(slope(vec3(1, 0, 0)), slope(vec3(0, 1, 0)), slope(vec3(0, 0, 1))).add(1e-9)).negate();
      const lit = dot(normal, normalize(vec3(-0.45, -0.5, 1.2))).mul(0.5).add(0.5);
      const rim = smoothstep(0, 0.7, abs(dot(normal, ray)));
      const colour = speedColour(wind(p).xyz.length()).mul(mix(0.35, 1.15, lit)).mul(mix(0.6, 1, rim));
      const clip = cameraProjectionMatrix.mul(cameraViewMatrix.mul(vec4(p, 1))).toVar();
      return vec4(colour, clip.z.div(clip.w));
    });
    const dim = (c: V3): V3 => mix(c, this.back, this.faded);
    const seen = march().toVar();
    const material = new THREE.MeshBasicNodeMaterial({ side: THREE.BackSide });
    material.colorNode = dim(seen.xyz);
    material.depthNode = seen.w;
    const size = this.high.clone().sub(this.low);
    this.vortices = new THREE.Mesh(new THREE.BoxGeometry(size.x, size.y, size.z), material);
    this.vortices.position.copy(this.low).add(this.high).multiplyScalar(0.5);

    // the tunnel fills in the right half only, the left one is its mirror image
    const flow = (p: V3): V3 => {
      const v = wind(p).xyz;
      return half ? v.mul(vec3(1, p.y.lessThan(0).select(-1, 1), 1)) : v;
    };
    const fine = grids[grids.length - 1];
    const start = fine.from.x + 2 * fine.h;
    const stride = (this.near.max.x - start) / POINTS;
    const path = instancedArray(LINES * POINTS, 'vec4');
    this.march = Fn(() => {
      const seed = mix(this.rake.from, this.rake.to, float(instanceIndex).div(LINES - 1));
      const p = vec3(start, seed.x, seed.y).toVar();
      const first = int(instanceIndex).mul(POINTS).toVar();
      Loop(POINTS, ({ i }) => {
        const v = flow(p).toVar();
        const speed = v.length().toVar();
        path.element(first.add(int(i))).assign(vec4(p, speed));
        // a line that runs into the skin ends there
        If(speed.greaterThan(0.03), () => {
          const mid = flow(p.add(v.div(speed).mul(stride / 2))).toVar();
          p.addAssign(mid.div(max(mid.length(), 0.03)).mul(stride));
        });
      });
    })().compute(LINES);
    const drawn = storage(path.value, 'vec4').toReadOnly().element(vertexIndex);
    const thread = new THREE.LineBasicNodeMaterial();
    thread.positionNode = vec4(drawn).xyz;
    thread.colorNode = dim(speedColour(varying(vec4(drawn).w)));
    const strand = new THREE.BufferGeometry();
    strand.setAttribute('position', new THREE.BufferAttribute(new Float32Array(3 * LINES * POINTS), 3));
    strand.setIndex(new THREE.BufferAttribute(Uint32Array.from({ length: 2 * LINES * (POINTS - 1) }, (_, k) => {
      const pair = k >> 1;
      return Math.floor(pair / (POINTS - 1)) * POINTS + (pair % (POINTS - 1)) + (k & 1);
    }), 1));
    this.lines = new THREE.LineSegments(strand, thread);

    const paint = Fn((): V3 => {
      const v = wind(positionWorld).toVar();
      Discard(vec2(v.xyz.length(), abs(v.w)).lessThan(1e-6).all());
      return mix(speedColour(v.xyz.length()), pressureColour(v.w), this.tone);
    });
    const flat = new THREE.MeshBasicNodeMaterial({ side: THREE.DoubleSide });
    flat.colorNode = dim(paint());
    this.slice = new THREE.Mesh(new THREE.BufferGeometry(), flat);

    const edge: number[] = [];
    for (const g of grids) {
      const box = new THREE.Box3(g.from.clone().setY(half ? -g.to.y : g.from.y), g.to);
      const mid = box.getCenter(new THREE.Vector3());
      const s = box.getSize(new THREE.Vector3());
      const edges = new THREE.EdgesGeometry(new THREE.BoxGeometry(s.x, s.y, s.z)).translate(mid.x, mid.y, mid.z);
      edge.push(...edges.getAttribute('position').array);
    }
    this.boxes = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicNodeMaterial());
    fill(this.boxes, { position: new Float32Array(edge) });
    for (const o of [this.vortices, this.slice, this.boxes, this.lines]) o.frustumCulled = false;
    this.group.add(this.vortices, this.slice, this.boxes, this.lines);
  }

  fade(amount: number, back: string) {
    this.faded.value = amount;
    this.back.value.set(back);
  }

  trace(renderer: THREE.WebGPURenderer, rake: Rake) {
    this.rake.from.value.set(...rake.from);
    this.rake.to.value.set(...rake.to);
    renderer.compute(this.march);
  }

  show(look: { vortices: boolean; boxes: boolean; streams: boolean; line: string; slice: { axis: Axis; at: number } | null }) {
    this.vortices.visible = look.vortices;
    if (look.slice) {
      const { min: low, max: high } = this.near;
      const k = 'xyz'.indexOf(look.slice.axis);
      const [i, j] = [(k + 1) % 3, (k + 2) % 3];
      const corner = (u: THREE.Vector3, v: THREE.Vector3) => {
        const p = new THREE.Vector3().setComponent(k, look.slice!.at).setComponent(i, u.getComponent(i)).setComponent(j, v.getComponent(j));
        return [p.x, p.y, p.z];
      };
      fill(this.slice, { position: new Float32Array([corner(low, low), corner(high, low), corner(high, high), corner(low, high)].flat()) }, new Uint32Array([0, 1, 2, 0, 2, 3]));
    }
    this.slice.visible = !!look.slice;
    this.boxes.visible = look.boxes;
    this.lines.visible = look.streams;
    (this.boxes.material as THREE.LineBasicNodeMaterial).color.set(look.line);
  }

  dispose() {
    this.march.dispose();
    for (const o of [this.vortices, this.slice, this.boxes, this.lines]) {
      o.geometry.dispose();
      (o.material as THREE.Material).dispose();
    }
    for (const t of this.textures) t.dispose();
  }
}
