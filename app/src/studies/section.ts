import type { Polar } from '../engine/calls';
import { EngineError } from '../engine/client';
import { call, hash, result } from '../model/results';
import { foilOf } from '../model/store';
import { define } from './run';
import { pairs, polarTask, shapeTask } from './tasks';

define('section', {
  manual: false,
  remark: (polars: Polar[]) => (polars.some((p) => p.estimated) ? 'state.estimated' : 'state.solved'),
  task(project, study) {
    const foil = foilOf(project, study.foil);
    if (!foil) return null;
    const shape = shapeTask(project, foil);
    const { reynolds, mach, ncrit, trip, alpha } = study;
    return {
      key: hash(['study.section', shape.key, reynolds, mach, ncrit, trip, alpha]),
      slot: `study:${study.id}`,
      async run(io): Promise<Polar[]> {
        const points = pairs((await result(shape, io.signal)).points);
        let done = 0;
        try {
          return await Promise.all(reynolds.map(async (re) => {
            const polar = await result(polarTask(points, { reynolds: re, mach, ncrit, trip }, alpha, foil.name), io.signal);
            io.progress(++done, reynolds.length);
            return polar;
          }));
        } catch (err) {
          // without the coupled solver the network's answer is the result, and says so
          if (!(err instanceof EngineError) || err.code !== 'unavailable') throw err;
          const angles = Array.from({ length: Math.round((alpha.to - alpha.from) / alpha.step) + 1 }, (_, i) => alpha.from + i * alpha.step);
          return result(call('section.estimate', { points, reynolds, alpha: angles, ncrit, trip }), io.signal);
        }
      },
    };
  },
});
