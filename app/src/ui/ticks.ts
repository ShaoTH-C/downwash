export interface Ticks {
  major: number[];
  minor: number[];
  step: number;
  digits: number;
}

export function niceStep(span: number, target: number): number {
  const raw = span / Math.max(1, target);
  const p = 10 ** Math.floor(Math.log10(raw));
  const f = raw / p;
  return (f < 1.42 ? 1 : f < 3.17 ? 2 : f < 7.08 ? 5 : 10) * p;
}

function minorOf(step: number): number {
  const lead = Math.round(step / 10 ** Math.floor(Math.log10(step) + 1e-9));
  return lead === 2 ? step / 4 : step / 5;
}

function multiples(min: number, max: number, step: number): number[] {
  const out: number[] = [];
  const eps = step * 1e-6;
  for (let i = Math.ceil((min - eps) / step); i * step <= max + eps; i++) out.push(Number((i * step).toPrecision(12)));
  return out;
}

export function ticks(min: number, max: number, target = 6): Ticks {
  if (!(max > min) || !Number.isFinite(max - min)) return { major: [], minor: [], step: 1, digits: 0 };
  const step = niceStep(max - min, target);
  const major = multiples(min, max, step);
  const at = new Set(major);
  const minor = multiples(min, max, minorOf(step)).filter((v) => !at.has(v));
  return { major, minor, step, digits: Math.max(0, -Math.floor(Math.log10(step) + 1e-9)) };
}

export function tickLabel(v: number, digits: number): string {
  const s = Math.abs(v).toFixed(digits);
  return v < 0 && Number(s) !== 0 ? `\u2212${s}` : s;
}

// the range a plot takes for its data: a little room, ends on a minor tick
export function fitRange(lo: number, hi: number, target = 6): [number, number] {
  if (!Number.isFinite(lo) || !Number.isFinite(hi)) return [0, 1];
  if (hi - lo < 1e-12 * Math.max(1, Math.abs(lo))) {
    const pad = Math.abs(lo) > 1e-9 ? Math.abs(lo) * 0.1 : 1;
    return [lo - pad, hi + pad];
  }
  const pad = (hi - lo) * 0.04;
  const m = minorOf(niceStep(hi - lo + 2 * pad, target));
  return [Number((Math.floor((lo - pad) / m) * m).toPrecision(12)), Number((Math.ceil((hi + pad) / m) * m).toPrecision(12))];
}
