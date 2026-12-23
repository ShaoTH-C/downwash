import type { Control, Station } from '../model/types';

export interface Wing {
  mirrored: boolean;
  stations: Station[];
  controls: Control[];
}

export interface Planform {
  span: number;
  chord: number;
  taper: number;
  sweep: number;
  dihedral: number;
  twist: number;
}

const RAD = Math.PI / 180;

function ends(w: Wing): [Station, Station] {
  return [w.stations[0], w.stations[w.stations.length - 1]];
}

function place(w: Wing): (s: Station) => number {
  const [a, b] = ends(w);
  return (s) => (b.y === a.y ? 0 : (s.y - a.y) / (b.y - a.y));
}

function slope(w: Wing): number {
  const [a, b] = ends(w);
  return b.y === a.y ? 0 : (b.offset + b.chord / 4 - a.offset - a.chord / 4) / (b.y - a.y);
}

function each(w: Wing, fn: (s: Station) => Partial<Station>): Wing {
  return { ...w, stations: w.stations.map((s) => ({ ...s, ...fn(s) })) };
}

export function planform(w: Wing): Planform {
  const [a, b] = ends(w);
  return {
    span: b.y * (w.mirrored ? 2 : 1), chord: a.chord, taper: b.chord / a.chord,
    sweep: Math.atan(slope(w)) / RAD, dihedral: a.dihedral, twist: b.twist,
  };
}

export function setSpan(w: Wing, span: number): Wing {
  const k = span / planform(w).span;
  return {
    ...each(w, (s) => ({ y: s.y * k })),
    controls: w.controls.map((c) => ({ ...c, from: c.from * k, to: c.to * k })),
  };
}

export function setChord(w: Wing, chord: number): Wing {
  const k = chord / w.stations[0].chord;
  return each(w, (s) => ({ chord: s.chord * k, offset: s.offset * k }));
}

// the quarter chord line stays where it is
export function setTaper(w: Wing, taper: number): Wing {
  const [a, b] = ends(w);
  const at = place(w);
  const from = b.chord - a.chord;
  const to = a.chord * taper - a.chord;
  return each(w, (s) => {
    const share = Math.abs(from) < 1e-9 * a.chord ? at(s) : (s.chord - a.chord) / from;
    const chord = a.chord + share * to;
    return { chord, offset: s.offset + (s.chord - chord) / 4 };
  });
}

export function setSweep(w: Wing, sweep: number): Wing {
  const y0 = w.stations[0].y;
  const d = Math.tan(sweep * RAD) - slope(w);
  return each(w, (s) => ({ offset: s.offset + (s.y - y0) * d }));
}

export function setDihedral(w: Wing, dihedral: number): Wing {
  const d = dihedral - w.stations[0].dihedral;
  return each(w, (s) => ({ dihedral: s.dihedral + d }));
}

export function setTwist(w: Wing, twist: number): Wing {
  const at = place(w);
  const d = twist - ends(w)[1].twist;
  return each(w, (s) => ({ twist: s.twist + at(s) * d }));
}

export const setters: Record<keyof Planform, (w: Wing, v: number) => Wing> = {
  span: setSpan, chord: setChord, taper: setTaper, sweep: setSweep, dihedral: setDihedral, twist: setTwist,
};

// between this station and the next, or one more panel at the tip
export function addStation(stations: Station[], after: number): Station[] {
  const a = stations[after];
  const b = stations[after + 1];
  const made = b
    ? { ...a, y: (a.y + b.y) / 2, chord: (a.chord + b.chord) / 2, offset: (a.offset + b.offset) / 2, twist: (a.twist + b.twist) / 2 }
    : { ...a, y: 2 * a.y - stations[after - 1].y };
  return [...stations.slice(0, after + 1), made, ...stations.slice(after + 1)];
}
