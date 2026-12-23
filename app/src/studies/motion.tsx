import { memo, useEffect, useLayoutEffect, useMemo } from 'react';
import * as THREE from 'three/webgpu';
import { useBalance } from '../aircraft/quick';
import type { PlanePoint } from '../engine/calls';
import { run } from '../engine/client';
import { errorText, useT } from '../i18n';
import { hash, type Io } from '../model/results';
import { aircraftOf, useProject } from '../model/store';
import type { Aircraft, Foil, Study } from '../model/types';
import { Button, Tabs } from '../ui/controls';
import { Field } from '../ui/Field';
import { clamp } from '../ui/format';
import { Plot as LivePlot, Plots, type Series } from '../ui/Plot';
import { createStore, useStore } from '../ui/store';
import { usePref, useTokens } from '../ui/theme';
import { useStage } from '../view/stage';
import './docks.css';
import { unnamed } from './polar';
import { define, useStudyRun } from './run';
import { between, packed, type Part, type Sheet, type Sweep, type SweepAnswer } from './sweep';
import { foilsOf } from './tasks';

type MotionStudy = Extract<Study, { kind: 'motion' }>;

export const motionView = createStore({ t: 0, playing: false });

async function steadyAt(aircraft: Aircraft, foils: Foil[], study: MotionStudy, sweep: Sweep, signal: AbortSignal) {
  let lo = Infinity;
  let hi = -Infinity;
  for (const a of sweep.alpha) {
    lo = Math.min(lo, a);
    hi = Math.max(hi, a);
  }
  if (!(hi > lo)) return null;
  const at = Array.from({ length: 5 }, (_, k) => lo + ((hi - lo) * k) / 4);
  const points: PlanePoint[] = [];
  for (const alpha of at) {
    points.push(await run('plane.solve', { aircraft, foils, condition: { alpha, beta: 0, speed: study.speed, air: study.air }, polars: [] }, { signal }));
  }
  return { CL: between(sweep.alpha, at, points.map((p) => p.CL)), Cm: between(sweep.alpha, at, points.map((p) => p.Cm)) };
}

define('motion', {
  manual: true,
  task(project, study: MotionStudy) {
    const found = aircraftOf(project, study.aircraft);
    if (!found) return null;
    const aircraft = unnamed(found);
    const foils = foilsOf(project, found);
    const bare = { ...study, id: '', name: '' };
    return {
      key: hash(['study.motion', aircraft, foils, bare]),
      slot: `study:${study.id}`,
      label: study.name,
      async run(io: Io<Part>): Promise<SweepAnswer> {
        const parts: Part[] = [];
        await run('motion.unsteady', { aircraft, foils, study: bare, polars: [] }, {
          signal: io.signal,
          onPart(p) {
            const part = p as Part;
            parts.push(part);
            io.part(part);
            if (part.frames.length) io.progress(part.frames[part.frames.length - 1].t, study.duration);
          },
        });
        const sweep = packed(parts);
        return { sweep, steady: await steadyAt(aircraft, foils, study, sweep, io.signal) };
      },
    };
  },
});

function useSweep(study: MotionStudy) {
  const r = useStudyRun<SweepAnswer, Part>(study);
  const arriving = r.state === 'running' && r.parts.length > 0;
  const sweep = useMemo(() => (arriving ? packed(r.parts) : r.value?.sweep), [arriving, r.parts, r.value]);
  return { r, arriving, sweep, steady: arriving ? null : r.value?.steady ?? null, end: sweep?.t.length ? sweep.t[sweep.t.length - 1] : 0 };
}

const Plot = memo(LivePlot);
const TIME = { label: 't', unit: 's' };
const LIFT = { label: 'C_L' };
const MOMENT = { label: 'C_m' };
const ANGLE = { label: 'α', unit: '°' };

