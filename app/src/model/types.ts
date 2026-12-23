// The project document. crates/model/src/lib.rs has the same types, crates/model/fixtures keeps the two in step.

export type Id = string;
export type Vec3 = [number, number, number];

export interface Project {
  format: 'downwash';
  version: 1;
  name: string;
  foils: Foil[];
  aircraft: Aircraft[];
  studies: Study[];
}

/** Chord 1, nose at (0, 0). Points run from the upper trailing edge around the nose to the lower one. */
export interface Foil {
  id: Id;
  name: string;
  base: FoilBase;
  edits: FoilEdit[];
}

export type FoilBase =
  | { kind: 'naca'; code: string }
  | { kind: 'points'; points: [number, number][]; file?: string }
  | { kind: 'spline'; upper: [number, number][]; lower: [number, number][] }
  | { kind: 'blend'; a: Id; b: Id; t: number };

/** Applied in order. Lengths are fractions of the chord, angles degrees. */
export type FoilEdit =
  | { op: 'thickness'; max: number; at?: number }
  | { op: 'camber'; max: number; at?: number }
  | { op: 'noseRadius'; factor: number; blend: number }
  | { op: 'trailingGap'; gap: number; blend: number }
  | { op: 'flap'; x: number; y: number; angle: number }
  | { op: 'noseFlap'; x: number; y: number; angle: number }
  | { op: 'smooth'; amount: number };

export interface Aircraft {
  id: Id;
  name: string;
  surfaces: Surface[];
  bodies: Body[];
  masses: Mass[];
  measured?: { mass?: number; cg?: Vec3; inertia?: [number, number, number, number] };
}

export interface Surface {
  id: Id;
  name: string;
  role: 'wing' | 'tail' | 'fin';
  position: Vec3;
  incidence: number;
  mirrored: boolean;
  stations: Station[];
  controls: Control[];
  mesh?: { chordwise: number; spanwise: number };
  mass: number;
}

/** y runs along the surface, twist turns about the quarter chord, dihedral belongs to the panel that starts here */
export interface Station {
  y: number;
  chord: number;
  offset: number;
  dihedral: number;
  twist: number;
  foil: Id;
}

export type ControlRole = 'flap' | 'aileron' | 'elevator' | 'rudder';

export interface Control {
  id: Id;
  role: ControlRole;
  from: number;
  to: number;
  hinge: number;
  deflection: number;
  limits: [number, number];
}

export interface Body {
  id: Id;
  name: string;
  position: Vec3;
  sections: BodySection[];
  mass: number;
}

export interface BodySection {
  x: number;
  z: number;
  width: number;
  height: number;
  square: number;
}

export interface Mass {
  id: Id;
  name: string;
  mass: number;
  position: Vec3;
}

export interface Air {
  density: number;
  viscosity: number;
}

export interface Range {
  from: number;
  to: number;
  step: number;
}

export interface Wave {
  amplitude: number;
  frequency: number;
}

export interface Input {
  control: ControlRole;
  shape: 'step' | 'pulse' | 'doublet' | 'sine';
  at: number;
  duration: number;
  size: number;
}

export type Wind =
  | { kind: 'gust'; direction: 'up' | 'side' | 'head'; size: number; length: number; at: number }
  | { kind: 'turbulence'; size: number; scale: number; seed: number };

export type Subject = { kind: 'aircraft'; id: Id } | { kind: 'section'; id: Id; chord: number };

interface Named {
  id: Id;
  name: string;
}

export type Study =
  | (Named & { kind: 'section'; foil: Id; reynolds: number[]; mach: number; ncrit: number; trip: [number, number]; alpha: Range })
  | (Named & {
    kind: 'polar'; aircraft: Id; mode: 'speed' | 'level' | 'trim'; speed: number; alpha: Range; beta: number;
    method: 'lattice' | 'panels'; viscous: boolean; ncrit: number; air: Air;
  })
  | (Named & { kind: 'modes'; aircraft: Id; speed: number; air: Air })
  | (Named & {
    kind: 'flight'; aircraft: Id; speed: number; duration: number; model: 'linear' | 'lattice' | 'wake';
    inputs: Input[]; wind: Wind[]; air: Air;
  })
  | (Named & {
    kind: 'motion'; aircraft: Id; speed: number; alpha: number; pitch: Wave | null; plunge: Wave | null; wind: Wind[];
    duration: number; air: Air;
  })
  | (Named & {
    kind: 'tunnel'; subject: Subject; speed: number; alpha: number; beta: number; quality: number; half: boolean;
    pitch: Wave | null; wind: Wind[]; air: Air;
  });
