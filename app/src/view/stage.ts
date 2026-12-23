import { createContext, useContext } from 'react';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { mix, screenUV, uniform } from 'three/tsl';
import * as THREE from 'three/webgpu';
import { getGpu } from './gpu';

export interface Stage {
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  renderer: THREE.WebGPURenderer;
  device: GPUDevice | null;
  plane: THREE.Group;
  invalidate(): void;
  animate(fn: (t: number, dt: number) => void): () => void;
  onDraw(fn: () => void): () => void;
  toScreen(p: [number, number, number]): [x: number, y: number, inFront: boolean];
  fit(): void;
  // the camera frames this box in place of the aircraft
  focus(box: THREE.Box3 | null): void;
}

export const StageContext = createContext<Stage | null>(null);

export const StripContext = createContext<HTMLElement | null>(null);

export function useStage(): Stage | null {
  return useContext(StageContext);
}

const VIEWS: Record<string, [number, number, number]> = {
  1: [-1, 0, 0],
  2: [0, -1, 0],
  3: [1e-4, 0, 1],
  4: [-0.62, -0.6, 0.5],
};

const LIGHT = new THREE.Vector3(-0.45, -0.5, 1.2).normalize();

export class View implements Stage {
  scene = new THREE.Scene();
  camera = new THREE.PerspectiveCamera(26, 1, 0.01, 100);
  plane = new THREE.Group();
  renderer: THREE.WebGPURenderer;
  device: GPUDevice | null;
  onPick: (id: string) => void = () => {};
  rev = 0;

  private controls: OrbitControls;
  private key = new THREE.DirectionalLight(0xffffff, 2.3);
  private top = uniform(new THREE.Color());
  private bottom = uniform(new THREE.Color());
  private movers = new Set<(t: number, dt: number) => void>();
  private drawn = new Set<() => void>();
  private frame = 0;
  private last = 0;
  private ball = new THREE.Sphere();
  private box: THREE.Box3 | null = null;
  private hidden = false;
  private touched = false;
  private press: [number, number] | null = null;
  private sizes: ResizeObserver;
  private host: HTMLElement;

  constructor(host: HTMLElement, renderer: THREE.WebGPURenderer, device: GPUDevice | null) {
    this.host = host;
    this.renderer = renderer;
    this.device = device;
    const canvas = renderer.domElement;
    host.append(canvas);
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.setPixelRatio(Math.min(devicePixelRatio, 2));

    this.scene.backgroundNode = mix(this.top, this.bottom, screenUV.y);
    this.key.castShadow = true;
    this.key.shadow.mapSize.set(2048, 2048);
    this.key.shadow.radius = 2.5;
    this.scene.add(this.plane, this.key, this.key.target, new THREE.HemisphereLight(0xffffff, 0x8e97a5, 1.7));

    this.camera.up.set(0, 0, 1);
    this.camera.position.set(...VIEWS[4]);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.zoomToCursor = true;
    this.controls.addEventListener('change', () => this.invalidate());
    this.controls.addEventListener('start', () => (this.touched = true));
    canvas.addEventListener('pointerdown', (e) => (this.press = e.button === 0 ? [e.clientX, e.clientY] : null));
    canvas.addEventListener('pointerup', this.release);
    addEventListener('keydown', this.keydown);
    this.sizes = new ResizeObserver(() => this.resize());
    this.sizes.observe(host);
    this.resize();
  }

  dispose() {
    cancelAnimationFrame(this.frame);
    this.hidden = true;
    this.sizes.disconnect();
    removeEventListener('keydown', this.keydown);
    this.controls.dispose();
    this.renderer.domElement.remove();
    this.renderer.dispose();
  }

  invalidate() {
    if (!this.frame && !this.hidden) this.frame = requestAnimationFrame(this.draw);
  }

  animate(fn: (t: number, dt: number) => void) {
    this.movers.add(fn);
    this.invalidate();
    return () => void this.movers.delete(fn);
  }

  onDraw(fn: () => void) {
    this.drawn.add(fn);
    return () => void this.drawn.delete(fn);
  }

  hide(hidden: boolean) {
    if (hidden === this.hidden) return;
    this.hidden = hidden;
    cancelAnimationFrame(this.frame);
    this.frame = this.last = 0;
    this.invalidate();
  }

  paint(top: string, bottom: string) {
    this.top.value.set(top);
    this.bottom.value.set(bottom);
    this.invalidate();
  }

  toScreen(p: [number, number, number]): [number, number, boolean] {
    const v = new THREE.Vector3(...p).project(this.camera);
    return [((v.x + 1) / 2) * this.host.clientWidth, ((1 - v.y) / 2) * this.host.clientHeight, v.z < 1];
  }

  look(name: string) {
    this.camera.position.copy(this.controls.target).add(new THREE.Vector3(...VIEWS[name]));
    this.fit();
  }

