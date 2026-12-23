import { attribute, float, mix, normalView, positionViewDirection, smoothstep, uniform, vec3 } from 'three/tsl';
import * as THREE from 'three/webgpu';
import type { PlanePart } from '../engine/calls';
import { pressureColour } from './flow';
import { GREY as grey } from './plane';

const GREY = new THREE.Color(grey);

export class Skin {
  mesh: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardNodeMaterial>;
  private painted = uniform(0);
  private faded = uniform(0);
  private back = uniform(new THREE.Color());
  private cp: THREE.BufferAttribute;

  constructor(parts: PlanePart[]) {
    const count = parts.reduce((n, p) => n + p.positions.length, 0);
    const position = new Float32Array(count);
    const normal = new Float32Array(count);
    const index = new Uint32Array(parts.reduce((n, p) => n + p.indices.length, 0));
    let v = 0;
    let i = 0;
    for (const p of parts) {
      position.set(p.positions, v);
      normal.set(p.normals, v);
      index.set(p.indices.map((k) => k + v / 3), i);
      v += p.positions.length;
      i += p.indices.length;
    }
    const g = new THREE.BufferGeometry();
    this.cp = new THREE.BufferAttribute(new Float32Array(count / 3), 1);
    g.setAttribute('position', new THREE.BufferAttribute(position, 3));
    g.setAttribute('normal', new THREE.BufferAttribute(normal, 3));
    g.setAttribute('cp', this.cp);
    g.setIndex(new THREE.BufferAttribute(index, 1));

    const material = new THREE.MeshStandardNodeMaterial({ roughness: 0.9, metalness: 0, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
    const facing = normalView.dot(positionViewDirection).abs();
    const colour = mix(vec3(GREY.r, GREY.g, GREY.b), pressureColour(float(attribute('cp', 'float'))), this.painted).mul(mix(0.6, 1, smoothstep(0, 0.6, facing)));
    material.colorNode = mix(colour, this.back, this.faded);
    this.mesh = new THREE.Mesh(g, material);
    this.mesh.castShadow = this.mesh.receiveShadow = true;
    this.mesh.frustumCulled = false;
  }

  set(cp: Float32Array | null) {
    this.painted.value = cp ? 1 : 0;
    if (!cp) return;
    this.cp.array.set(cp);
    this.cp.needsUpdate = true;
  }

  fade(amount: number, back: string) {
    this.faded.value = amount;
    this.back.value.set(back);
  }

  dispose() {
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
  }
}
