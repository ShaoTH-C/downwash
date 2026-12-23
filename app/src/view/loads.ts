import * as THREE from 'three/webgpu';
import type { StripArrays } from '../engine/calls';
import { fill } from './buffers';
import { diverging } from './colour';

// a band on the quarter chord line, as high as cl c, and its frame
export class Ribbon {
  group = new THREE.Group();
  private band = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshBasicNodeMaterial({
    vertexColors: true, transparent: true, opacity: 0.28, side: THREE.DoubleSide, depthWrite: false,
  }));
  private frame = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicNodeMaterial({ vertexColors: true, transparent: true, opacity: 0.8 }));

  constructor() {
    this.band.frustumCulled = this.frame.frustumCulled = false;
    this.group.add(this.band, this.frame);
  }

  // height is metres per metre of cl c
  set(strips: StripArrays, height: number, colour: string, stalled: string) {
    const n = strips.y.length;
    const foot = Array.from({ length: n }, (_, i) => new THREE.Vector3().fromArray(strips.at, 3 * i));
    const near = (i: number, j: number) => (j >= 0 && j < n && strips.surface[j] === strips.surface[i] ? foot[j] : foot[i]);
    const head = foot.map((p, i) => {
      const along = near(i, i + 1).clone().sub(near(i, i - 1)).setX(0).normalize();
      return new THREE.Vector3(1, 0, 0).cross(along).multiplyScalar(strips.cl[i] * strips.chord[i] * height).add(p);
    });
    const colours = Array.from(strips.stalled, (s) => new THREE.Color(s ? stalled : colour));
    const band: number[] = [];
    const bandColour: number[] = [];
    const frame: number[] = [];
    const frameColour: number[] = [];
    const push = (to: number[], tint: number[], i: number, ...ps: THREE.Vector3[]) => {
      for (const p of ps) {
        to.push(p.x, p.y, p.z);
        tint.push(colours[i].r, colours[i].g, colours[i].b);
      }
    };
    for (let i = 0; i < n; i++) {
      push(frame, frameColour, i, foot[i], head[i]);
      if (i + 1 >= n || strips.surface[i + 1] !== strips.surface[i]) continue;
      const worse = strips.stalled[i + 1] ? i + 1 : i;
      push(band, bandColour, worse, foot[i], foot[i + 1], head[i + 1], foot[i], head[i + 1], head[i]);
      push(frame, frameColour, worse, head[i], head[i + 1]);
    }
    fill(this.band, { position: new Float32Array(band), color: new Float32Array(bandColour) });
    fill(this.frame, { position: new Float32Array(frame), color: new Float32Array(frameColour) });
  }

  dispose() {
    for (const o of [this.band, this.frame]) {
      o.geometry.dispose();
      o.material.dispose();
    }
  }
}

export class Panels {
  mesh = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshBasicNodeMaterial({ vertexColors: true, side: THREE.DoubleSide }));

  constructor() {
    this.mesh.frustumCulled = false;
  }

  set(corners: Float32Array, dcp: Float32Array, limit: number) {
    const color = new Float32Array(corners.length);
    const index = new Uint32Array(dcp.length * 6);
    for (let i = 0; i < dcp.length; i++) {
      const c = diverging(dcp[i] / limit);
      for (let k = 0; k < 4; k++) c.toArray(color, 12 * i + 3 * k);
      index.set([0, 1, 2, 0, 2, 3].map((k) => 4 * i + k), 6 * i);
    }
    fill(this.mesh, { position: corners, color }, index);
  }

  dispose() {
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
  }
}
