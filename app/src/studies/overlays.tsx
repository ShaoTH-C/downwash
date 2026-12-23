import { useLayoutEffect, useMemo } from 'react';
import * as THREE from 'three/webgpu';
import { useBalance, useShape } from '../aircraft/quick';
import { Sym } from '../aircraft/Sym';
import type { PlanePoint } from '../engine/calls';
import { useT } from '../i18n';
import { call, useTask } from '../model/results';
import { aircraftOf, useProject } from '../model/store';
import type { Study, Vec3 } from '../model/types';
import { Value } from '../ui/controls';
import { Field } from '../ui/Field';
import { cx, fmt } from '../ui/format';
import { useStore } from '../ui/store';
import { useTokens } from '../ui/theme';
import { Ribbon } from '../view/loads';
import { useStage, type Stage } from '../view/stage';
import { flightView, type FlightAnswer } from './flight';
import { modeMotion } from './modeMotion';
import { modesView, type ModesAnswer } from './modes';
import { polarView } from './polar';
import { useStudyRun } from './run';
import { foilsOf } from './tasks';
import type { Track } from './track';
import { useWingPolars } from './wing';

type Of<K extends Study['kind']> = Extract<Study, { kind: K }>;

function useCg(aircraftId: string): Vec3 {
  const balance = useBalance(aircraftOf(useProject(), aircraftId)).value;
  return useMemo<Vec3>(() => balance?.cg ?? [0, 0, 0], [balance]);
}

function pose(stage: Stage, cg: THREE.Vector3, q: THREE.Quaternion, d: THREE.Vector3) {
  stage.plane.quaternion.copy(q);
  stage.plane.position.copy(cg).add(d).sub(cg.clone().applyQuaternion(q));
}

function rest(stage: Stage) {
  stage.plane.quaternion.identity();
  stage.plane.position.set(0, 0, 0);
  stage.invalidate();
}

// The lift along the span at the angle chosen in the plots, at the speed the study flies there.
export function PolarOverlay({ study }: { study: Of<'polar'> }) {
  const t = useT();
  const stage = useStage();
  const tk = useTokens();
  const project = useProject();
  const aircraft = aircraftOf(project, study.aircraft);
  const { alpha } = useStore(polarView, (v) => v);
  const run = useStudyRun<PlanePoint[], PlanePoint>(study);
  const points = run.value ?? run.parts;
  const near = points.reduce<PlanePoint | undefined>((a, p) => (!a || Math.abs(p.alpha - alpha) < Math.abs(a.alpha - alpha) ? p : a), undefined);
  const speed = study.mode === 'speed' || !near ? study.speed : near.speed;
  const foils = useMemo(() => (aircraft ? foilsOf(project, aircraft) : []), [project.foils, aircraft]);
  const polars = useWingPolars(study.viscous ? aircraft : undefined, speed, study.air, study.ncrit);
  const { beta, air, viscous, ncrit } = study;
  // a trimmed study flies with the elevator its nearest point found
  const controls = study.mode === 'trim' ? near?.controls : undefined;
  const solve = useTask(useMemo(
    () => (aircraft ? call('plane.solve', { aircraft, foils, condition: { alpha, beta, speed, air, viscous, ncrit, controls }, polars }, { urgent: true, slot: 'polar.view' }) : null),
    [aircraft, foils, alpha, speed, beta, air, viscous, ncrit, controls, polars],
  ));
  const shape = useShape(aircraft).value;
  const ribbon = useMemo(() => new Ribbon(), []);

  useLayoutEffect(() => {
    if (!stage) return;
    stage.plane.add(ribbon.group);
    return () => {
      stage.plane.remove(ribbon.group);
      stage.invalidate();
    };
  }, [stage, ribbon]);
  useLayoutEffect(() => () => ribbon.dispose(), [ribbon]);

  const strips = solve.value?.strips;
  const old = solve.stale;
  useLayoutEffect(() => {
    ribbon.group.visible = !!strips && !!shape;
    if (strips && shape) ribbon.set(strips, (0.13 * shape.span) / shape.mac, old ? tk.faint : tk.accent, old ? tk.faint : tk.error);
    stage?.invalidate();
  }, [stage, ribbon, strips, shape, tk, old]);

  const v = solve.value;
  return (
    <div className="quick">
      <label>{t('term.alpha')}</label>
      <Field value={alpha} onChange={(a) => polarView.set({ alpha: a })} step={0.1} digits={1} min={study.alpha.from} max={study.alpha.to} unit="°" label={t('term.alpha')} />
      <label>{t('term.speed')}</label>
      <Value value={speed} digits={1} unit="m/s" />
      {v && (
        <dl className={cx('wide', solve.stale && 'stale')}>
          <div><dt><Sym text="C_L" /></dt><dd>{fmt(v.CL, 3)}</dd></div>
          <div><dt><Sym text="C_D" /></dt><dd>{fmt(v.CD, 4)}</dd></div>
          <div><dt><Sym text="C_m" /></dt><dd>{fmt(v.Cm, 3)}</dd></div>
          <div><dt>L/D</dt><dd>{v.CD > 0 ? fmt(v.CL / v.CD, 1) : ''}</dd></div>
        </dl>
      )}
    </div>
  );
}

