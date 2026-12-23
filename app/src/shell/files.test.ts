import { produce } from 'immer';
import { beforeAll, expect, test, vi } from 'vitest';
import type { Aircraft, Foil, Project } from '../model/types';

let merge: typeof import('./files').merge;
let glider: Project;

beforeAll(async () => {
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} });
  vi.stubGlobal('window', globalThis);
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
  vi.stubGlobal('navigator', { language: 'en-US' });
  vi.stubGlobal('document', { documentElement: { dataset: {}, style: { setProperty() {} } } });
  merge = (await import('./files')).merge;
  glider = (await import('../model/store')).doc.get().project;
});

const foil = (id: string, name = id): Foil => ({ id, name, base: { kind: 'naca', code: '0010' }, edits: [] });

const plane = (foilId: string): Aircraft => ({
  id: 'glider', name: 'Glider', bodies: [{ id: 'fuselage', name: 'Fuselage', position: [0, 0, 0], sections: [], mass: 0 }], masses: [],
  surfaces: [{
    id: 'wing', name: 'Wing', role: 'wing', position: [0, 0, 0], incidence: 0, mirrored: true, mass: 0,
    controls: [{ id: 'aileron', role: 'aileron', from: 0, to: 1, hinge: 0.7, deflection: 0, limits: [-20, 20] }],
    stations: [{ y: 0, chord: 1, offset: 0, dihedral: 0, twist: 0, foil: foilId }, { y: 1, chord: 1, offset: 0, dihedral: 0, twist: 0, foil: 'root' }],
  }],
});

test('an imported aircraft keeps its sections apart from those of the project', () => {
  let chosen: unknown;
  const p = produce(glider, (d) => void (chosen = merge(d, [plane('E 387')], [foil('root', 'NACA 2412'), foil('E 387')])));
  const added = p.aircraft[1];
  expect(chosen).toEqual({ kind: 'aircraft', id: added.id });
  expect(added.id).not.toBe('glider');
  expect(added.name).toBe('Glider 2');
  // the glider itself has a section and a surface called tail, so each kind is counted by itself
  const foils = p.foils.map((f) => f.id);
  const parts = p.aircraft.flatMap((a) => [a.id, ...a.surfaces.flatMap((s) => [s.id, ...s.controls.map((c) => c.id)]), ...a.bodies.map((b) => b.id)]);
  expect(new Set(foils).size).toBe(foils.length);
  expect(new Set(parts).size).toBe(parts.length);
  const [first, second] = added.surfaces[0].stations.map((s) => p.foils.find((f) => f.id === s.foil)!);
  expect(first.name).toBe('E 387');
  expect(second.name).toBe('NACA 2412 2');
  expect(second.id).not.toBe('root');
  expect(p.foils).toHaveLength(glider.foils.length + 2);
  expect(p.aircraft[0]).toBe(glider.aircraft[0]);
});

test('a section the project has already is used, not added again', () => {
  const same: Foil = { id: 'x', name: 'NACA 2412', base: { kind: 'naca', code: '2412' }, edits: [] };
  const p = produce(glider, (d) => void merge(d, [plane('x')], [same]));
  expect(p.foils).toHaveLength(glider.foils.length);
  expect(p.aircraft[1].surfaces[0].stations[0].foil).toBe('root');
});

test('sections alone are added and the first one is chosen', () => {
  let chosen: unknown;
  const p = produce(glider, (d) => void (chosen = merge(d, [], [foil('new'), { ...foil('mix'), base: { kind: 'blend', a: 'new', b: 'tail', t: 0.5 } }])));
  expect(chosen).toEqual({ kind: 'foil', id: 'new' });
  expect(p.foils.map((f) => f.id).slice(-2)).toEqual(['new', 'mix']);
  const mix = p.foils[p.foils.length - 1].base;
  expect(mix.kind === 'blend' && [mix.a, mix.b]).toEqual(['new', 'tail']);
});