export function MotionDock({ study }: { study: MotionStudy }) {
  const t = useT();
  const lang = usePref('lang');
  const view = useStore(motionView, (v) => v);
  const { r, arriving, sweep, steady, end } = useSweep(study);
  const stale = !arriving && r.stale;

  useEffect(() => {
    if (!view.playing) return;
    let last = performance.now();
    let id = requestAnimationFrame(function step(now) {
      const at = motionView.get().t + Math.max(0, now - last) / 1000;
      last = now;
      motionView.set({ t: Math.min(at, end), playing: at < end });
      if (at < end) id = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(id);
  }, [view.playing, end]);
  useEffect(() => () => motionView.set((v) => ({ ...v, playing: false })), []);

  const data = useMemo(() => {
    if (!sweep?.t.length) return null;
    const line = (y: Float32Array, name: string, color = 0, dash = false): Series => ({ name, x: sweep.t, y, color, dash, stale });
    return {
      lift: [line(sweep.CL, t('motion.unsteady')), ...(steady ? [line(steady.CL, t('motion.quasiSteady'), 5, true)] : [])],
      moment: [line(sweep.Cm, t('motion.unsteady')), ...(steady ? [line(steady.Cm, t('motion.quasiSteady'), 5, true)] : [])],
      angle: [line(sweep.alpha, '')],
    };
  }, [sweep, steady, stale, t('motion.unsteady'), t('motion.quasiSteady')]);
  const seek = useMemo(() => (at: number) => motionView.set({ t: clamp(at, 0, end), playing: false }), [end]);
  const cursor = arriving ? {} : { cursor: view.t, onCursor: seek };

  return (
    <>
      <Tabs value="plots" items={[{ value: 'plots', label: t('study.motion') }]} onChange={() => {}}>
        <Button disabled={!data || arriving} onClick={() => motionView.set((v) => ({ t: !v.playing && v.t >= end ? 0 : v.t, playing: !v.playing }))}>
          {t(view.playing ? 'st.pause' : 'st.play')}
        </Button>
        <span>t</span>
        <Field value={arriving ? end : view.t} disabled={!data || arriving} label={t('term.time')} unit="s" digits={2} step={0.01} min={0} max={end} onChange={seek} />
      </Tabs>
      <div className="dock-body">
        {r.state === 'failed' && !data && <div className="blank">{errorText(lang, r.error!.code, r.error!.values)}</div>}
        {r.state === 'idle' && !data && <div className="blank">{t('state.none')}</div>}
        {data && (
          <Plots>
            <Plot name={`${study.id}-CL`} x={TIME} y={LIFT} series={data.lift} {...cursor} />
            <Plot name={`${study.id}-Cm`} x={TIME} y={MOMENT} series={data.moment} {...cursor} />
            <Plot name={`${study.id}-alpha`} x={TIME} y={ANGLE} series={data.angle} {...cursor} />
          </Plots>
        )}
      </div>
    </>
  );
}

function grid(sheets: Sheet[]): Float32Array {
  const out: number[] = [];
  for (const s of sheets) {
    const rows = Math.floor(s.nodes.length / 3 / s.columns);
    const node = (r: number, c: number) => 3 * (r * s.columns + c);
    const seg = (a: number, b: number) => out.push(s.nodes[a], s.nodes[a + 1], s.nodes[a + 2], s.nodes[b], s.nodes[b + 1], s.nodes[b + 2]);
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < s.columns; c++) {
        if (c + 1 < s.columns) seg(node(r, c), node(r, c + 1));
        if (r + 1 < rows) seg(node(r, c), node(r + 1, c));
      }
    }
  }
  return Float32Array.from(out);
}

// The aircraft stays where it stands and moves as prescribed, its wake streams past it.
export function MotionOverlay({ study }: { study: MotionStudy }) {
  const stage = useStage();
  const tk = useTokens();
  const balance = useBalance(aircraftOf(useProject(), study.aircraft)).value;
  const view = useStore(motionView, (v) => v);
  const { arriving, sweep, end } = useSweep(study);
  const t = arriving ? end : view.t;

  const lines = useMemo(() => {
    const l = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicNodeMaterial({ transparent: true, opacity: 0.55 }));
    l.frustumCulled = false;
    return l;
  }, []);

  useLayoutEffect(() => {
    if (!stage) return;
    stage.scene.add(lines);
    return () => {
      stage.scene.remove(lines);
      stage.plane.quaternion.identity();
      stage.plane.position.set(0, 0, 0);
      stage.invalidate();
    };
  }, [stage, lines]);

  const wake = useMemo(() => sweep?.wakes.findLast((w) => w.t <= t + 1e-6) ?? sweep?.wakes[0], [sweep, t]);
  useLayoutEffect(() => {
    lines.visible = !!wake;
    if (!wake) return;
    lines.geometry.dispose();
    lines.geometry = new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(grid(wake.sheets), 3));
  }, [lines, wake]);

  useLayoutEffect(() => {
    (lines.material as THREE.LineBasicNodeMaterial).color.set(tk.accent);
    if (!stage || !sweep?.t.length || !wake) return;
    let i = 0;
    while (i + 1 < sweep.t.length && sweep.t[i + 1] <= wake.t + 1e-6) i++;
    const q = new THREE.Quaternion().fromArray(sweep.attitude, 4 * i);
    const p = new THREE.Vector3().fromArray(sweep.position, 3 * i);
    const nose = new THREE.Vector3(-1, 0, 0).applyQuaternion(new THREE.Quaternion().fromArray(sweep.attitude, 0));
    const heading = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), Math.PI - Math.atan2(nose.y, nose.x));
    const cg = new THREE.Vector3(...(balance?.cg ?? [0, 0, 0]));
    const turn = heading.clone().multiply(q);
    stage.plane.quaternion.copy(turn);
    stage.plane.position.copy(cg).sub(cg.clone().applyQuaternion(turn));
    lines.quaternion.copy(heading);
    lines.position.copy(cg).sub(p.applyQuaternion(heading));
    stage.invalidate();
  }, [stage, lines, sweep, wake, balance, tk]);
  return null;
}
