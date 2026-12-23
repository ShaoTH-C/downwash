import { mix, normalView, positionViewDirection, smoothstep, uniform } from 'three/tsl';
import * as THREE from 'three/webgpu';
import type { PlanePart, PlaneShape } from '../engine/calls';
import type { Aircraft } from '../model/types';
import { fill } from './buffers';

export const GREY = '#c6cbd2';

interface Item {
  mesh: THREE.Mesh;
  tint: { value: THREE.Color };
  owner: string;
}

function item(): Item {
  const tint = uniform(new THREE.Color(GREY));
  const m = new THREE.MeshStandardNodeMaterial({ roughness: 0.82, metalness: 0, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  const facing = normalView.dot(positionViewDirection).abs();
  m.colorNode = tint.mul(mix(0.55, 1, smoothstep(0, 0.6, facing)));
  const mesh = new THREE.Mesh(new THREE.BufferGeometry(), m);
  mesh.castShadow = mesh.receiveShadow = true;
  mesh.frustumCulled = false;
  mesh.matrixAutoUpdate = false;
  return { mesh, tint, owner: '' };
}

export function turn(part: PlanePart, aircraft: Aircraft): THREE.Matrix4 {
  const m = new THREE.Matrix4();
  if (!part.hinge || !part.moves) return m;
  const all = aircraft.surfaces.flatMap((s) => s.controls);
  const angle = part.moves.reduce((sum, [id, k]) => sum + k * (all.find((c) => c.id === id)?.deflection ?? 0), 0);
  const [a, b] = part.hinge.map((p) => new THREE.Vector3(...p));
  const axis = b.sub(a).normalize();
  return m.makeRotationAxis(axis, (angle * Math.PI) / 180)
    .premultiply(new THREE.Matrix4().makeTranslation(a))
    .multiply(new THREE.Matrix4().makeTranslation(-a.x, -a.y, -a.z));
}

function ownerOf(part: PlanePart, aircraft: Aircraft): string {
  if (part.kind !== 'control') return part.id;
  const id = part.moves?.[0]?.[0];
  return aircraft.surfaces.find((s) => s.controls.some((c) => c.id === id))?.id ?? '';
}

export const OUTLINE = 65;

// the outlines come for the right-hand side only; null while the shape is older than the station table
export function outlines(stations: Float32Array, aircraft: Aircraft): { id: string; position: number[] }[] | null {
  const count = aircraft.surfaces.reduce((n, s) => n + s.stations.length, 0);
  if (stations.length !== count * OUTLINE * 3) return null;
  let at = 0;
  return aircraft.surfaces.map((s) => {
    const out: number[] = [];
    for (let k = 0; k < s.stations.length; k++, at += OUTLINE * 3) {
      for (const side of s.mirrored ? [1, -1] : [1]) {
        for (let i = 0; i < OUTLINE - 1; i++) {
          for (const j of [i, i + 1]) out.push(stations[at + 3 * j], side * stations[at + 3 * j + 1], stations[at + 3 * j + 2]);
        }
      }
    }
    return { id: s.id, position: out };
  });
}

export class PlaneModel {
  group = new THREE.Group();
  private skin = new THREE.Group();
  private items = new Map<string, Item>();
  private lines = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicNodeMaterial({ vertexColors: true, transparent: true, opacity: 0.8 }));

  private ribs: { id: string; position: number[] }[] = [];

  constructor() {
    this.lines.frustumCulled = false;
    this.skin.name = 'skin';
    this.group.add(this.skin, this.lines);
  }

  set(shape: PlaneShape, aircraft: Aircraft) {
    const seen = new Set<string>();
    for (const part of shape.parts) {
      const name = `${part.kind}:${part.id}`;
      seen.add(name);
      let it = this.items.get(name);
      if (!it) {
        it = item();
        this.items.set(name, it);
        this.skin.add(it.mesh);
      }
      fill(it.mesh, { position: part.positions, normal: part.normals }, part.indices);
      it.owner = ownerOf(part, aircraft);
      it.mesh.userData = { part: it.owner, kind: part.kind };
      it.mesh.matrix.copy(turn(part, aircraft));
    }
    for (const [name, it] of this.items) {
      if (seen.has(name)) continue;
      this.skin.remove(it.mesh);
      it.mesh.geometry.dispose();
      (it.mesh.material as THREE.Material).dispose();
      this.items.delete(name);
    }
    this.ribs = outlines(shape.stations, aircraft) ?? this.ribs;
  }

  style(look: { selected: string | null; accent: string; line: string; lines: boolean; skin: boolean }) {
    const picked = new THREE.Color(GREY).lerp(new THREE.Color(look.accent), 0.2);
    for (const it of this.items.values()) {
      it.tint.value.copy(it.owner === look.selected ? picked : new THREE.Color(GREY));
      it.mesh.visible = look.skin || it.mesh.userData.kind === 'body';
    }
    const [plain, own] = [look.line, look.accent].map((c) => new THREE.Color(c).toArray());
    const colour = this.ribs.flatMap((r) => {
      const c = r.id === look.selected ? own : plain;
      return Array.from({ length: r.position.length }, (_, i) => c[i % 3]);
    });
    fill(this.lines, { position: new Float32Array(this.ribs.flatMap((r) => r.position)), color: new Float32Array(colour) });
    this.lines.visible &&= look.lines;
  }

  dispose() {
    for (const it of this.items.values()) {
      it.mesh.geometry.dispose();
      (it.mesh.material as THREE.Material).dispose();
    }
    this.lines.geometry.dispose();
    this.lines.material.dispose();
  }
}
