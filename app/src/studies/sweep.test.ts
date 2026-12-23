import { expect, test } from 'vitest';
import { between, packed, type Frame } from './sweep';

const frame = (t: number, alpha: number): Frame => ({ t, alpha, height: 0, position: [t, 0, 0], attitude: [0, 0, 0, 1], CL: alpha / 10, CD: 0, Cm: 0 });

test('parts become columns, and every part leaves its wake with the time of its last frame', () => {
  const sheet = { columns: 2, nodes: new Float32Array(12), strength: new Float32Array(1) };
  const s = packed([{ frames: [frame(0, 4), frame(0.1, 5)], wake: [sheet] }, { frames: [], wake: [] }, { frames: [frame(0.2, 6)], wake: [sheet, sheet] }]);
  expect([...s.t].map((v) => +v.toFixed(3))).toEqual([0, 0.1, 0.2]);
  expect([...s.position]).toHaveLength(9);
  expect(s.wakes.map((w) => [+w.t.toFixed(3), w.sheets.length])).toEqual([[0.1, 1], [0.2, 2]]);
});

test('the steady answer follows the angle of every frame on straight lines', () => {
  const steady = between([0, 1, 2.5, 4, 5], [0, 2, 4], [0, 0.2, 0.5]);
  expect([...steady].map((v) => +v.toFixed(4))).toEqual([0, 0.1, 0.275, 0.5, 0.65]);
});
