import * as THREE from 'three/webgpu';

export type Arrays = Record<string, Float32Array>;

// writes into the buffers that are there; new ones only when the number of vertices changed
export function fill(object: THREE.Mesh | THREE.LineSegments, arrays: Arrays, index?: Uint32Array) {
  const old = object.geometry;
  const same = Object.entries(arrays).every(([name, a]) => old.getAttribute(name)?.array.length === a.length)
    && (index?.length ?? 0) === (old.index?.array.length ?? 0);
  object.visible = arrays.position.length > 0;
  if (!object.visible) return;
  if (!same) {
    const g = new THREE.BufferGeometry();
    for (const [name, a] of Object.entries(arrays)) g.setAttribute(name, new THREE.BufferAttribute(a.slice(), 3));
    if (index) g.setIndex(new THREE.BufferAttribute(index.slice(), 1));
    object.geometry = g;
    old.dispose();
    return;
  }
  for (const [name, a] of Object.entries(arrays)) {
    const b = old.getAttribute(name) as THREE.BufferAttribute;
    b.array.set(a);
    b.needsUpdate = true;
  }
  if (index && old.index) {
    old.index.array.set(index);
    old.index.needsUpdate = true;
  }
  old.boundingSphere = null;
  old.boundingBox = null;
}
