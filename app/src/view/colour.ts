import { Color, SRGBColorSpace } from 'three/webgpu';

// blue, white, red (ColorBrewer RdBu, 7 classes)
const STOPS = ['#2166ac', '#67a9cf', '#d1e5f0', '#f7f7f7', '#fddbc7', '#ef8a62', '#b2182b'];

export const divergingCss = `linear-gradient(to right, ${STOPS.join(', ')})`;

function lerp(t: number): [number, number, number] {
  const x = Math.min(1, Math.max(0, t)) * (STOPS.length - 1);
  const i = Math.min(STOPS.length - 2, Math.floor(x));
  const at = (hex: string, k: number) => parseInt(hex.slice(1 + 2 * k, 3 + 2 * k), 16) / 255;
  return [0, 1, 2].map((k) => at(STOPS[i], k) + (at(STOPS[i + 1], k) - at(STOPS[i], k)) * (x - i)) as [number, number, number];
}

const TABLE = Array.from({ length: 129 }, (_, i) => new Color().setRGB(...lerp(i / 128), SRGBColorSpace));

export function diverging(v: number): Color {
  return TABLE[Math.round((Math.min(1, Math.max(-1, v)) + 1) * 64)];
}

// a round number above almost all of the values, so that one nose panel does not wash out the rest
export function limit(values: ArrayLike<number>): number {
  const a = Array.from(values, Math.abs).sort((x, y) => x - y);
  const top = a[Math.floor(0.9 * (a.length - 1))] || 1;
  const mag = 10 ** Math.floor(Math.log10(top));
  return [1, 1.5, 2, 3, 4, 5, 8, 10].find((k) => k * mag >= top)! * mag;
}
