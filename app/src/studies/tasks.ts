import type { Polar, PolarPoint, Pts } from '../engine/calls';
import { call, type Task } from '../model/results';
import type { Aircraft, Foil, Project, Range } from '../model/types';
import { fmtCount } from '../ui/format';

export function pairs(xy: ArrayLike<number>): Pts {
  const out: Pts = [];
  for (let i = 0; i + 1 < xy.length; i += 2) out.push([xy[i], xy[i + 1]]);
  return out;
}

// the foils with these ids and what their blends reach; names blanked, a new name is not a new shape
export function foilDeps(project: Project, ids: Iterable<string>): Foil[] {
  const seen = new Map<string, Foil>();
  const visit = (id: string) => {
    const f = project.foils.find((x) => x.id === id);
    if (!f || seen.has(id)) return;
    seen.set(id, { ...f, name: '' });
    if (f.base.kind === 'blend') {
      visit(f.base.a);
      visit(f.base.b);
    }
  };
  for (const id of ids) visit(id);
  return project.foils.filter((f) => seen.has(f.id)).map((f) => seen.get(f.id)!);
}

export function foilsOf(project: Project, aircraft: Aircraft): Foil[] {
  return foilDeps(project, aircraft.surfaces.flatMap((s) => s.stations.map((st) => st.foil)));
}

export function shapeTask(project: Project, foil: Foil, urgent = false) {
  return call('foil.shape', { foil: { ...foil, name: '' }, foils: foilDeps(project, [foil.id]) }, { urgent, slot: urgent ? 'foil.shape.live' : undefined });
}

export interface PolarOp {
  reynolds: number;
  mach: number;
  ncrit: number;
  trip: [number, number];
}

// one solved polar; the section dock and the studies ask for it with the same key, so it is computed once
export function polarTask(points: Pts, op: PolarOp, alpha: Range, name: string): Task<Polar, PolarPoint> {
  const inner = call('section.polar', { points, ...op, alpha }, { persist: true, label: `${name} \u00b7 Re ${fmtCount(op.reynolds)}` });
  return {
    ...inner,
    async run(io) {
      const parts: PolarPoint[] = [];
      const n = Math.max(1, Math.round((alpha.to - alpha.from) / alpha.step) + 1);
      const whole = await inner.run({
        ...io,
        part(p) {
          parts.push(p);
          io.part(p);
          io.progress(parts.length, n);
        },
      });
      return whole ?? { ...op, estimated: false, points: parts.sort((a, b) => a.alpha - b.alpha) };
    },
  };
}
