import { attach, cut, mix } from './voxel.ts';
import type { Mesh } from './voxel.ts';
import type { Triple } from './lattice.ts';

export interface Job { parts: Mesh[]; origin: Triple; spacing: number; size: Triple; half: boolean; layer: number }

self.onmessage = ({ data }: MessageEvent<Job>) => {
  const { parts, origin, spacing, size, half, layer } = data;
  const c = cut(parts, origin, spacing, size);
  c.weights = attach(parts, origin, spacing, size, c.watch, half);
  if (layer) mix(c, size, layer);
  self.postMessage(c, { transfer: [c.solid.buffer, c.cell.buffer, c.what.buffer, c.watch.buffer, c.wall.buffer, c.weights.index.buffer, c.weights.weight.buffer] });
};
