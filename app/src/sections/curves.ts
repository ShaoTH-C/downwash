import type { PolarPoint } from '../engine/calls';
import type { Series } from '../ui/Plot';

export interface Curve {
  name: string;
  color: number;
  estimate?: PolarPoint[];
  solved?: PolarPoint[];
  stale: boolean;
}

type Pick = (p: PolarPoint) => number;

const alpha: Pick = (p) => p.alpha;

// a point that did not converge interrupts the line
function trace(points: PolarPoint[], x: Pick, y: Pick) {
  const sorted = [...points].sort((a, b) => a.alpha - b.alpha);
  return { x: sorted.map(x), y: sorted.map((p) => (p.ok ? y(p) : NaN)) };
}

export function polarSeries(curves: Curve[], [upper, lower]: [string, string]) {
  const both = (x: Pick, y: Pick): Series[] => curves.flatMap((c) => {
    const out: Series[] = [];
    if (c.solved) out.push({ name: c.name, color: c.color, marks: !c.stale, stale: c.stale, legend: !c.stale, ...trace(c.solved, x, y) });
    if (c.estimate) out.push({ name: c.name, color: c.color, dash: true, legend: !c.solved || c.stale, ...trace(c.estimate, x, y) });
    return out;
  });
  const transition = curves.flatMap((c): Series[] => {
    const solved = c.solved && !c.stale;
    const points = solved ? c.solved : c.estimate;
    if (!points) return [];
    return [0, 1].map((side) => ({ name: `${c.name} ${side ? lower : upper}`, color: c.color, marks: solved, dash: side ? 'dot' as const : !solved, legend: false, ...trace(points, alpha, (p) => p.xtr[side]) }));
  });
  return {
    lift: both(alpha, (p) => p.cl),
    drag: both((p) => p.cd, (p) => p.cl),
    moment: both(alpha, (p) => p.cm),
    glide: both(alpha, (p) => p.cl / p.cd),
    transition,
  };
}

// a flat curve stays flat: the axis covers at least `least`
export function atLeast(series: Series[], least: number): { min?: number; max?: number } {
  const values = series.flatMap((s) => Array.from(s.y)).filter(Number.isFinite);
  const [low, high] = [Math.min(...values), Math.max(...values)];
  if (!values.length || high - low >= least) return {};
  const mid = Math.round(((low + high) / 2) * 100) / 100;
  return { min: mid - 0.55 * least, max: mid + 0.55 * least };
}

// past the stall the drag runs off and would press the polar against the axis
export function clipDrag(curves: Curve[]): number | undefined {
  let least = 0;
  let most = 0;
  for (const c of curves) {
    const cd = (c.solved && !c.stale ? c.solved : c.estimate ?? []).filter((p) => p.ok).map((p) => p.cd);
    if (!cd.length) continue;
    least = Math.max(least, Math.min(...cd));
    most = Math.max(most, ...cd);
  }
  const limit = Math.ceil(least * 5 * 100) / 100;
  return least > 0 && most > limit ? limit : undefined;
}
