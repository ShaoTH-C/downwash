export type State = 'ok' | 'marginal' | 'bad' | 'open';
export type CheckId = 'chord' | 'thickness' | 'relaxation' | 'mach' | 'wall' | 'layer' | 'blockage' | 'ahead' | 'behind' | 'time' | 'drift';

export interface Check {
  id: CheckId;
  value: number | null;
  ok: number; marginal: number;                       // limits; `more` tells whether larger is better
  more: boolean;
  state: State;
}

export function check(id: CheckId, value: number | null, ok: number, marginal: number, more: boolean): Check {
  const passes = (limit: number) => value !== null && (more ? value >= limit : value <= limit);
  const state: State = value === null ? 'open' : passes(ok) ? 'ok' : passes(marginal) ? 'marginal' : 'bad';
  return { id, value, ok, marginal, more, state };
}

const ORDER: State[] = ['ok', 'open', 'marginal', 'bad'];
export const verdict = (checks: Check[]): State => ORDER[Math.max(...checks.map((c) => ORDER.indexOf(c.state)))];
