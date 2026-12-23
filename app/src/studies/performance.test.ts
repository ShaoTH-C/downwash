import { describe, expect, it } from 'vitest';
import type { PlanePoint } from '../engine/calls';
import { bestOf, flown, sinkOf } from './performance';

// drag 0.02 + 0.05 CL^2 at a wing loading that gives 10 m/s at CL 1
const at = (alpha: number, more: Partial<PlanePoint> = {}): PlanePoint => {
  const CL = 0.1 * alpha;
  return {
    alpha, beta: 0, speed: 10 / Math.sqrt(CL), CL, CD: 0.02 + 0.05 * CL * CL, CDi: 0, CDv: 0, CY: 0, Cl: 0, Cm: 0, Cn: 0, e: 1, controls: {}, stalled: 0, ok: true, ...more,
  };
};
const sweep = Array.from({ length: 29 }, (_, i) => at(1 + i / 2));

describe('performance', () => {
  it('finds best glide and minimum sink of a parabolic drag polar', () => {
    const { glide, sink } = bestOf(flown(sweep));
    const CL = Math.sqrt(0.02 / 0.05);
    expect(glide!.speed).toBeCloseTo(10 / Math.sqrt(CL), 1);
    expect(glide!.glide).toBeCloseTo(CL / 0.04, 1);
    expect(sink!.speed).toBeCloseTo(10 / Math.sqrt(Math.sqrt(3) * CL), 1);
    expect(sink!.sink).toBeCloseTo(sinkOf(at(10 * Math.sqrt(3) * CL)), 3);
    expect(sink!.speed / sink!.glide).toBeCloseTo(sink!.sink, 6);
  });
  it('gives no optimum at the end of a sweep', () => {
    expect(bestOf(flown(sweep.slice(0, 6)))).toEqual({ glide: undefined, sink: undefined });
  });
  it('leaves out what does not fly', () => {
    expect(flown([at(3), at(2), at(4, { ok: false }), at(5, { stalled: 0.2 }), at(6, { note: 'elevatorLimit' }), at(-2)]).map((p) => p.alpha)).toEqual([2, 3]);
  });
});
