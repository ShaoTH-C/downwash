import type { Pts } from '../engine/calls';

export type P2 = [number, number];

function crossing(points: Pts, x: number, from: number, to: number): number {
  const step = from < to ? 1 : -1;
  for (let i = from; i !== to; i += step) {
    const [a, b] = [points[i], points[i + step]];
    if ((a[0] - x) * (b[0] - x) <= 0) return a[0] === b[0] ? a[1] : a[1] + ((x - a[0]) / (b[0] - a[0])) * (b[1] - a[1]);
  }
  return points[from][1];
}

export function sidesAt(points: Pts, x: number): [upper: number, lower: number] {
  let nose = 0;
  points.forEach((p, i) => {
    if (p[0] < points[nose][0]) nose = i;
  });
  return [crossing(points, x, 0, nose), crossing(points, x, points.length - 1, nose)];
}

export function lineAt(line: Pts, x: number): number {
  return line.length < 2 ? 0 : crossing(line, x, line[0][0] > line[line.length - 1][0] ? 0 : line.length - 1, line[0][0] > line[line.length - 1][0] ? line.length - 1 : 0);
}

// trailing edge down is positive, as for a flap
export function turn(p: P2, about: P2, degrees: number): P2 {
  const a = (-degrees * Math.PI) / 180;
  const [dx, dy] = [p[0] - about[0], p[1] - about[1]];
  return [about[0] + dx * Math.cos(a) - dy * Math.sin(a), about[1] + dx * Math.sin(a) + dy * Math.cos(a)];
}

export function turned(from: P2, to: P2, about: P2): number {
  const a = Math.atan2(from[1] - about[1], from[0] - about[0]) - Math.atan2(to[1] - about[1], to[0] - about[0]);
  return (Math.atan2(Math.sin(a), Math.cos(a)) * 180) / Math.PI;
}

export function hingeAt(points: Pts, x: number, y: number): P2 {
  const [up, low] = sidesAt(points, x);
  return [x, low + y * (up - low)];
}

export function trailing(points: Pts): { mid: P2; gap: number } {
  const [a, b] = [points[0], points[points.length - 1]];
  return { mid: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], gap: Math.hypot(a[0] - b[0], a[1] - b[1]) };
}
