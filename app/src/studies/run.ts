import { useMemo } from 'react';
import type { Key } from '../i18n';
import { useTask, type Outcome, type Task } from '../model/results';
import { studyOf, useProject, useRested } from '../model/store';
import type { Project, Study } from '../model/types';

type Of<K extends Study['kind']> = Extract<Study, { kind: K }>;

export interface StudyDef<K extends Study['kind'] = Study['kind'], R = unknown, P = unknown> {
  manual: boolean;
  task(project: Project, study: Of<K>): Task<R, P> | null;
  remark?(value: R): Key | undefined;
}

const defs: { [K in Study['kind']]?: StudyDef<K> } = {};

// every kind of study registers itself; registry.ts imports them all
export function define<K extends Study['kind'], R, P>(kind: K, def: StudyDef<K, R, P>) {
  (defs as Record<string, unknown>)[kind] = def;
}

function defOf(study: Study): StudyDef | undefined {
  return defs[study.kind] as StudyDef | undefined;
}

export function studyTask(project: Project, study: Study): Task<unknown, unknown> | null {
  return defOf(study)?.task(project, study) ?? null;
}

export interface StudyRun<R, P> extends Outcome<R, P> {
  available: boolean;
  manual: boolean;
  key: string;
  remark?: Key;
}

// the run of a study: from the project at rest, stale as soon as the live project differs
export function useStudyRun<R = unknown, P = unknown>(study: Study): StudyRun<R, P> {
  const project = useProject();
  const rest = useRested();
  const def = defOf(study);
  const manual = def?.manual ?? false;
  const task = useMemo(() => {
    const s = studyOf(rest, study.id);
    return s ? (studyTask(rest, s) as Task<R, P> | null) : null;
  }, [rest, study.id]);
  const nowKey = useMemo(() => studyTask(project, study)?.key, [project, study]);
  const out = useTask(task, !manual);
  const remark = out.state === 'done' && out.value !== undefined ? def?.remark?.(out.value) : undefined;
  return { ...out, stale: out.stale || (!!task && nowKey !== task.key), available: !!task, manual, key: task?.key ?? '', remark };
}
