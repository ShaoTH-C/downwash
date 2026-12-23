import { describe, expect, it } from 'vitest';
import type { Pts } from '../engine/calls';
import type { Foil, FoilEdit } from '../model/types';
import { bump } from './bump';
import { atLeast, clipDrag, polarSeries } from './curves';
import { insertEdit, lastEdit, looksLikeSection, newEdit, reaches, touch, withoutFlaps } from './edits';
import { hingeAt, lineAt, sidesAt, trailing, turn, turned } from './geometry';
import { anglesOf, parseReynolds } from './parse';

const diamond: Pts = [[1, 0.01], [0.5, 0.1], [0, 0], [0.5, -0.06], [1, -0.01]];
const foil = (edits: FoilEdit[] = [], id = 'a'): Foil => ({ id, name: id, base: { kind: 'naca', code: '0012' }, edits });

describe('bump', () => {
  const x = [1, 0.6, 0.5, 0.4, 0.02, 0, 0.02, 0.4, 0.5, 0.6, 1];
  const flat = x.map(() => 0);
  it('stays on the side that was pressed', () => {
    const out = bump(x, flat, 2, -0.3);
    expect(out[2]).toBeCloseTo(-0.3);
    expect(Math.abs(out[1])).toBeLessThan(0.01);
    expect(Math.abs(out[8])).toBeLessThan(1e-9);
    expect(out[10]).toBeCloseTo(0);
  });
  it('goes around the nose without a step', () => {
    const out = bump(x, flat, 4, 1);
    expect(out[5]).toBeGreaterThan(out[6]);
    expect(out[6]).toBeGreaterThan(0.4);
  });
});

describe('geometry', () => {
  it('finds both sides, the hinge and the trailing edge', () => {
    expect(sidesAt(diamond, 0.25)).toEqual([0.05, -0.03]);
    expect(hingeAt(diamond, 0.5, 0.5)[1]).toBeCloseTo(0.02);
    expect(trailing(diamond)).toEqual({ mid: [1, 0], gap: 0.02 });
  });
  it('reads a line in either direction', () => {
    const line: Pts = [[0, 0], [0.4, 0.02], [1, 0]];
    expect(lineAt(line, 0.2)).toBeCloseTo(0.01);
    expect(lineAt([...line].reverse(), 0.2)).toBeCloseTo(0.01);
  });
  it('turns the trailing edge down for a positive angle and measures it back', () => {
    const p = turn([1, 0], [0.75, 0], 10);
    expect(p[1]).toBeLessThan(0);
    expect(turned([1, 0], p, [0.75, 0])).toBeCloseTo(10);
  });
});

describe('edits', () => {
  it('puts a new thickness ahead of a flap and keeps a second drag in the same edit', () => {
    const f = foil([newEdit('flap')]);
    for (const max of [0.1, 0.11]) touch(f, 'thickness', newEdit('thickness'), (e) => void (e.max = max));
    expect(f.edits.map((e) => e.op)).toEqual(['thickness', 'flap']);
    expect(lastEdit(f.edits, 'thickness')?.max).toBe(0.11);
    expect(withoutFlaps(f).edits).toHaveLength(1);
  });
  it('starts from what is measured', () => {
    const m = { thickness: [0.12004, 0.3], camberMax: [0.02, 0.4], gap: 0.00252 } as const;
    expect(newEdit('thickness', { ...m, thickness: [...m.thickness], camberMax: [...m.camberMax] })).toEqual({ op: 'thickness', max: 0.12 });
    const list: FoilEdit[] = [];
    insertEdit(list, newEdit('camber', { thickness: [0.09, 0.3], camberMax: [0, 0], gap: 0 }));
    expect(list).toEqual([{ op: 'camber', max: 0.02, at: 0.4 }]);
  });
  it('sees a blend that leads back', () => {
    const foils: Foil[] = [foil(), { ...foil([], 'b'), base: { kind: 'blend', a: 'a', b: 'a', t: 0.5 } }, foil([], 'c')];
    expect(reaches(foils, 'b', 'a')).toBe(true);
    expect(reaches(foils, 'c', 'a')).toBe(false);
  });
  it('tells coordinates from other text', () => {
    expect(looksLikeSection('E387\n1 0\n.5 .1\n0 0\n.5 -.05\n1.0e0 0.0')).toBe(true);
    expect(looksLikeSection('a note\nwith 2 numbers 3\n')).toBe(false);
  });
});

describe('study', () => {
  it('reads Reynolds numbers as they are typed', () => {
    expect(parseReynolds('100 000, 200\u2009000, 4e5')).toEqual([100000, 200000, 400000]);
    expect(parseReynolds('200k 100000 1.2M')).toEqual([100000, 200000, 1200000]);
    expect(parseReynolds('150 000')).toEqual([150000]);
    expect(parseReynolds('200 000；100 000')).toEqual([100000, 200000]);
    expect(parseReynolds('abc')).toBeNull();
    expect(parseReynolds('')).toBeNull();
  });
  it('lists the angles with both ends', () => {
    expect(anglesOf({ from: -5, to: 15, step: 0.5 })).toHaveLength(41);
    expect(anglesOf({ from: 0, to: 0.3, step: 0.1 })).toEqual([0, 0.1, 0.2, 0.3]);
  });
});

describe('curves', () => {
  const at = (alpha: number, cd: number, ok = true) => ({ alpha, cl: alpha / 10, cd, cdp: 0, cm: 0, xtr: [0.5, 1] as [number, number], ok });
  it('sorts, breaks at a failed point and clips the drag of the stall', () => {
    const c = { name: 'Re', color: 0, stale: false, solved: [at(2, 0.01), at(0, 0.01), at(1, 0.01, false), at(3, 0.3)] };
    const s = polarSeries([c], ['u', 'l']).lift[0];
    expect(s.x).toEqual([0, 1, 2, 3]);
    expect(s.y).toEqual([0, NaN, 0.2, 0.3]);
    expect(clipDrag([c])).toBeCloseTo(0.05);
  });
});

it('axis of a flat curve does not zoom into noise', () => {
  const line = (y: number[]) => [{ name: '', color: 0, x: y.map((_, i) => i), y }];
  const flat = atLeast(line([-0.0501, -0.0499, NaN]), 0.1);
  expect(flat.min).toBeCloseTo(-0.105);
  expect(flat.max).toBeCloseTo(0.005);
  expect(atLeast(line([-0.1, 0.2]), 0.1)).toEqual({});
  expect(atLeast([], 0.1)).toEqual({});
});
