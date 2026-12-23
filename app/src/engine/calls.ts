import type { Air, Aircraft, Foil, Input, Project, Range, Study, Vec3 } from '../model/types';

export type Pts = [number, number][];

export interface FoilShape {
  points: Float64Array;
  camber: Float64Array;
  thickness: [max: number, at: number];
  camberMax: [max: number, at: number];
  noseRadius: number;
  gap: number;
  trailingAngle: number;
  area: number;
  key: string;
}

export interface PolarPoint {
  alpha: number;
  cl: number;
  cd: number;
  cdp: number;
  cm: number;
  xtr: [number, number];
  ok: boolean;
}

export interface Polar {
  reynolds: number;
  mach: number;
  ncrit: number;
  estimated: boolean;
  points: PolarPoint[];
}

// along one surface or the wake: displacement and momentum thickness, shape factor, skin friction, amplification
export type Layer = Record<'x' | 'y' | 'cp' | 'cpInviscid' | 'delta' | 'theta' | 'h' | 'cf' | 'n', Float64Array>;

// x and cp run from the upper trailing edge around the nose
export interface SectionPoint extends PolarPoint {
  x: Float64Array;
  cp: Float64Array;
  cpInviscid: Float64Array;
  upper: Layer;
  lower: Layer;
  wake: Layer;
}

export interface SectionOp {
  points: Pts;
  reynolds: number;
  mach: number;
  ncrit: number;
  trip: [number, number];
}

export interface PlanePart {
  id: string;
  kind: 'surface' | 'body' | 'control';
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  hinge?: [Vec3, Vec3];
  // controls that turn this part, with the sign of their angle here
  moves?: [string, number][];
}

export interface PlaneShape {
  parts: PlanePart[];
  stations: Float32Array;
  area: number;
  span: number;
  mac: number;
  macAt: Vec3;
  aspect: number;
  taper: number;
  sweep: number;
  wetted: number;
  volume: number;
}

export interface StripArrays {
  surface: Uint8Array;
  y: Float32Array;
  at: Float32Array;
  chord: Float32Array;
  width?: Float32Array;
  cl: Float32Array;
  cd: Float32Array;
  cm: Float32Array;
  alphaI: Float32Array;
  reynolds: Float32Array;
  xtr: Float32Array;
  stalled: Uint8Array;
}

export interface PlanePoint {
  alpha: number;
  beta: number;
  speed: number;
  CL: number;
  CD: number;
  CDi: number;
  CDv: number;
  CY: number;
  Cl: number;
  Cm: number;
  Cn: number;
  e: number;
  controls: Record<string, number>;
  stalled: number;
  ok: boolean;
  note?: string;
  strips?: StripArrays;
  panels?: { corners: Float32Array; dcp: Float32Array };
  surface?: { positions: Float32Array; normals: Float32Array; indices: Uint32Array; cp: Float32Array };
}

export interface Condition {
  alpha: number;
  beta: number;
  speed: number;
  air: Air;
  controls?: Record<string, number>;
  // section polars in the strips, on unless switched off; without them the answer is there in a fraction of the time
  viscous?: boolean;
  ncrit?: number;
  method?: 'lattice' | 'panels';
}

export interface SectionPolarRef {
  foil: string;
  flap: number;
  polar: Polar;
}

export interface PolarNeed {
  foil: string;
  flap: number;
  reynolds: number;
  alpha: Range;
}

export interface Balance {
  mass: number;
  cg: Vec3;
  inertia: [number, number, number, number];
  neutralPoint: number;
  staticMargin: number;
}

export interface Mode {
  name: 'shortPeriod' | 'phugoid' | 'roll' | 'dutchRoll' | 'spiral' | 'other';
  re: number;
  im: number;
  wn: number;
  zeta: number;
  period: number;
  half: number;
  level: 1 | 2 | 3 | null;
  shape: number[];
}

