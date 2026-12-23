// pairs of opposite directions sit next to each other: 1 and 2, 3 and 4, ...
export const C: readonly (readonly [number, number, number])[] = [
  [0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1],
  [1, 1, 0], [-1, -1, 0], [1, 0, 1], [-1, 0, -1], [0, 1, 1], [0, -1, -1],
  [1, -1, 0], [-1, 1, 0], [1, 0, -1], [-1, 0, 1], [0, 1, -1], [0, -1, 1],
];
export const W = C.map(([x, y, z]) => [1 / 3, 1 / 18, 1 / 36][Math.abs(x) + Math.abs(y) + Math.abs(z)]);
export const opposite = (i: number) => (i === 0 ? 0 : ((i - 1) ^ 1) + 1);

const find = (x: number, y: number, z: number) => C.findIndex((c) => c[0] === x && c[1] === y && c[2] === z);
export const FLIP = [0, 1, 2].map((axis) =>
  C.map(([x, y, z]) => find(axis === 0 ? 0 - x : x, axis === 1 ? 0 - y : y, axis === 2 ? 0 - z : z)));
