import { expect, test } from 'vitest';
import { fitRange, niceStep, tickLabel, ticks } from './ticks';

test('steps are 1, 2 or 5 times a power of ten', () => {
  expect(niceStep(1, 5)).toBeCloseTo(0.2);
  expect(niceStep(20, 6)).toBe(5);
  expect(niceStep(0.03, 6)).toBeCloseTo(0.005);
  expect(niceStep(700, 5)).toBe(100);
});

test('major ticks sit on multiples of the step, ends included', () => {
  expect(ticks(-5, 15, 6).major).toEqual([-5, 0, 5, 10, 15]);
  expect(ticks(0, 1, 5).major).toEqual([0, 0.2, 0.4, 0.6, 0.8, 1]);
  expect(ticks(0.012, 0.031, 4).major).toEqual([0.015, 0.02, 0.025, 0.03]);
});

test('minor ticks split a step in five, or in four when it starts with 2', () => {
  expect(ticks(0, 10, 2).minor).toEqual([1, 2, 3, 4, 6, 7, 8, 9]);
  expect(ticks(0, 0.4, 2).minor).toEqual([0.05, 0.1, 0.15, 0.25, 0.3, 0.35]);
});

test('labels carry the digits of the step and a real minus', () => {
  const t = ticks(-0.1, 0.1, 4);
  expect(t.digits).toBe(2);
  expect(tickLabel(-0.05, t.digits)).toBe('\u22120.05');
  expect(tickLabel(-0, 1)).toBe('0.0');
});

test('a fitted range holds the data and ends on a minor tick', () => {
  const [lo, hi] = fitRange(-0.52, 1.38, 6);
  expect(lo).toBeLessThanOrEqual(-0.52);
  expect(hi).toBeGreaterThanOrEqual(1.38);
  expect(Math.abs(lo / 0.1 - Math.round(lo / 0.1))).toBeLessThan(1e-9);
  expect(fitRange(3, 3)).toEqual([2.7, 3.3]);
  expect(fitRange(Infinity, -Infinity)).toEqual([0, 1]);
});

test('an empty range has no ticks', () => {
  expect(ticks(1, 1).major).toEqual([]);
});
