import type { Mesh } from '../src/voxel.ts';

export function mesh(points: number[][], faces: number[][]): Mesh {
  const positions = new Float32Array(points.flat()), indices = new Uint32Array(faces.flat()), normals = new Float32Array(positions.length);
  for (const [a, b, c] of faces) {
    const [p, q, r] = [points[a], points[b], points[c]], u = q.map((v, i) => v - p[i]), w = r.map((v, i) => v - p[i]);
    const n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    for (const k of [a, b, c]) for (let i = 0; i < 3; i++) normals[3 * k + i] += n[i];
  }
  for (let i = 0; i < normals.length; i += 3) {
    const l = Math.hypot(normals[i], normals[i + 1], normals[i + 2]) || 1;
    for (let k = 0; k < 3; k++) normals[i + k] /= l;
  }
  return { positions, normals, indices };
}

// a prism over a polygon that runs counter-clockwise seen from +axis, polygon in the two other axes in cyclic order
export function prism(outline: number[][], from: number, to: number, place: (a: number, b: number, h: number) => number[]) {
  const n = outline.length, points = [...outline.map(([a, b]) => place(a, b, from)), ...outline.map(([a, b]) => place(a, b, to))], faces: number[][] = [];
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; faces.push([i, j, n + j], [i, n + j, n + i]); }
  for (let i = 1; i < n - 1; i++) faces.push([0, i + 1, i], [n, n + i, n + i + 1]);
  return mesh(points, faces);
}

export function sphere(at: number[], radius: number, rings = 96) {
  const points: number[][] = [], faces: number[][] = [], around = 2 * rings;
  for (let i = 0; i <= rings; i++) for (let j = 0; j < around; j++) {
    const a = (Math.PI * i) / rings, b = (2 * Math.PI * j) / around;
    points.push([at[0] + radius * Math.sin(a) * Math.cos(b), at[1] + radius * Math.sin(a) * Math.sin(b), at[2] + radius * Math.cos(a)]);
  }
  for (let i = 0; i < rings; i++) for (let j = 0; j < around; j++) {
    const a = i * around + j, b = i * around + ((j + 1) % around);
    if (i > 0) faces.push([a, a + around, b]);
    if (i < rings - 1) faces.push([b, a + around, b + around]);
  }
  return mesh(points, faces);
}

const naca = (t: number, x: number) => 5 * t * (0.2969 * Math.sqrt(x) - 0.126 * x - 0.3516 * x * x + 0.2843 * x ** 3 - 0.1036 * x ** 4);

export function wing(chord: number, span: number, thickness = 0.12, n = 50) {
  const outline: number[][] = [];
  for (let i = 0; i <= n; i++) { const x = 0.5 * (1 + Math.cos((Math.PI * i) / n)); outline.push([chord * x, chord * naca(thickness, x)]); }
  for (let i = 1; i < n; i++) { const x = 0.5 * (1 - Math.cos((Math.PI * i) / n)); outline.push([chord * x, -chord * naca(thickness, x)]); }
  return prism(outline, span / 2, -span / 2, (a, b, h) => [a, h, b]);
}

export function box(lo: number[], hi: number[]) {
  return prism([[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]], lo[2], hi[2], (a, b, h) => [a, b, h]);
}