  fit() {
    const pts = this.points();
    if (!pts.length) return;
    this.touched = false;
    const { camera, controls } = this;
    const back = camera.position.clone().sub(controls.target).normalize();
    const right = new THREE.Vector3().crossVectors(camera.up, back).normalize();
    const up = new THREE.Vector3().crossVectors(back, right);
    const tv = Math.tan((camera.fov * Math.PI) / 360) * 0.84;
    const th = tv * camera.aspect;
    // each side of the frustum pushed outwards until it touches a point
    let [l, r, b, t] = [Infinity, -Infinity, Infinity, -Infinity];
    for (const p of pts) {
      const [x, y, z] = [p.dot(right), p.dot(up), p.dot(back)];
      l = Math.min(l, x - z * th);
      r = Math.max(r, x + z * th);
      b = Math.min(b, y - z * tv);
      t = Math.max(t, y + z * tv);
    }
    const eye = Math.max((r - l) / (2 * th), (t - b) / (2 * tv));
    const mid = pts.reduce((a, p) => a + p.dot(back), 0) / pts.length;
    controls.target.copy(right).multiplyScalar((l + r) / 2).addScaledVector(up, (b + t) / 2).addScaledVector(back, mid);
    camera.position.copy(controls.target).addScaledVector(back, eye - mid);
    controls.update();
    this.invalidate();
  }

  focus(box: THREE.Box3 | null) {
    this.box = box;
    this.changed();
    this.fit();
  }

  // the aircraft has come to rest: a view the user never moved follows it when it grew out of the picture or shrank in it
  settle() {
    if (this.touched || this.box) return;
    this.camera.updateMatrixWorld();
    let far = 0;
    for (const p of this.points()) {
      p.project(this.camera);
      far = Math.max(far, Math.abs(p.x), Math.abs(p.y));
    }
    if (far > 0.95 || far < 0.65) this.fit();
  }

  // after the aircraft changed: light and first view follow its size
  changed() {
    this.rev++;
    const { key, ball } = this;
    new THREE.Box3().setFromPoints(this.points()).getBoundingSphere(ball);
    const cam = key.shadow.camera;
    cam.left = cam.bottom = -ball.radius;
    cam.right = cam.top = ball.radius;
    cam.near = 0.5 * ball.radius;
    cam.far = 3.5 * ball.radius;
    cam.updateProjectionMatrix();
    key.shadow.normalBias = ball.radius * 0.003;
    this.invalidate();
  }

  private points(): THREE.Vector3[] {
    const out: THREE.Vector3[] = [];
    if (this.box) {
      const { min, max } = this.box;
      for (const x of [min.x, max.x]) for (const y of [min.y, max.y]) for (const z of [min.z, max.z]) out.push(new THREE.Vector3(x, y, z));
      return out;
    }
    this.plane.updateMatrixWorld(true);
    const back = this.plane.matrixWorld.clone().invert();
    this.plane.traverse((o) => {
      if (!(o instanceof THREE.Mesh) || !o.userData.part) return;
      const a = o.geometry.attributes.position;
      for (let i = 0; i < a.count; i += 3) out.push(new THREE.Vector3().fromBufferAttribute(a, i).applyMatrix4(o.matrixWorld).applyMatrix4(back));
    });
    return out;
  }

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.host;
    if (!w || !h) return;
    this.renderer.setSize(w, h);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    if (!this.touched) this.fit();
    this.invalidate();
  }

  private draw = (t: number) => {
    this.frame = 0;
    const dt = this.last ? (t - this.last) / 1000 : 0;
    for (const fn of [...this.movers]) fn(t / 1000, dt);
    const centre = this.plane.localToWorld(this.ball.center.clone());
    this.key.target.position.copy(centre);
    this.key.position.copy(centre).addScaledVector(LIGHT, 2 * this.ball.radius);
    const far = this.camera.position.distanceTo(this.controls.target);
    this.camera.near = far * 0.02;
    this.camera.far = far * 60;
    this.camera.updateProjectionMatrix();
    this.renderer.render(this.scene, this.camera);
    this.renderer.domElement.dataset.rev = String(this.rev);
    for (const fn of [...this.drawn]) fn();
    this.last = this.movers.size ? t : 0;
    if (this.movers.size) this.invalidate();
  };

  private release = (e: PointerEvent) => {
    const from = this.press;
    this.press = null;
    if (!from || Math.hypot(e.clientX - from[0], e.clientY - from[1]) > 3) return;
    const r = this.host.getBoundingClientRect();
    const ray = new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2), this.camera);
    const hit = ray.intersectObjects(this.plane.children, true).find((h) => h.object.userData.part);
    if (hit) this.onPick(hit.object.userData.part as string);
  };

  private keydown = (e: KeyboardEvent) => {
    if (this.hidden || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.target instanceof Element && e.target.closest('input, select, textarea, [role=dialog]')) return;
    if (e.key in VIEWS) this.look(e.key);
    else if (e.key === 'f' || e.key === 'F') this.fit();
  };
}

export async function openView(host: HTMLElement): Promise<View> {
  const gpu = await getGpu();
  const renderer = new THREE.WebGPURenderer(gpu ? { device: gpu.device, antialias: true } : { forceWebGL: true, antialias: true });
  await renderer.init();
  return new View(host, renderer, gpu?.device ?? null);
}
