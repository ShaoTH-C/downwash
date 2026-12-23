import { useMemo, useRef } from 'react';
import type { StripArrays } from '../engine/calls';
import { errorText } from '../i18n';
import { AIR } from '../model/make';
import { call, useTask, type Outcome } from '../model/results';
import { useProject, useRested } from '../model/store';
import type { Aircraft, Surface } from '../model/types';
import { foilsOf } from '../studies/tasks';
import { useWingPolars } from '../studies/wing';
import { createStore, useStore } from '../ui/store';
import { usePref } from '../ui/theme';

export interface Quick {
  speed: number;
  alpha: number;
}

export const quick = createStore<Quick>({ speed: 12, alpha: 4 });

const still = createStore<Quick>(quick.get());
let timer = 0;
quick.subscribe(() => {
  clearTimeout(timer);
  timer = window.setTimeout(() => still.set(quick.get()), 300);
});

export function useQuick(): Quick {
  return useStore(quick, (q) => q);
}

export interface Layers {
  lift: boolean;
  pressure: boolean;
  lines: boolean;
}

export const layers = createStore<Layers>({ lift: true, pressure: false, lines: true });

export function useLayers(): Layers {
  return useStore(layers, (l) => l);
}

function useFoils(aircraft: Aircraft | undefined) {
  const p = useProject();
  return useMemo(() => (aircraft ? foilsOf(p, aircraft) : []), [p.foils, aircraft]);
}

// a new name is no new result; the moment is taken about the centre of gravity, so only the shape can do without masses
function bare(aircraft: Aircraft, weighed: boolean): Aircraft {
  const strip = <T extends { name: string; mass: number }>(list: T[]) => list.map((v) => ({ ...v, name: '', mass: weighed ? v.mass : 0 }));
  return { ...aircraft, name: '', surfaces: strip(aircraft.surfaces), bodies: strip(aircraft.bodies), masses: weighed ? strip(aircraft.masses) : [] };
}

function useBare(aircraft: Aircraft | undefined, weighed: boolean) {
  return useMemo(() => aircraft && bare(aircraft, weighed), [aircraft, weighed]);
}

function useCalm(aircraft: Aircraft | undefined) {
  const p = useProject();
  const rest = useRested();
  return !aircraft || (rest.foils === p.foils && rest.aircraft.includes(aircraft));
}

// two calls answer the same question, one while something moves and one at rest: the newer answer stays until the next is there
function useNewest<R>(live: Outcome<R, never>, fine: Outcome<R, never>, calm: boolean) {
  const seen = useRef<{ live?: R; fine?: R; value?: R }>({});
  const now = calm ? fine : live;
  const s = seen.current;
  const other = calm ? live : fine;
  const before = calm ? s.live : s.fine;
  if (other.value !== before) s.value = other.value;
  if (now.state === 'done' || now.value !== (calm ? s.fine : s.live)) s.value = now.value;
  s.live = live.value;
  s.fine = fine.value;
  return { ...now, value: s.value, stale: now.state !== 'done' && !!s.value };
}

export function useShape(aircraft: Aircraft | undefined) {
  const foils = useFoils(aircraft);
  const calm = useCalm(aircraft);
  const plain = useBare(aircraft, false);
  const live = useTask(useMemo(
    () => (plain && !calm ? call('plane.shape', { aircraft: plain, foils, detail: 0 }, { urgent: true, slot: 'shape.live' }) : null),
    [plain, foils, calm],
  ));
  const fine = useTask(useMemo(
    () => (plain && calm ? call('plane.shape', { aircraft: plain, foils, detail: 1 }, { urgent: true, slot: 'shape.fine' }) : null),
    [plain, foils, calm],
  ));
  const newest = useNewest(live, fine, calm);
  return { ...newest, rest: calm && newest.value === fine.value };
}

// the lattice alone while something moves, with section polars once it rests
export function useSolve(aircraft: Aircraft | undefined) {
  const foils = useFoils(aircraft);
  const at = useQuick();
  const rest = useStore(still, (q) => q);
  const calm = useCalm(aircraft) && rest === at;
  const plain = useBare(aircraft, true);
  const polars = useWingPolars(aircraft, rest.speed, AIR);
  const ask = (viscous: boolean, slot: string) => plain
    ? call('plane.solve', { aircraft: plain, foils, condition: { ...at, beta: 0, air: AIR, viscous }, polars: viscous ? polars : [] }, { urgent: true, slot })
    : null;
  const live = useTask(useMemo(() => (calm ? null : ask(false, 'quick.live')), [plain, foils, at, calm]));
  const fine = useTask(useMemo(() => (calm ? ask(true, 'quick') : null), [plain, foils, at, calm, polars]));
  const newest = useNewest(live, fine, calm);
  // drag comes from the section polars only
  return { ...newest, drag: fine.value, rough: newest.value !== fine.value };
}

export function useBalance(aircraft: Aircraft | undefined) {
  const foils = useFoils(aircraft);
  return useTask(useMemo(
    () => (aircraft ? call('motion.balance', { aircraft, foils }, { urgent: true, slot: 'balance' }) : null),
    [aircraft, foils],
  ));
}

export function useErrorText(o: Pick<Outcome<unknown, unknown>, 'error'>): string | null {
  const lang = usePref('lang');
  return o.error ? errorText(lang, o.error.code, o.error.values) : null;
}

export interface Loading {
  s: number[];
  upright: boolean;
  load: number[];
  cl: number[];
  alphaI: number[];
  elliptic: { s: number[]; load: number[] };
}

// the strips of one surface: load is cl c over the mean chord
export function loading(strips: StripArrays, index: number, surface: Surface): Loading | null {
  const own: number[] = [];
  strips.surface.forEach((k, i) => k === index && own.push(i));
  if (own.length < 2) return null;
  const at = (i: number, k: number) => strips.at[3 * i + k];
  const [first, last] = [own[0], own[own.length - 1]];
  const upright = Math.abs(at(last, 2) - at(first, 2)) > Math.abs(at(last, 1) - at(first, 1));
  const s = own.map((i) => at(i, upright ? 2 : 1));
  const gap = (a: number, b: number) => Math.hypot(at(b, 1) - at(a, 1), at(b, 2) - at(a, 2));
  const width = own.map((i, k) => strips.width?.[i]
    ?? (k === 0 ? gap(i, own[1]) : k === own.length - 1 ? gap(own[k - 1], i) : (gap(own[k - 1], i) + gap(i, own[k + 1])) / 2));
  const span = width.reduce((a, b) => a + b, 0);
  const mean = own.reduce((a, i, k) => a + strips.chord[i] * width[k], 0) / span;
  const load = own.map((i) => (strips.cl[i] * strips.chord[i]) / mean);
  const total = load.reduce((a, v, k) => a + v * width[k], 0);
  const peak = (4 * total) / (Math.PI * span);
  const lo = s[0] - width[0] / 2;
  const hi = s[s.length - 1] + width[width.length - 1] / 2;
  const elliptic: Loading['elliptic'] = { s: [], load: [] };
  for (let k = 0; k <= 80; k++) {
    const a = surface.mirrored ? -Math.cos((Math.PI * k) / 80) : Math.sin((Math.PI * k) / 160);
    elliptic.s.push(surface.mirrored ? (lo + hi) / 2 + (a * (hi - lo)) / 2 : lo + a * (hi - lo));
    elliptic.load.push(peak * Math.sqrt(Math.max(0, 1 - a * a)));
  }
  return { s, upright, load, cl: own.map((i) => strips.cl[i]), alphaI: own.map((i) => strips.alphaI[i]), elliptic };
}
