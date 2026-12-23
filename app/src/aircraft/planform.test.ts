import { expect, test } from 'vitest';
import glider from '../../../crates/model/fixtures/glider.json';
import type { Project } from '../model/types';
import { addStation, planform, setTaper, setters, type Planform, type Wing } from './planform';

const surfaces = (glider as unknown as Project).aircraft[0].surfaces;
const wing = surfaces[0];
const numbers: Record<keyof Planform, number> = { span: 2.7, chord: 0.31, taper: 0.8, sweep: 24, dihedral: -3, twist: -4.5 };
const names = Object.keys(numbers) as (keyof Planform)[];

function worst(a: Wing, b: Wing) {
  const flat = (w: Wing) => [...w.stations.flatMap((s) => [s.y, s.chord, s.offset, s.dihedral, s.twist]), ...w.controls.flatMap((c) => [c.from, c.to])];
  const y = flat(b);
  return Math.max(...flat(a).map((v, i) => Math.abs(v - y[i])));
}

test.each(names)('%s arrives and comes back', (name) => {
  for (const s of surfaces) {
    const moved = setters[name](s, numbers[name]);
    expect(planform(moved)[name]).toBeCloseTo(numbers[name], 12);
    expect(worst(setters[name](moved, planform(s)[name]), s)).toBeLessThan(1e-12);
  }
});

test('span carries the controls along', () => {
  const w = setters.span(wing, 4);
  expect(w.controls[0].from).toBeCloseTo(1.2, 12);
  expect(w.controls[0].to).toBeCloseTo(1.9, 12);
});

test('taper leaves the sweep alone, and a rectangular wing can be tapered', () => {
  const flat = setTaper(wing, 1);
  expect(planform(flat).sweep).toBeCloseTo(planform(wing).sweep, 10);
  expect(flat.stations.map((s) => s.chord)).toEqual([0.2, 0.2, 0.2]);
  expect(setTaper(flat, 0.5).stations[1].chord).toBeCloseTo(0.14, 12);
});

test('new stations', () => {
  expect(addStation(wing.stations, 0).map((s) => s.y)).toEqual([0, 0.3, 0.6, 1]);
  expect(addStation(wing.stations, 2)[3].y).toBeCloseTo(1.4, 12);
});
