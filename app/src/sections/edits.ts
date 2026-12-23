import type { FoilShape, Pts } from '../engine/calls';
import type { Foil, FoilEdit } from '../model/types';

export type Op = FoilEdit['op'];
export type EditOf<O extends Op> = Extract<FoilEdit, { op: O }>;
export type Measured = Pick<FoilShape, 'thickness' | 'camberMax' | 'gap'>;

// the order in which edits make sense: a flap turns the finished section
export const OPS: Op[] = ['thickness', 'camber', 'noseRadius', 'smooth', 'trailingGap', 'noseFlap', 'flap'];

export function newEdit(op: Op, m?: Measured): FoilEdit {
  switch (op) {
    case 'thickness': return { op, max: round(m?.thickness[0] ?? 0.12, 1e-4) };
    case 'camber': return m && Math.abs(m.camberMax[0]) > 1e-4 ? { op, max: round(m.camberMax[0], 1e-4) } : { op, max: 0.02, at: 0.4 };
    case 'noseRadius': return { op, factor: 1, blend: 0.1 };
    case 'trailingGap': return { op, gap: round(m?.gap ?? 0.002, 1e-4), blend: 0.3 };
    case 'flap': return { op, x: 0.75, y: 0.5, angle: 0 };
    case 'noseFlap': return { op, x: 0.15, y: 0.5, angle: 0 };
    case 'smooth': return { op, amount: 0.2 };
  }
}

export function insertEdit(edits: FoilEdit[], e: FoilEdit) {
  const rank = OPS.indexOf(e.op);
  const i = edits.findIndex((o) => OPS.indexOf(o.op) > rank);
  edits.splice(i < 0 ? edits.length : i, 0, e);
}

export function lastEdit<O extends Op>(edits: FoilEdit[], op: O): EditOf<O> | undefined {
  return edits.findLast((e): e is EditOf<O> => e.op === op);
}

export function touch<O extends Op>(foil: Foil, op: O, fresh: FoilEdit, change: (e: EditOf<O>) => void) {
  if (!lastEdit(foil.edits, op)) insertEdit(foil.edits, fresh);
  change(lastEdit(foil.edits, op)!);
}

export const isFlap = (e: FoilEdit) => e.op === 'flap' || e.op === 'noseFlap';

export function withoutFlaps(foil: Foil): Foil {
  return foil.edits.some(isFlap) ? { ...foil, edits: foil.edits.filter((e) => !isFlap(e)) } : foil;
}

export function round(v: number, step: number): number {
  return Number((Math.round(v / step) * step).toFixed(8));
}

export function reaches(foils: Foil[], from: string, target: string): boolean {
  if (from === target) return true;
  const b = foils.find((f) => f.id === from)?.base;
  return b?.kind === 'blend' && (reaches(foils, b.a, target) || reaches(foils, b.b, target));
}

export function looksLikeSection(text: string): boolean {
  return text.split(/\r?\n/).filter((l) => /^\s*[-+]?[\d.]+(e[-+]?\d+)?[\s,;]+[-+]?[\d.]+(e[-+]?\d+)?\s*$/i.test(l)).length >= 5;
}

export function outline(points: Pts, at: (p: [number, number]) => [number, number], close = false): string {
  return points.map((p, i) => `${i ? 'L' : 'M'}${at(p).map((v) => v.toFixed(2)).join(' ')}`).join('') + (close && points.length ? 'Z' : '');
}
