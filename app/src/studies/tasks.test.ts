import { expect, test } from 'vitest';
import type { Foil, Project } from '../model/types';
import { foilDeps, foilsOf, pairs, polarTask, shapeTask } from './tasks';

const foil = (id: string, base: Foil['base'] = { kind: 'naca', code: '0012' }): Foil => ({ id, name: `name of ${id}`, base, edits: [] });

const project: Project = {
  format: 'downwash', version: 1, name: '', studies: [],
  foils: [foil('a'), foil('b'), foil('mix', { kind: 'blend', a: 'a', b: 'deep', t: 0.5 }), foil('deep', { kind: 'blend', a: 'b', b: 'a', t: 0.2 }), foil('spare')],
  aircraft: [{
    id: 'p', name: 'p', bodies: [], masses: [],
    surfaces: [{
      id: 'w', name: 'w', role: 'wing', position: [0, 0, 0], incidence: 0, mirrored: true, controls: [], mass: 0,
      stations: [{ y: 0, chord: 1, offset: 0, dihedral: 0, twist: 0, foil: 'mix' }, { y: 1, chord: 1, offset: 0, dihedral: 0, twist: 0, foil: 'b' }],
    }],
  }],
};

test('xy pairs from a flat array', () => {
  expect(pairs(new Float64Array([1, 0, 0.5, 0.1, 0, 0]))).toEqual([[1, 0], [0.5, 0.1], [0, 0]]);
});

test('a blend brings the sections it is made of, in the order of the project, without names', () => {
  expect(foilDeps(project, ['mix']).map((f) => f.id)).toEqual(['a', 'b', 'mix', 'deep']);
  expect(foilDeps(project, ['mix']).every((f) => f.name === '')).toBe(true);
  expect(foilsOf(project, project.aircraft[0]).map((f) => f.id)).toEqual(['a', 'b', 'mix', 'deep']);
  expect(foilDeps(project, ['spare', 'gone']).map((f) => f.id)).toEqual(['spare']);
});

test('a new name is not a new shape, a new edit is', () => {
  const key = shapeTask(project, project.foils[0]).key;
  expect(shapeTask(project, { ...project.foils[0], name: 'other' }).key).toBe(key);
  expect(shapeTask(project, { ...project.foils[0], edits: [{ op: 'thickness', max: 0.1 }] }).key).not.toBe(key);
  expect(shapeTask(project, project.foils[0], true).key).toBe(key);
});

test('one polar has one key whoever asks, and its label says which', () => {
  const points = pairs(new Float64Array([1, 0, 0, 0, 1, 0]));
  const op = { reynolds: 200000, mach: 0, ncrit: 9, trip: [1, 1] as [number, number] };
  const alpha = { from: -2, to: 8, step: 0.5 };
  const a = polarTask(points, op, alpha, 'NACA 2412');
  expect(polarTask(points, { ...op }, { ...alpha }, 'renamed').key).toBe(a.key);
  expect(polarTask(points, { ...op, reynolds: 2e5 + 1 }, alpha, 'NACA 2412').key).not.toBe(a.key);
  expect(a.label).toBe('NACA 2412 \u00b7 Re 200\u2009000');
  expect(a.persist).toBe(true);
});
