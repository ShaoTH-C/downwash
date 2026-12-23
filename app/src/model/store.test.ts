import { beforeAll, expect, test, vi } from 'vitest';

let s: typeof import('./store');
let theme: typeof import('../ui/theme');

beforeAll(async () => {
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} });
  vi.stubGlobal('window', globalThis);
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
  vi.stubGlobal('navigator', { language: 'en-US' });
  vi.stubGlobal('document', { documentElement: { dataset: {}, style: { setProperty() {} } } });
  s = await import('./store');
  theme = await import('../ui/theme');
});

const chord = () => s.doc.get().project.aircraft[0].surfaces[0].stations[0].chord;

test('the page starts on the glider with the aircraft selected', () => {
  expect(s.doc.get().project.name).toBe('Two metre glider');
  expect(s.doc.get().selection).toEqual({ kind: 'aircraft', id: 'glider' });
});

test('an untouched start document speaks the language of the window', () => {
  theme.setPref('lang', 'zh');
  expect(s.doc.get().project.aircraft[0].surfaces.map((x) => x.name)).toEqual(['机翼', '平尾', '垂尾']);
  expect(s.doc.get().project.studies[1].name).toBe('平飞极曲线');
  theme.setPref('lang', 'en');
  expect(s.doc.get().project.aircraft[0].surfaces[0].name).toBe('Wing');
  s.edit((p) => void (p.name = 'Mine'));
  theme.setPref('lang', 'zh');
  expect(s.doc.get().project.aircraft[0].surfaces[0].name).toBe('Wing');
  theme.setPref('lang', 'en');
  s.undo();
});

test('edits with one key melt into one undo step until it is sealed', () => {
  const before = chord();
  for (const v of [0.21, 0.22, 0.23]) s.edit((p) => void (p.aircraft[0].surfaces[0].stations[0].chord = v), 'chord');
  s.seal();
  s.edit((p) => void (p.aircraft[0].surfaces[0].stations[0].chord = 0.3), 'chord');
  s.seal();
  expect(s.doc.get().undo).toHaveLength(2);
  s.undo();
  expect(chord()).toBe(0.23);
  s.undo();
  expect(chord()).toBe(before);
  s.redo();
  s.redo();
  expect(chord()).toBe(0.3);
  s.undo();
  s.undo();
});

test('an edit that changes nothing leaves no step', () => {
  const n = s.doc.get().undo.length;
  s.edit((p) => void (p.name = p.name));
  expect(s.doc.get().undo).toHaveLength(n);
});

test('a new edit clears redo', () => {
  s.edit((p) => void (p.name = 'A'));
  s.undo();
  expect(s.doc.get().redo).toHaveLength(1);
  s.edit((p) => void (p.name = 'B'));
  expect(s.doc.get().redo).toHaveLength(0);
  s.undo();
});

test('the selection falls back when its object goes, and undo brings both back', () => {
  s.select({ kind: 'surface', aircraft: 'glider', id: 'fin' });
  s.edit((p) => void p.aircraft[0].surfaces.pop());
  expect(s.doc.get().selection).toEqual({ kind: 'aircraft', id: 'glider' });
  s.undo();
  expect(s.surfaceOf(s.doc.get().project, 'glider', 'fin')?.name).toBe('Fin');
});

test('a new project is one undo step away from the old one', () => {
  s.replaceProject(s.emptyProject());
  expect(s.doc.get().project.aircraft).toHaveLength(0);
  expect(s.doc.get().selection).toEqual({ kind: 'none' });
  s.undo();
  expect(s.doc.get().project.aircraft[0].id).toBe('glider');
});

test('ids and names stay free of clashes', () => {
  const p = s.doc.get().project;
  expect(s.uid('foil', s.allIds(p))).toBe('foil1');
  expect(s.uid('s', s.allIds(p))).toBe('s7');
  expect(s.freeName('NACA 2412', p.foils.map((f) => f.name))).toBe('NACA 2412 2');
});

test('only a downwash project passes', () => {
  expect(s.isProject({ format: 'downwash', version: 1, foils: [], aircraft: [] })).toBe(true);
  expect(s.isProject({ format: 'xflr5' })).toBe(false);
  expect(s.isProject(null)).toBe(false);
});