export function ModeOverlay({ study }: { study: Of<'modes'> }) {
  const stage = useStage();
  const cg = useCg(study.aircraft);
  const { mode: chosen } = useStore(modesView, (v) => v);
  const answer = useStudyRun<ModesAnswer>(study).value;
  const mode = answer?.modes[chosen];
  const speed = answer?.trim.speed ?? study.speed;
  const span = useShape(aircraftOf(useProject(), study.aircraft)).value?.span ?? 1;

  useLayoutEffect(() => {
    if (!stage || !mode) return;
    const motion = modeMotion(mode, speed, span);
    const centre = new THREE.Vector3(...cg);
    const stop = stage.animate((time) => {
      const m = motion.at(time);
      pose(stage, centre, new THREE.Quaternion().setFromEuler(new THREE.Euler(-m.roll, m.pitch, -m.yaw, 'ZYX')), new THREE.Vector3(...m.way));
    });
    return () => {
      stop();
      rest(stage);
    };
  }, [stage, mode, cg, span, speed]);
  return null;
}

function sample(track: Track, t: number) {
  const n = track.t.length;
  let i = 0;
  let j = n - 1;
  while (j - i > 1) {
    const m = (i + j) >> 1;
    if (track.t[m] <= t) i = m;
    else j = m;
  }
  const f = j > i && track.t[j] > track.t[i] ? Math.min(1, Math.max(0, (t - track.t[i]) / (track.t[j] - track.t[i]))) : 0;
  const q = new THREE.Quaternion().fromArray(track.attitude, 4 * i).slerp(new THREE.Quaternion().fromArray(track.attitude, 4 * j), f);
  const p = new THREE.Vector3().fromArray(track.position, 3 * i).lerp(new THREE.Vector3().fromArray(track.position, 3 * j), f);
  return { q, p };
}

const TICK = 0.04;

// The flight seen from beside the aircraft: it stays where it stands and turns, the path it flies moves past it.
export function FlightOverlay({ study }: { study: Of<'flight'> }) {
  const stage = useStage();
  const tk = useTokens();
  const cg = useCg(study.aircraft);
  const { t } = useStore(flightView, (v) => v);
  const run = useStudyRun<FlightAnswer, Track>(study);
  const track = run.value?.track;

  const [path, ticks] = useMemo(() => {
    const material = new THREE.LineBasicNodeMaterial({ transparent: true, opacity: 0.9 });
    const line = new THREE.Line(new THREE.BufferGeometry(), material);
    const marks = new THREE.LineSegments(new THREE.BufferGeometry(), material);
    line.frustumCulled = marks.frustumCulled = false;
    line.add(marks);
    return [line, marks];
  }, []);

  useLayoutEffect(() => {
    if (!stage) return;
    stage.scene.add(path);
    return () => {
      stage.scene.remove(path);
      rest(stage);
    };
  }, [stage, path]);

  // earth axes turned about the vertical so that the flight starts with the nose where the drawing has it
  const heading = useMemo(() => {
    if (!track?.t.length) return new THREE.Quaternion();
    const nose = new THREE.Vector3(-1, 0, 0).applyQuaternion(new THREE.Quaternion().fromArray(track.attitude, 0));
    return new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), Math.PI - Math.atan2(nose.y, nose.x));
  }, [track]);

  useLayoutEffect(() => {
    path.visible = !!track?.t.length;
    if (!track?.t.length) return;
    path.geometry.dispose();
    path.geometry = new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(track.position, 3));
    // a mark every metre, or a path sliding along itself shows no motion
    const marks: number[] = [];
    let last: [number, number, number] | null = null;
    for (let i = 0; i < track.t.length; i++) {
      const [x, y, z] = [track.position[3 * i], track.position[3 * i + 1], track.position[3 * i + 2]];
      if (last && Math.hypot(x - last[0], y - last[1], z - last[2]) < 1) continue;
      last = [x, y, z];
      marks.push(x, y, z - TICK, x, y, z + TICK);
    }
    ticks.geometry.dispose();
    ticks.geometry = new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(Float32Array.from(marks), 3));
  }, [path, ticks, track]);

  useLayoutEffect(() => {
    (path.material as THREE.LineBasicNodeMaterial).color.set(tk.accent);
    stage?.invalidate();
  }, [path, tk, stage]);

  useLayoutEffect(() => {
    if (!stage || !track?.t.length) return;
    const { q, p } = sample(track, t);
    const centre = new THREE.Vector3(...cg);
    pose(stage, centre, heading.clone().multiply(q), new THREE.Vector3());
    path.quaternion.copy(heading);
    path.position.copy(centre).sub(p.applyQuaternion(heading));
    stage.invalidate();
  }, [stage, track, t, cg, heading, path]);
  return null;
}
