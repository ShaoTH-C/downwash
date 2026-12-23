import type { PlanePoint } from '../engine/calls';

export interface Best {
  speed: number;
  glide: number;
  sink: number;
}

export const STALLED = 0.1;

export const sinkOf = (p: PlanePoint) => (p.speed * p.CD) / p.CL;

export function flown(points: PlanePoint[]): PlanePoint[] {
  return points.filter((p) => p.ok && !p.note && p.CL > 0 && p.CD > 0 && p.stalled <= STALLED).sort((a, b) => a.alpha - b.alpha);
}

// top of the parabola through the best point and its neighbours; none when the best is at an end of the sweep
function peak(points: PlanePoint[], y: (p: PlanePoint) => number): [x: number, y: number] | undefined {
  if (points.length < 3) return undefined;
  const i = points.reduce((a, p, k) => (y(p) > y(points[a]) ? k : a), 0);
  if (i === 0 || i === points.length - 1) return undefined;
  const [a, b, c] = [points[i - 1], points[i], points[i + 1]];
  const [u, w] = [a.speed - b.speed, c.speed - b.speed];
  const [p, q] = [y(a) - y(b), y(c) - y(b)];
  const det = u * w * (u - w);
  const k2 = (p * w - q * u) / det;
  const k1 = (q * u * u - p * w * w) / det;
  if (!(k2 < 0)) return [b.speed, y(b)];
  const x = -k1 / (2 * k2);
  return [b.speed + x, y(b) + (k1 * x) / 2];
}

export function bestOf(points: PlanePoint[]): { glide?: Best; sink?: Best } {
  const glide = peak(points, (p) => p.CL / p.CD);
  const slow = peak(points, (p) => -sinkOf(p));
  return {
    glide: glide && { speed: glide[0], glide: glide[1], sink: glide[0] / glide[1] },
    sink: slow && { speed: slow[0], glide: -slow[0] / slow[1], sink: -slow[1] },
  };
}
