import type { Vec3 } from '../model/types';

export interface Frame {
  t: number;
  alpha: number;
  height: number;
  position: Vec3;
  attitude: [number, number, number, number];
  CL: number;
  CD: number;
  Cm: number;
}

export interface Sheet {
  columns: number;
  nodes: Float32Array;
  strength: Float32Array;
}

export interface Part {
  frames: Frame[];
  wake: Sheet[];
}

export interface Sweep {
  t: Float32Array;
  alpha: Float32Array;
  CL: Float32Array;
  Cm: Float32Array;
  position: Float32Array;
  attitude: Float32Array;
  wakes: { t: number; sheets: Sheet[] }[];
}

export interface SweepAnswer {
  sweep: Sweep;
  // the steady lattice at the same angles, in step with sweep.t
  steady: { CL: Float32Array; Cm: Float32Array } | null;
}

export function packed(parts: Part[]): Sweep {
  const frames = parts.flatMap((p) => p.frames);
  const column = (value: (f: Frame) => number) => Float32Array.from(frames, value);
  return {
    t: column((f) => f.t),
    alpha: column((f) => f.alpha),
    CL: column((f) => f.CL),
    Cm: column((f) => f.Cm),
    position: Float32Array.from(frames.flatMap((f) => f.position)),
    attitude: Float32Array.from(frames.flatMap((f) => f.attitude)),
    wakes: parts.filter((p) => p.frames.length).map((p) => ({ t: p.frames[p.frames.length - 1].t, sheets: p.wake })),
  };
}

// straight line through steady answers, at the angle of every frame
export function between(alpha: ArrayLike<number>, at: number[], value: number[]): Float32Array {
  return Float32Array.from(alpha, (a) => {
    let k = 1;
    while (k < at.length - 1 && at[k] < a) k++;
    const f = (a - at[k - 1]) / (at[k] - at[k - 1] || 1);
    return value[k - 1] + f * (value[k] - value[k - 1]);
  });
}
