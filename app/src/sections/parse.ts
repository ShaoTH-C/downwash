import type { Range } from '../model/types';

export const MAX_CURVES = 6;

export function anglesOf(r: Range): number[] {
  const n = Math.min(400, Math.floor((r.to - r.from) / Math.max(r.step, 0.01) + 1e-6));
  return Array.from({ length: Math.max(0, n) + 1 }, (_, i) => Number((r.from + i * r.step).toFixed(4)));
}

// 100 000, 200 000, 4e5, 1.2M; null when one of them is no Reynolds number
export function parseReynolds(text: string): number[] | null {
  let parts = text.split(/[,;，；、\n]+/).map((s) => s.trim()).filter(Boolean);
  if (parts.length === 1 && !/^\d{1,3}([\s\u2009\u202f]\d{3})+$/.test(parts[0])) parts = parts[0].split(/\s+/);
  const values = parts.map((s) => {
    const m = /^([\d.]+(?:e\+?\d+)?)([km]?)$/i.exec(s.replace(/\s/g, ''));
    return m ? Number(m[1]) * ({ k: 1e3, m: 1e6 }[m[2].toLowerCase()] ?? 1) : NaN;
  });
  if (!values.length || values.some((v) => !(v >= 1000 && v <= 1e9))) return null;
  return [...new Set(values.map(Math.round))].sort((a, b) => a - b).slice(0, MAX_CURVES);
}
