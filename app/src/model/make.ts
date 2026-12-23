import type { Draft } from 'immer';
import { allIds, freeName, uid } from './store';
import type { Air, Aircraft, Body, Foil, Project, Study, Surface } from './types';

export const AIR: Air = { density: 1.225, viscosity: 1.4607e-5 };

export function addFoil(p: Draft<Project>, code = '0012'): Foil {
  const foil: Foil = { id: uid('foil', allIds(p)), name: freeName(`NACA ${code}`, p.foils.map((f) => f.name)), base: { kind: 'naca', code }, edits: [] };
  p.foils.push(foil);
  return foil;
}

function someFoil(p: Draft<Project>): string {
  return (p.foils[0] ?? addFoil(p, '2412')).id;
}

export function addSurface(p: Draft<Project>, a: Draft<Aircraft>, role: Surface['role'], name: string): Surface {
  const foil = someFoil(p);
  const id = uid(role, allIds(p));
  const taken = a.surfaces.map((s) => s.name);
  const shapes: Record<Surface['role'], Omit<Surface, 'id' | 'name'>> = {
    wing: {
      role, position: [0, 0, 0], incidence: 2, mirrored: true, mass: 0.3, controls: [],
      stations: [{ y: 0, chord: 0.2, offset: 0, dihedral: 3, twist: 0, foil }, { y: 0.8, chord: 0.14, offset: 0.02, dihedral: 3, twist: 0, foil }],
    },
    tail: {
      role, position: [0.7, 0, 0], incidence: 0, mirrored: true, mass: 0.04,
      controls: [{ id: uid('elevator', allIds(p)), role: 'elevator', from: 0, to: 0.22, hinge: 0.65, deflection: 0, limits: [-25, 25] }],
      stations: [{ y: 0, chord: 0.1, offset: 0, dihedral: 0, twist: 0, foil }, { y: 0.22, chord: 0.075, offset: 0.015, dihedral: 0, twist: 0, foil }],
    },
    fin: {
      role, position: [0.7, 0, 0], incidence: 0, mirrored: false, mass: 0.03,
      controls: [{ id: uid('rudder', allIds(p)), role: 'rudder', from: 0, to: 0.2, hinge: 0.6, deflection: 0, limits: [-25, 25] }],
      stations: [{ y: 0, chord: 0.12, offset: 0, dihedral: 90, twist: 0, foil }, { y: 0.2, chord: 0.08, offset: 0.04, dihedral: 90, twist: 0, foil }],
    },
  };
  const surface: Surface = { id, name: freeName(name, taken), ...shapes[role] };
  a.surfaces.push(surface);
  return surface;
}

export function addBody(p: Draft<Project>, a: Draft<Aircraft>, name: string): Body {
  const body: Body = {
    id: uid('body', allIds(p)), name: freeName(name, a.bodies.map((b) => b.name)), position: [-0.2, 0, -0.02], mass: 0.15,
    sections: [
      { x: 0, z: 0, width: 0.004, height: 0.004, square: 2 },
      { x: 0.15, z: 0, width: 0.06, height: 0.07, square: 2.4 },
      { x: 0.5, z: 0.01, width: 0.04, height: 0.045, square: 2.2 },
      { x: 1, z: 0.02, width: 0.014, height: 0.014, square: 2 },
    ],
  };
  a.bodies.push(body);
  return body;
}

export function addAircraft(p: Draft<Project>, name: string, wing: string): Aircraft {
  const aircraft: Aircraft = { id: uid('aircraft', allIds(p)), name: freeName(name, p.aircraft.map((a) => a.name)), surfaces: [], bodies: [], masses: [] };
  p.aircraft.push(aircraft);
  const draft = p.aircraft[p.aircraft.length - 1];
  addSurface(p, draft, 'wing', wing);
  return draft;
}

export function addStudy(p: Draft<Project>, kind: Study['kind'], name: string): Study | null {
  const id = uid('s', allIds(p));
  const named = { id, name: freeName(name, p.studies.map((s) => s.name)) };
  const aircraft = p.aircraft[0]?.id ?? '';
  if (kind !== 'section' && !aircraft) return null;
  const air = { ...AIR };
  const speed = 12;
  let study: Study;
  switch (kind) {
    case 'section':
      study = { ...named, kind, foil: someFoil(p), reynolds: [100000, 200000, 400000], mach: 0, ncrit: 9, trip: [1, 1], alpha: { from: -5, to: 15, step: 0.5 } };
      break;
    case 'polar':
      study = { ...named, kind, aircraft, mode: 'level', speed, alpha: { from: -3, to: 14, step: 0.5 }, beta: 0, method: 'lattice', viscous: true, ncrit: 9, air };
      break;
    case 'modes':
      study = { ...named, kind, aircraft, speed, air };
      break;
    case 'flight':
      study = { ...named, kind, aircraft, speed, duration: 12, model: 'lattice', inputs: [{ control: 'elevator', shape: 'doublet', at: 1, duration: 0.8, size: 3 }], wind: [], air };
      break;
    case 'motion':
      study = { ...named, kind, aircraft, speed, alpha: 4, pitch: { amplitude: 4, frequency: 2 }, plunge: null, wind: [], duration: 2, air };
      break;
    case 'tunnel':
      study = { ...named, kind, subject: { kind: 'aircraft', id: aircraft }, speed, alpha: 6, beta: 0, quality: 2, half: true, pitch: null, wind: [], air };
      break;
  }
  p.studies.push(study);
  return study;
}
