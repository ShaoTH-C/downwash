import { createTunnel, type Check, type Coefficients, type Grid, type Tunnel, type TunnelSpec } from 'tunnel';
import * as THREE from 'three/webgpu';
import type { PlanePart, PlaneShape } from '../../engine/calls';
import { EngineError } from '../../engine/client';
import { call, hash, result, type Io, type Task } from '../../model/results';
import { aircraftOf, foilOf } from '../../model/store';
import type { Aircraft, Project, Study } from '../../model/types';
import { createStore } from '../../ui/store';
import { getGpu } from '../../view/gpu';
import { turn } from '../../view/plane';
import { foilsOf } from '../tasks';

export type TunnelStudy = Extract<Study, { kind: 'tunnel' }>;

export interface Sample {
  t: number[];
  CL: number[];
  CD: number[];
  Cm: number[];
  mean: Coefficients;
  checks: Check[];
  cells: number;
  rate: number;
  bytes: number;
  chord: number;
}

export interface Flow {
  study: string;
  key: string;
  levels: Grid[];
  parts: PlanePart[];
  half: boolean;
  slab: boolean;
  running: boolean;
}

// what the 3D view draws: the textures of the running tunnel, copies of them once it has ended
export const flow = createStore<Flow | null>(null);
export const beat = createStore(0);
export const pressure = createStore<Float32Array | null>(null);

const CELLS = [2e6, 6e6, 14e6];
const LENGTH = 30; // mean chords
const asked = Number(new URLSearchParams(location.search).get('cells')) || 0;

let kept: Grid[] = [];

function drop() {
  flow.set(null);
  pressure.set(null);
  for (const g of kept) {
    g.velocity.destroy();
    g.vortex.destroy();
  }
  kept = [];
}

