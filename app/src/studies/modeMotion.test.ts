import { expect, test } from 'vitest';
import { modeMotion } from './modeMotion';

const shape = (at: number, re = 1, im = 0) => {
  const s = new Array<number>(16).fill(0);
  s[2 * at] = re;
  s[2 * at + 1] = im;
  return s;
};

test('the largest angle of a mode is drawn as twelve degrees', () => {
  const motion = modeMotion({ re: 0, im: 2, shape: shape(7) }, 12, 2);
  // three periods of pi are played in eight seconds: one period after the start the nose is at its highest again
  const m = motion.at((Math.PI * 8) / (3 * Math.PI));
  expect((m.pitch * 180) / Math.PI).toBeCloseTo(12);
  expect(m.roll).toBeCloseTo(0);
  expect(motion.at(0).pitch).toBe(0);
});

test('a pitch oscillation at constant speed climbs a quarter period after the nose is up', () => {
  const motion = modeMotion({ re: 0, im: 2, shape: shape(7) }, 12, 2);
  const quarter = Math.PI / 4;
  expect(motion.at(0).way[2]).toBeCloseTo(0);
  expect(motion.at(quarter).way[2]).toBeGreaterThan(0.1);
  expect(Math.abs(motion.at(quarter).way[2])).toBeLessThanOrEqual(0.14 + 1e-9);
});

test('a speed ratio of the shape is a speed: a sideways drift of a tenth of the flight speed', () => {
  const s = shape(1, 0.1);
  s[12] = 1;
  const motion = modeMotion({ re: -1, im: 0, shape: s }, 10, 100);
  const m = motion.at(0.3);
  const left = Math.exp(-0.3);
  expect((m.roll * 180) / Math.PI).toBeCloseTo(12 * left);
  expect(m.way[1]).toBeCloseTo(-(0.1 * 10 * 12 * Math.PI * left) / 180);
});

test('a real root decays without turning back', () => {
  const motion = modeMotion({ re: -2, im: 0, shape: shape(6) }, 12, 2);
  const [a, b, c] = [0.4, 0.8, 1.2].map((t) => motion.at(t).roll);
  expect(a).toBeGreaterThan(b);
  expect(b).toBeGreaterThan(c);
  expect(c).toBeGreaterThan(0);
});

test('a slow root is played faster and a fast one in slow motion', () => {
  expect(modeMotion({ re: -0.02, im: 0, shape: shape(6) }, 12, 2).length).toBeCloseTo(8);
  expect(modeMotion({ re: -1, im: 6, shape: shape(7) }, 12, 2).length).toBeCloseTo(Math.PI);
  const roll = modeMotion({ re: -30, im: 0, shape: shape(6) }, 12, 2);
  expect(roll.length).toBeCloseTo(2.5);
  expect(roll.at(1.25).roll / roll.at(0.3).roll).toBeCloseTo(Math.exp((-30 * 0.95 * 3.5) / 30 / 2.5));
});