export interface Modes {
  trim: { alpha: number; elevator: number; gamma: number; speed: number };
  derivatives: Record<string, number>;
  modes: Mode[];
}

export interface FlightFrame {
  t: number;
  position: Vec3;
  attitude: [number, number, number, number];
  velocity: Vec3;
  rates: Vec3;
  alpha: number;
  beta: number;
  controls: number[];
  load: number;
  CL: number;
  CD: number;
}

export interface LocusPart {
  speed: number;
  modes: Mode[];
  trim?: Modes['trim'];
  error?: { code: string };
}

export interface LinearResponse extends Record<'u' | 'w' | 'q' | 'theta' | 'v' | 'p' | 'r' | 'phi', Float32Array> {
  step: number;
}

export type FileFormat = 'project' | 'xflr5' | 'avl' | 'stl' | 'selig' | 'lednicer';

// a whole project, or aircraft and sections to add; `missing` are sections an aircraft names without bringing them
export type Opened = { missing: string[]; notes: string[] } & (
  | { whole: true; project: Project }
  | { whole: false; project: { aircraft: Aircraft[]; foils: Foil[] } }
);

interface PlaneArgs {
  aircraft: Aircraft;
  foils: Foil[];
}

interface StudyArgs extends PlaneArgs {
  study: Study;
  polars: SectionPolarRef[];
}

export interface Calls {
  'foil.read': { args: { text: string }; result: { name: string; points: Pts; notes: string[] }; part: never };
  'foil.shape': { args: { foil: Foil; foils: Foil[] }; result: FoilShape; part: never };
  'foil.write': { args: { points: Pts; name: string; format: string }; result: string; part: never };
  'foil.fit': { args: { points: Pts; controls: number }; result: { upper: Pts; lower: Pts }; part: never };
  'section.estimate': { args: { points: Pts; reynolds: number[]; alpha: number[]; ncrit: number; trip: [number, number] }; result: Polar[]; part: never };
  'section.polar': { args: SectionOp & { alpha: Range }; result: Polar; part: PolarPoint };
  'section.point': { args: SectionOp & { alpha?: number; cl?: number }; result: SectionPoint; part: never };
  'section.inverse': { args: { points: Pts; alpha: number; cp: number[] }; result: { points: Pts }; part: never };
  'plane.shape': { args: PlaneArgs & { detail: number }; result: PlaneShape; part: never };
  'plane.solve': { args: PlaneArgs & { condition: Condition; polars: SectionPolarRef[] }; result: PlanePoint; part: never };
  'plane.polar': { args: StudyArgs; result: PlanePoint[]; part: PlanePoint };
  'plane.needs': { args: PlaneArgs & { study: Study }; result: PolarNeed[]; part: never };
  'motion.balance': { args: PlaneArgs; result: Balance; part: never };
  'motion.modes': { args: StudyArgs; result: Modes; part: never };
  'motion.locus': { args: StudyArgs & { speeds: number[] }; result: undefined; part: LocusPart };
  'motion.response': { args: StudyArgs & { inputs: Input[]; duration: number }; result: LinearResponse; part: never };
  'motion.flight': { args: StudyArgs; result: unknown; part: FlightFrame[] };
  'motion.unsteady': { args: StudyArgs; result: unknown; part: unknown };
  'file.open': { args: { name: string; text: string }; result: Opened; part: never };
  'file.save': { args: { project: Project; what: string; format: FileFormat }; result: { bytes: Uint8Array; notes: string[] }; part: never };
}

export type Fn = keyof Calls;
export type Args = { [F in Fn]: Calls[F]['args'] };
export type Result = { [F in Fn]: Calls[F]['result'] };
export type Part = { [F in Fn]: Calls[F]['part'] };

export const LONG: ReadonlySet<Fn> = new Set<Fn>(['section.polar', 'plane.polar', 'motion.locus', 'motion.flight', 'motion.unsteady']);
