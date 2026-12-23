import type { FlightFrame } from '../engine/calls';

const NAMES = ['t', 'alpha', 'pitch', 'beta', 'speed', 'height', 'load', 'stalled', 'CL', 'CD'] as const;
type Name = (typeof NAMES)[number];

// a flight as columns: one array per quantity, position xyz and attitude xyzw interleaved
export interface Track extends Record<Name, Float32Array> {
  position: Float32Array;
  attitude: Float32Array;
  controls: Float32Array[];
}

// the nose points along -x of the geometry axes
export function pitchOf([x, y, z, w]: readonly number[]): number {
  return (Math.asin(Math.min(1, Math.max(-1, 2 * (w * y - x * z)))) * 180) / Math.PI;
}

export function packed(frames: (FlightFrame & { stalled?: number })[]): Track {
  const column = (value: (f: FlightFrame & { stalled?: number }) => number) => Float32Array.from(frames, value);
  return {
    t: column((f) => f.t),
    alpha: column((f) => f.alpha),
    pitch: column((f) => pitchOf(f.attitude)),
    beta: column((f) => f.beta),
    speed: column((f) => Math.hypot(...f.velocity)),
    height: column((f) => f.position[2]),
    load: column((f) => f.load),
    stalled: column((f) => f.stalled ?? 0),
    CL: column((f) => f.CL),
    CD: column((f) => f.CD),
    position: Float32Array.from(frames.flatMap((f) => f.position)),
    attitude: Float32Array.from(frames.flatMap((f) => f.attitude)),
    controls: (frames[0]?.controls ?? []).map((_, i) => column((f) => f.controls[i])),
  };
}

function concat(list: Float32Array[]): Float32Array {
  const out = new Float32Array(list.reduce((n, a) => n + a.length, 0));
  let at = 0;
  for (const a of list) {
    out.set(a, at);
    at += a.length;
  }
  return out;
}

export function joined(tracks: Track[]): Track {
  const of = (pick: (t: Track) => Float32Array) => concat(tracks.map(pick));
  const columns = Object.fromEntries(NAMES.map((n) => [n, of((t) => t[n])])) as Record<Name, Float32Array>;
  return {
    ...columns,
    position: of((t) => t.position),
    attitude: of((t) => t.attitude),
    controls: (tracks[0]?.controls ?? []).map((_, i) => of((t) => t.controls[i])),
  };
}