function copies(device: GPUDevice, levels: Grid[]): Grid[] {
  const e = device.createCommandEncoder();
  const copy = (from: GPUTexture) => {
    const size = [from.width, from.height, from.depthOrArrayLayers];
    const to = device.createTexture({ size, dimension: '3d', format: from.format, usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
    e.copyTextureToTexture({ texture: from }, { texture: to }, size);
    return to;
  };
  const out = levels.map((g) => ({ ...g, velocity: copy(g.velocity), vortex: copy(g.vortex) }));
  device.queue.submit([e.finish()]);
  return out;
}

// the parts as they fly: controls turned by their deflection
function flying(shape: PlaneShape, aircraft: Aircraft): PlanePart[] {
  return shape.parts.map((part) => {
    if (part.kind !== 'control') return part;
    const m = turn(part, aircraft);
    const positions = part.positions.slice();
    const normals = part.normals.slice();
    new THREE.BufferAttribute(positions, 3).applyMatrix4(m);
    new THREE.BufferAttribute(normals, 3).transformDirection(m);
    return { ...part, positions, normals };
  });
}

// a straight wing of one section: two chords from tip to tip for the tunnel, a piece in front of the slice for the eye
function plank(id: string, chord: number, mirrored: boolean): Aircraft {
  const width = mirrored ? chord : 0.6 * chord;
  const stations = [0, width].map((y) => ({ y, chord, offset: 0, dihedral: 0, twist: 0, foil: id }));
  return {
    id: 'plank', name: '', bodies: [], masses: [],
    surfaces: [{ id: 'plank', name: '', role: 'wing', position: [0, mirrored ? 0 : -width, 0], incidence: 0, mirrored, mass: 0, controls: [], stations }],
  };
}

export function plankShape(project: Project, id: string, chord: number, detail: number) {
  const aircraft = plank(id, chord, false);
  return call('plane.shape', { aircraft, foils: foilsOf(project, aircraft), detail }, { slot: 'tunnel.plank' });
}

// for every vertex the one of the middle of the other mesh next to it
function middle(shown: PlanePart[], parts: PlanePart[]) {
  const all = parts.flatMap((p) => [...p.positions]);
  const near = Array.from({ length: all.length / 3 }, (_, i) => i);
  const least = near.reduce((m, i) => Math.min(m, Math.abs(all[3 * i + 1])), Infinity);
  const row = near.filter((i) => Math.abs(all[3 * i + 1]) < least + 1e-6);
  return shown.flatMap((p) => Array.from({ length: p.positions.length / 3 }, (_, v) => {
    const far = (i: number) => Math.hypot(all[3 * i] - p.positions[3 * v], all[3 * i + 2] - p.positions[3 * v + 2]);
    return row.reduce((a, b) => (far(b) < far(a) ? b : a));
  }));
}

export function symmetric(aircraft: Aircraft) {
  return aircraft.bodies.every((b) => b.position[1] === 0) && aircraft.surfaces.every((s) => {
    if (s.mirrored) return s.controls.every((c) => c.role !== 'aileron' || c.deflection === 0);
    return s.position[1] === 0 && s.stations.every((p) => p.dihedral === 90) && s.controls.every((c) => c.deflection === 0);
  });
}

function volume(g: Grid) {
  return g.size[0] * g.size[1] * g.size[2];
}

function sizeOf(tunnel: Tunnel) {
  const cells = tunnel.levels.reduce((n, g) => n + volume(g), 0);
  const texel = (g: Grid) => 8 + (g.vortex.format === 'r16float' ? 2 : 8);
  // two sets of 19 populations
  return { cells, bytes: (cells * 2 * 19 * tunnel.bits) / 8 + tunnel.levels.reduce((n, g) => n + volume(g) * texel(g), 0) };
}

async function drive(tunnel: Tunnel, study: TunnelStudy, chord: number, like: number[] | null, io: Io<Sample>): Promise<Sample> {
  const all: Sample = {
    t: [], CL: [], CD: [], Cm: [], mean: { CL: 0, CD: 0, CY: 0, Cl: 0, Cm: 0, Cn: 0 }, checks: [], ...sizeOf(tunnel), rate: 0, chord,
  };
  const end = (LENGTH * chord) / study.speed;
  const finest = tunnel.levels.length - 1;
  // updates in one step of the finest grid
  const work = tunnel.levels.reduce((n, g, i) => n + volume(g) * 2 ** (i - finest), 0);
  let steps = 0;
  let drawn = 0;
  let told = 0;
  let from = 0;
  while (tunnel.t < end && !io.signal.aborted) {
    const r = await tunnel.advance(15);
    const now = performance.now();
    // the first calls measure the card and wait for the shaders
    if (!from && tunnel.t > 0.02 * end) from = now;
    else if (from) steps += r.steps;
    if (now - drawn > 33) {
      drawn = now;
      tunnel.sample();
      beat.set((n) => n + 1);
    }
    if (now - told > 300 || tunnel.t >= end) {
      told = now;
      const f = await tunnel.forces();
      const part: Sample = { ...all, t: [...f.t], CL: [], CD: [], Cm: [], mean: f.mean, checks: await tunnel.checks(), rate: from && now > from ? (1000 * steps * work) / (now - from) : 0 };
      for (let i = 0; i < f.t.length; i++) {
        part.CL.push(f.coefficients[6 * i]);
        part.CD.push(f.coefficients[6 * i + 1]);
        part.Cm.push(f.coefficients[6 * i + 4]);
      }
      if (!Number.isFinite(f.mean.CL)) throw new EngineError('diverged');
      for (const k of ['t', 'CL', 'CD', 'Cm'] as const) for (const v of part[k]) all[k].push(v);
      Object.assign(all, { mean: part.mean, checks: part.checks, rate: part.rate });
      const cp = await tunnel.surface();
      pressure.set(like ? Float32Array.from(like, (i) => cp[i]) : cp);
      io.part(part);
      io.progress(tunnel.t, end);
    }
  }
  tunnel.sample();
  return all;
}

export function tunnelTask(project: Project, study: TunnelStudy): Task<Sample, Sample> | null {
  const { subject } = study;
  const slab = subject.kind === 'section';
  const aircraft = !slab ? aircraftOf(project, subject.id) : foilOf(project, subject.id) && plank(subject.id, subject.chord, true);
  if (!aircraft) return null;
  const foils = foilsOf(project, aircraft);
  const cells = asked || CELLS[study.quality - 1] || CELLS[0];
  const key = hash(['tunnel', { ...aircraft, name: '' }, foils, { ...study, name: '' }, cells]);
  return {
    key,
    slot: `tunnel.${study.id}`,
    label: study.name,
    async run(io) {
      const gpu = await getGpu();
      if (!gpu) throw new EngineError('noGpu');
      const shape = await result(call('plane.shape', { aircraft, foils, detail: 2 }), io.signal);
      drop();
      const parts = flying(shape, aircraft);
      const shown = slab ? (await result(plankShape(project, subject.id, subject.chord, 2), io.signal)).parts : parts;
      const half = !slab && study.half && study.beta === 0 && symmetric(aircraft);
      const spec: TunnelSpec & { slab?: boolean } = {
        parts, speed: study.speed, viscosity: study.air.viscosity, density: study.air.density, alpha: study.alpha, beta: slab ? 0 : study.beta,
        reference: { area: shape.area, span: shape.span, mac: shape.mac, at: shape.macAt }, cells, half, slab,
      };
      const tunnel = await createTunnel(gpu.device, spec);
      let ended = false;
      try {
        if (io.signal.aborted) throw new EngineError('aborted');
        tunnel.sample();
        flow.set({ study: study.id, key, levels: tunnel.levels, parts: shown, half, slab, running: true });
        const out = await drive(tunnel, study, shape.mac, slab ? middle(shown, parts) : null, io);
        ended = true;
        return out;
      } finally {
        if (ended) {
          kept = copies(gpu.device, tunnel.levels);
          flow.set({ study: study.id, key, levels: kept, parts: shown, half, slab, running: false });
        } else {
          flow.set(null);
        }
        // a frame that still reads the textures may be on its way
        void gpu.device.queue.onSubmittedWorkDone().then(() => requestAnimationFrame(() => tunnel.dispose()));
      }
    },
  };
}
