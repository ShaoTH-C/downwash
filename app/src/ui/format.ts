export function fmt(v: number, digits = 3): string {
  if (!Number.isFinite(v)) return '';
  const s = v.toFixed(digits);
  return Number(s) === 0 ? s.replace('-', '') : s;
}

export function fmtSig(v: number, sig = 4): string {
  if (!Number.isFinite(v)) return '';
  if (v === 0) return '0';
  const mag = Math.floor(Math.log10(Math.abs(v)));
  if (mag >= sig || mag < -4) return v.toExponential(sig - 1);
  return fmt(v, Math.max(0, sig - 1 - mag));
}

// 200 000, with thin spaces
export function fmtCount(v: number): string {
  return Math.round(v).toString().replace(/\B(?=(\d{3})+(?!\d))/g, '\u2009');
}

export function snap(v: number, step: number): number {
  return Number((Math.round(v / step) * step).toFixed(10));
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(' ');
}
