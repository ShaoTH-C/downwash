import type { Draft } from 'immer';
import { EngineError, run } from '../engine/client';
import { errorText, t } from '../i18n';
import { allIds, doc, edit, emptyProject, freeName, isProject, markSaved, replaceProject, select, uid, type Selection } from '../model/store';
import type { Aircraft, Foil, Project } from '../model/types';
import { importFoilText } from '../sections/import';
import { download } from '../ui/export';
import { prefs } from '../ui/theme';
import { flash } from './status';

interface SaveHandle {
  name: string;
  createWritable(): Promise<{ write(data: string): Promise<void>; close(): Promise<void> }>;
}
type SavePicker = (o: { suggestedName: string; types: { description: string; accept: Record<string, string[]> }[] }) => Promise<SaveHandle>;

let handle: SaveHandle | null = null;

export function pickFiles(accept: string, multiple = false): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.multiple = multiple;
    input.onchange = () => resolve([...(input.files ?? [])]);
    input.click();
  });
}

export function newProject() {
  handle = null;
  replaceProject(emptyProject());
}

function openProjectText(text: string, file: string) {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    parsed = null;
  }
  if (!isProject(parsed)) {
    flash(`${file}: ${t('file.notProject')}`, 'error');
    return;
  }
  if (parsed.version > 1) {
    flash(`${file}: ${t('file.newer', { version: parsed.version })}`, 'error');
    return;
  }
  handle = null;
  replaceProject({ ...emptyProject(), ...parsed }, file);
}

const plain = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, '');

// sections an aircraft file names without bringing them: a NACA code is built, anything else looked up in the library
async function bring(names: string[]): Promise<Foil[]> {
  const found: Foil[] = [];
  const open: string[] = [];
  for (const name of names) {
    const code = /^naca\s*(\d{4,5})$/i.exec(name.trim())?.[1];
    if (code) found.push({ id: name, name, base: { kind: 'naca', code }, edits: [] });
    else open.push(name);
  }
  if (!open.length) return found;
  const r = await fetch('foils/all.json').catch(() => null);
  if (!r?.ok) return found;
  const all = await r.json() as { id: string; name: string; points: number[] }[];
  for (const name of open) {
    const hit = all.find((e) => plain(e.name) === plain(name) || plain(e.id) === plain(name));
    if (!hit) continue;
    const points: [number, number][] = [];
    // whole numbers in 1/100000 of the chord
    for (let i = 0; i + 1 < hit.points.length; i += 2) points.push([hit.points[i] / 1e5, hit.points[i + 1] / 1e5]);
    found.push({ id: name, name: hit.name, base: { kind: 'points', points }, edits: [] });
  }
  return found;
}

// adds aircraft and sections of a file; ids that are taken get new ones, and what points to them follows
export function merge(p: Draft<Project>, aircraft: Aircraft[], foils: Foil[]): Selection | undefined {
  const taken = new Set(allIds(p));
  const own = (id: string, prefix: string) => {
    const free = taken.has(id) || !id ? uid(prefix, taken) : id;
    taken.add(free);
    return free;
  };
  // a section the project has already, same name and same shape, is not added a second time
  const twin = (f: Foil) => p.foils.find((x) => x.name === f.name && JSON.stringify([x.base, x.edits]) === JSON.stringify([f.base, f.edits]));
  const fresh = foils.filter((f) => !twin(f));
  const renamed = new Map(foils.map((f) => [f.id, twin(f)?.id ?? own(f.id, 'foil')]));
  const to = (id: string) => renamed.get(id) ?? id;
  for (const f of fresh) {
    const base = f.base.kind === 'blend' ? { ...f.base, a: to(f.base.a), b: to(f.base.b) } : f.base;
    p.foils.push({ ...f, id: to(f.id), base, name: freeName(f.name, p.foils.map((x) => x.name)) });
  }
  let first: string | undefined;
  for (const a of aircraft) {
    const id = own(a.id, 'aircraft');
    first ??= id;
    p.aircraft.push({
      ...a,
      id,
      name: freeName(a.name, p.aircraft.map((x) => x.name)),
      surfaces: a.surfaces.map((s) => ({
        ...s,
        id: own(s.id, s.role),
        stations: s.stations.map((st) => ({ ...st, foil: to(st.foil) })),
        controls: s.controls.map((c) => ({ ...c, id: own(c.id, c.role) })),
      })),
      bodies: a.bodies.map((b) => ({ ...b, id: own(b.id, 'body') })),
      masses: a.masses.map((m) => ({ ...m, id: own(m.id, 'mass') })),
    });
  }
  if (first) return { kind: 'aircraft', id: first };
  return foils[0] && { kind: 'foil', id: to(foils[0].id) };
}

async function openOther(text: string, file: string) {
  const got = await run('file.open', { name: file, text });
  if (got.whole) {
    handle = null;
    replaceProject(got.project, file);
    return;
  }
  const brought = await bring(got.missing);
  let chosen: Selection | undefined;
  edit((p) => void (chosen = merge(p, got.project.aircraft, [...got.project.foils, ...brought])));
  if (chosen) select(chosen);
  const lost = got.missing.filter((name) => !brought.some((f) => f.id === name));
  const lang = prefs.get().lang;
  flash([file, ...got.notes, ...lost.map((id) => errorText(lang, 'unknownFoil', { id }))].join(' \u00b7 '), lost.length ? 'warn' : 'info');
}

export async function openFiles(files: File[]) {
  for (const file of files) {
    const text = await file.text();
    const head = text.replace(/^\ufeff/, '').trimStart()[0];
    try {
      if (head === '{') {
        openProjectText(text, file.name);
      } else if (head === '<') {
        await openOther(text, file.name);
      } else {
        const notes = await importFoilText(text, file.name);
        flash([file.name, ...notes].join(' \u00b7 '));
      }
    } catch (err) {
      if (!(err instanceof EngineError)) throw err;
      flash(`${file.name}: ${errorText(prefs.get().lang, err.code, err.values)}`, 'error');
    }
  }
}

export async function openProject() {
  await openFiles(await pickFiles('.dwn,.json'));
}

export async function importAny() {
  await openFiles(await pickFiles('.dat,.txt,.xml,.dwn,.json', true));
}

export async function saveProject() {
  const { project, file } = doc.get();
  const text = JSON.stringify(project, null, 1);
  const name = file || `${project.name || t('file.untitled')}.dwn`;
  const picker = (window as { showSaveFilePicker?: SavePicker }).showSaveFilePicker;
  if (!picker) {
    download(text, name, 'application/json');
    markSaved(name);
    return;
  }
  try {
    handle ??= await picker({ suggestedName: name, types: [{ description: t('file.project'), accept: { 'application/json': ['.dwn'] } }] });
  } catch {
    return;
  }
  const out = await handle.createWritable();
  await out.write(text);
  await out.close();
  markSaved(handle.name);
}
