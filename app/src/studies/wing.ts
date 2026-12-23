import { useMemo } from 'react';
import type { SectionPolarRef } from '../engine/calls';
import { hash, useTask } from '../model/results';
import { aircraftOf, useRested } from '../model/store';
import type { Air, Aircraft, Study } from '../model/types';
import { sectionPolars, unnamed } from './polar';
import { foilsOf } from './tasks';

const NONE: SectionPolarRef[] = [];

// The solved section polars a wing looks up near this speed, for `plane.solve`. Asked from the aircraft at rest and
// kept while the next set computes, so a moving handle always has the last solved set; empty before the first one.
export function useWingPolars(aircraft: Aircraft | undefined, speed: number, air: Air, ncrit = 9): SectionPolarRef[] {
  const rested = useRested();
  const plane = aircraft && aircraftOf(rested, aircraft.id);
  const pace = Math.max(1, Math.round(speed));
  const task = useMemo(() => {
    if (!plane) return null;
    const bare = { ...unnamed(plane), masses: [] };
    const foils = foilsOf(rested, plane);
    const study: Study = {
      kind: 'polar', id: '', name: '', aircraft: plane.id, mode: 'speed', speed: pace, alpha: { from: -4, to: 14, step: 1 }, beta: 0,
      method: 'lattice', viscous: true, ncrit, air,
    };
    return {
      key: hash(['wing.polars', bare, foils, study]),
      slot: `wing.polars.${plane.id}`,
      run: (io: { signal: AbortSignal }) => sectionPolars(rested, bare, foils, study, { signal: io.signal, progress() {} }),
    };
  }, [rested, plane, pace, air, ncrit]);
  return useTask(task).value ?? NONE;
}
