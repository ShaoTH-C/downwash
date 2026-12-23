import { applyPatches, enablePatches, produceWithPatches, type Draft, type Patch } from 'immer';
import { createStore, useStore } from '../ui/store';
import { prefs } from '../ui/theme';
import { isStart, startProject } from './start';
import type { Aircraft, Body, Foil, Project, Study, Surface } from './types';

enablePatches();

export type Selection =
  | { kind: 'none' }
  | { kind: 'foil'; id: string }
  | { kind: 'aircraft'; id: string }
  | { kind: 'surface'; aircraft: string; id: string }
  | { kind: 'body'; aircraft: string; id: string }
  | { kind: 'masses'; aircraft: string }
  | { kind: 'study'; id: string };

interface Step {
  patches: Patch[];
  inverse: Patch[];
  key?: string;
  open: boolean;
}

export interface Doc {
  project: Project;
  selection: Selection;
  undo: Step[];
  redo: Step[];
  saved: Project;
  file: string;
}

const KEY = 'downwash.project';

export function emptyProject(): Project {
  return { format: 'downwash', version: 1, name: '', foils: [], aircraft: [], studies: [] };
}

export function isProject(v: unknown): v is Project {
  const p = v as Partial<Project> | null;
  return !!p && p.format === 'downwash' && Array.isArray(p.foils) && Array.isArray(p.aircraft);
}

function firstSelection(p: Project): Selection {
  if (p.aircraft[0]) return { kind: 'aircraft', id: p.aircraft[0].id };
  if (p.foils[0]) return { kind: 'foil', id: p.foils[0].id };
  return { kind: 'none' };
}

export function aircraftOf(p: Project, id: string): Aircraft | undefined {
  return p.aircraft.find((a) => a.id === id);
}

export function foilOf(p: Project, id: string): Foil | undefined {
  return p.foils.find((f) => f.id === id);
}

export function surfaceOf(p: Project, aircraft: string, id: string): Surface | undefined {
  return aircraftOf(p, aircraft)?.surfaces.find((s) => s.id === id);
}

export function bodyOf(p: Project, aircraft: string, id: string): Body | undefined {
  return aircraftOf(p, aircraft)?.bodies.find((b) => b.id === id);
}

export function studyOf(p: Project, id: string): Study | undefined {
  return p.studies.find((s) => s.id === id);
}

function exists(p: Project, s: Selection): boolean {
  switch (s.kind) {
    case 'none': return p.aircraft.length + p.foils.length === 0;
    case 'foil': return !!foilOf(p, s.id);
    case 'aircraft': return !!aircraftOf(p, s.id);
    case 'surface': return !!surfaceOf(p, s.aircraft, s.id);
    case 'body': return !!bodyOf(p, s.aircraft, s.id);
    case 'masses': return !!aircraftOf(p, s.aircraft);
    case 'study': return !!studyOf(p, s.id);
  }
}

function settle(p: Project, s: Selection): Selection {
  return exists(p, s) ? s : firstSelection(p);
}

function initial(): Doc {
  const saved = localStorage.getItem(KEY);
  const parsed: unknown = saved ? JSON.parse(saved) : null;
  const project = isProject(parsed) ? { ...emptyProject(), ...parsed } : startProject(prefs.get().lang);
  return { project, selection: firstSelection(project), undo: [], redo: [], saved: project, file: '' };
}

export const doc = createStore<Doc>(initial());

let timer = 0;
doc.subscribe(() => {
  clearTimeout(timer);
  timer = window.setTimeout(() => {
    const { project } = doc.get();
    if (isStart(project)) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, JSON.stringify(project));
  }, 400);
});

// an untouched start document changes its language with the window
let spoken = prefs.get().lang;
prefs.subscribe(() => {
  const lang = prefs.get().lang;
  if (lang === spoken) return;
  spoken = lang;
  const d = doc.get();
  if (isStart(d.project)) doc.set({ ...d, project: startProject(lang), saved: startProject(lang), undo: [], redo: [] });
});

// edits with the same key melt into one undo step until seal()
export function edit(recipe: (p: Draft<Project>) => Project | void, key?: string) {
  const d = doc.get();
  const [project, patches, inverse] = produceWithPatches(d.project, recipe as (p: Draft<Project>) => void);
  if (!patches.length) return;
  const top = d.undo[d.undo.length - 1];
  const undo = key && top?.open && top.key === key
    ? [...d.undo.slice(0, -1), { ...top, patches: [...top.patches, ...patches], inverse: [...inverse, ...top.inverse] }]
    : [...d.undo.slice(-199), { patches, inverse, key, open: !!key }];
  doc.set({ ...d, project, undo, redo: [], selection: settle(project, d.selection) });
}

export function seal() {
  const d = doc.get();
  const top = d.undo[d.undo.length - 1];
  if (top?.open) doc.set({ ...d, undo: [...d.undo.slice(0, -1), { ...top, open: false }] });
}

export function undo() {
  const d = doc.get();
  const step = d.undo[d.undo.length - 1];
  if (!step) return;
  const project = applyPatches(d.project, step.inverse);
  doc.set({ ...d, project, undo: d.undo.slice(0, -1), redo: [...d.redo, { ...step, open: false }], selection: settle(project, d.selection) });
}

export function redo() {
  const d = doc.get();
  const step = d.redo[d.redo.length - 1];
  if (!step) return;
  const project = applyPatches(d.project, step.patches);
  doc.set({ ...d, project, redo: d.redo.slice(0, -1), undo: [...d.undo, step], selection: settle(project, d.selection) });
}

export function select(selection: Selection) {
  const d = doc.get();
  doc.set({ ...d, selection: settle(d.project, selection) });
}

export function replaceProject(project: Project, file = '') {
  edit(() => project);
  const d = doc.get();
  doc.set({ ...d, file, saved: d.project, selection: firstSelection(d.project) });
}

export function markSaved(file?: string) {
  const d = doc.get();
  doc.set({ ...d, saved: d.project, file: file ?? d.file });
}

export function useDoc<U>(pick: (d: Doc) => U): U {
  return useStore(doc, pick);
}

export function useProject(): Project {
  return useStore(doc, (d) => d.project);
}

export function useSelection(): Selection {
  return useStore(doc, (d) => d.selection);
}

export function uid(prefix: string, taken: Iterable<string>): string {
  const used = new Set(taken);
  for (let i = 1; ; i++) {
    const id = `${prefix}${i}`;
    if (!used.has(id)) return id;
  }
}

export function freeName(base: string, taken: Iterable<string>): string {
  const used = new Set(taken);
  if (!used.has(base)) return base;
  for (let i = 2; ; i++) {
    const name = `${base} ${i}`;
    if (!used.has(name)) return name;
  }
}

export function allIds(p: Project): string[] {
  return [
    ...p.foils.map((f) => f.id),
    ...p.studies.map((s) => s.id),
    ...p.aircraft.flatMap((a) => [
      a.id, ...a.surfaces.flatMap((s) => [s.id, ...s.controls.map((c) => c.id)]), ...a.bodies.map((b) => b.id), ...a.masses.map((m) => m.id),
    ]),
  ];
}

// the project once it has stopped changing: studies compute from this, not from every frame of a drag
export const rested = createStore<Project>(doc.get().project);
let restTimer = 0;
doc.subscribe(() => {
  clearTimeout(restTimer);
  restTimer = window.setTimeout(() => rested.set(doc.get().project), 300);
});

export function useRested(): Project {
  return useStore(rested, (p) => p);
}
