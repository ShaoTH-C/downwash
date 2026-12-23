import { describe, expect, it } from 'vitest';
import type { FlightFrame } from '../engine/calls';
import type { LocusPart, Mode } from '../engine/calls';
import { branches } from './branches';
import { joined, packed, pitchOf } from './track';

const frame = (t: number): FlightFrame => ({
  t, position: [-t, 0, 2 * t], attitude: [0, 0, 0, 1], velocity: [-3, 0, 4], rates: [0, 0, 0], alpha: t, beta: 0, controls: [t, -t], load: 1, CL: 0, CD: 0,
});

describe('flight track', () => {
  it('reads nose up as a positive pitch', () => {
    const half = (10 * Math.PI) / 360;
    // turning -x towards +z is a positive turn about y
    expect(pitchOf([0, Math.sin(half), 0, Math.cos(half)])).toBeCloseTo(10);
    expect(pitchOf([0, 0, 1, 0])).toBeCloseTo(0);
  });
  it('joins batches in order', () => {
    const track = joined([packed([frame(0), frame(1)]), packed([frame(2)])]);
    expect([...track.t]).toEqual([0, 1, 2]);
    expect([...track.height]).toEqual([0, 2, 4]);
    expect(track.speed[0]).toBe(5);
    expect(track.attitude).toHaveLength(12);
    expect([...track.controls[1]]).toEqual([-0, -1, -2]);
  });
});

describe('root locus', () => {
  const mode = (name: Mode['name'], re: number, im: number): Mode => ({ name, re, im, wn: 1, zeta: 0, period: 1, half: 1, level: null, shape: [] });
  const parts: LocusPart[] = [
    { speed: 12, modes: [mode('shortPeriod', -9, 0), mode('shortPeriod', -5, 0), mode('spiral', 0.1, 0)] },
    { speed: 8, modes: [mode('shortPeriod', -4, 3), mode('spiral', 0.2, 0)] },
    { speed: 10, modes: [], error: { code: 'noTrim' } },
  ];
  it('follows a pair into two real roots and leaves a gap without trim', () => {
    const [up, down, spiral] = branches(parts, ['shortPeriod', 'spiral'], false);
    expect([up.x, up.y]).toEqual([[-4, NaN, -5], [3, NaN, 0]]);
    expect(down.x).toEqual([-4, NaN, -9]);
    expect(down.y[0]).toBe(-3);
    expect(spiral.color).toBe(1);
  });
});
