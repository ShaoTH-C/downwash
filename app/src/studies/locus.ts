import type { LocusPart } from '../engine/calls';
import { run } from '../engine/client';
import { hash, type Task } from '../model/results';
import { aircraftOf } from '../model/store';
import type { Project, Study } from '../model/types';
import { sectionPolars, unnamed } from './polar';
import { foilsOf } from './tasks';

type ModesStudy = Extract<Study, { kind: 'modes' }>;

const SHARES = Array.from({ length: 15 }, (_, i) => 0.6 + i * 0.1);

export function locusTask(project: Project, study: ModesStudy): Task<LocusPart[], LocusPart> | null {
  const found = aircraftOf(project, study.aircraft);
  if (!found) return null;
  const aircraft = unnamed(found);
  const foils = foilsOf(project, found);
  const bare = { ...study, id: '', name: '' };
  const speeds = SHARES.map((s) => s * study.speed);
  return {
    key: hash(['study.locus', aircraft, foils, bare]),
    slot: `locus:${study.id}`,
    async run(io) {
      const quiet = { signal: io.signal, progress() {} };
      const sets = await Promise.all([0.6, 1, 2].map((s) => sectionPolars(project, aircraft, foils, { ...bare, speed: s * study.speed }, quiet)));
      const polars = [...new Map(sets.flat().map((p) => [`${p.foil} ${p.polar.reynolds}`, p])).values()];
      const parts: LocusPart[] = [];
      await run('motion.locus', { aircraft, foils, study: bare, polars, speeds }, {
        signal: io.signal,
        onPart(p) {
          parts.push(p);
          io.part(p);
        },
      });
      return parts;
    },
  };
}
