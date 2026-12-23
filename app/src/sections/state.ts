import { useMemo } from 'react';
import { call, useTask, type Outcome } from '../model/results';
import type { FoilShape, Pts } from '../engine/calls';
import type { Foil, Project } from '../model/types';
import { foilDeps, pairs, shapeTask } from '../studies/tasks';
import { createStore, useStore } from '../ui/store';

export interface Bench {
  tab: 'polars' | 'pressure' | 'layer';
  alpha: number;
  others: boolean;
  camber: boolean;
  handles: boolean;
  compare: string[];
  reynolds: number;
  inverse: boolean;
}

export const bench = createStore<Bench>({ tab: 'polars', alpha: 4, others: false, camber: true, handles: true, compare: [], reynolds: 0, inverse: false });

export function setBench(change: Partial<Bench>) {
  bench.set((b) => ({ ...b, ...change }));
}

export function useBench(): Bench {
  return useStore(bench, (b) => b);
}

export interface Live extends Outcome<FoilShape, never> {
  points?: Pts;
}

// the shape under the hand; every place that shows it asks with the same key
export function useShape(project: Project, foil: Foil | null | undefined, urgent = true): Live {
  const foils = project.foils;
  const task = useMemo(() => (foil ? { ...shapeTask(project, foil, urgent), slot: `shape.${foil.id}` } : null), [foils, foil, urgent]);
  return useLive(useTask(task));
}

export function useCore(project: Project, core: Foil | null): Live {
  const foils = project.foils;
  const task = useMemo(() => (core ? {
    ...call('foil.shape', { foil: { ...core, name: '' }, foils: foilDeps(project, [core.id]) }, { urgent: true, slot: 'foil.shape.core' }), slot: `core.${core.id}`,
  } : null), [foils, core]);
  return useLive(useTask(task));
}

function useLive(shape: Outcome<FoilShape, never>): Live {
  const points = useMemo(() => (shape.value ? pairs(shape.value.points) : undefined), [shape.value]);
  return { ...shape, points };
}
