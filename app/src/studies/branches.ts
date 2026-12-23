import type { LocusPart } from '../engine/calls';
import type { Series } from '../ui/Plot';

// two lines per mode: a swinging pair above and below the axis, or the two real roots it falls apart into
export function branches(parts: LocusPart[], names: string[], stale: boolean): Series[] {
  const sorted = [...parts].sort((a, b) => a.speed - b.speed);
  return [...new Set(names)].flatMap((name) => [0, 1].map((side): Series => {
    const at = sorted.map((p) => {
      const roots = p.modes.filter((m) => m.name === name).sort((a, b) => b.re - a.re);
      const m = roots[side] ?? roots[0];
      return m ? [m.re, side ? -Math.abs(m.im) : Math.abs(m.im)] : [NaN, NaN];
    });
    return { name, color: names.indexOf(name), legend: false, stale, x: at.map((p) => p[0]), y: at.map((p) => p[1]) };
  }));
}
