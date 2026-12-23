import { verdict, type Check as Finding } from 'tunnel';
import { Fragment, useLayoutEffect, useMemo, useState } from 'react';
import * as THREE from 'three/webgpu';
import { InStrip, Switch } from '../../aircraft/Scene';
import { Sym } from '../../aircraft/Sym';
import { useErrorText } from '../../aircraft/quick';
import type { PlanePart } from '../../engine/calls';
import { useT, type Key } from '../../i18n';
import { call, useTask } from '../../model/results';
import { aircraftOf, useRested } from '../../model/store';
import { Select, Tabs } from '../../ui/controls';
import { Field } from '../../ui/Field';
import { cx } from '../../ui/format';
import { Plot, Plots, type Line, type Series } from '../../ui/Plot';
import { createStore, useStore } from '../../ui/store';
import { DataTable } from '../../ui/Table';
import { useTokens } from '../../ui/theme';
import { FlowView, legend, PRESSURE, SPEED, type Axis, type Tone } from '../../view/flow';
import { Skin } from '../../view/skin';
import { useStage } from '../../view/stage';
import { define, useStudyRun } from '../run';
import { foilsOf } from '../tasks';
import { useWingPolars } from '../wing';
import { beat, flow, plankShape, pressure, tunnelTask, type Flow, type Sample, type TunnelStudy } from './task';

define('tunnel', { manual: true, task: tunnelTask });

const PERCENT = new Set(['blockage', 'drift']);
const CHORDS = new Set(['ahead', 'behind', 'time']);

function amount(id: Finding['id'], v: number | null) {
  if (v === null) return '';
  if (PERCENT.has(id)) return `${(100 * v).toFixed(1)} %`;
  if (id === 'relaxation') return v.toExponential(1);
  if (id === 'mach') return v.toFixed(3);
  return `${v.toFixed(id === 'wall' ? 0 : 1)}${CHORDS.has(id) ? ' c̄' : ''}`;
}

const TONE = { ok: 'inherit', open: 'var(--text2)', marginal: 'var(--warn)', bad: 'var(--error)' };

function Checks({ rows }: { rows: Finding[] }) {
  const t = useT();
  return (
    <div className="findings">
      <DataTable
        rows={rows}
        rowKey={(c) => c.id}
        columns={[
          { key: 'id', title: t('air.checks'), align: 'left', cell: (c) => <span>{t(`air.check.${c.id}`)}</span> },
          { key: 'value', title: t('air.value'), width: 110, cell: (c) => <span>{amount(c.id, c.value)}</span> },
          { key: 'limit', title: t('air.limit'), width: 110, cell: (c) => <span>{c.more ? '≥' : '≤'} {amount(c.id, c.ok)}</span> },
          { key: 'state', title: t('air.state'), width: 100, align: 'left', cell: (c) => <span style={{ color: TONE[c.state] }}>{t(`air.state.${c.state}`)}</span> },
        ]}
      />
    </div>
  );
}

function joined(parts: Sample[]): Sample | undefined {
  const last = parts[parts.length - 1];
  return last && { ...last, t: parts.flatMap((p) => p.t), CL: parts.flatMap((p) => p.CL), CD: parts.flatMap((p) => p.CD), Cm: parts.flatMap((p) => p.Cm) };
}

function runningMean(v: number[], from: number) {
  let sum = 0;
  return v.map((x, i) => (i < from ? NaN : (sum += x) / (i - from + 1)));
}

export function TunnelDock({ study }: { study: TunnelStudy }) {
  const t = useT();
  const [tab, setTab] = useState<'forces' | 'checks'>('forces');
  const run = useStudyRun<Sample, Sample>(study);
  const words = useErrorText(run);
  const live = useMemo(() => joined(run.parts), [run.parts]);
  const running = run.state === 'running';
  const data = running ? live : run.value;
  const now = useStore(flow, (f) => f);
  const old = !running && run.stale;
  // the curves can be right again after an undo while the flow is still the later one
  const stale = !!data && !running && (old || (now?.study === study.id && now.key !== run.key));
  const rest = useRested();
  const aircraft = study.subject.kind === 'aircraft' ? aircraftOf(rest, study.subject.id) : undefined;
  const { alpha, beta, speed, air } = study;
  const polars = useWingPolars(aircraft, speed, air);
  const lattice = useTask(useMemo(
    () => (aircraft ? call('plane.solve', { aircraft, foils: foilsOf(rest, aircraft), condition: { alpha, beta, speed, air }, polars }, { slot: 'tunnel.lattice' }) : null),
    [rest, aircraft, alpha, beta, speed, air, polars],
  )).value;

  const plots = useMemo(() => {
    if (!data) return null;
    // the start is an impulse; the axes follow what comes after three chords
    const from = Math.max(0, data.t.findIndex((v) => v * speed > 3 * data.chord));
    return (['CL', 'CD', 'Cm'] as const).map((k) => {
      const value = old || !aircraft ? undefined : lattice?.[k];
      const seen = [...data[k].slice(from), ...(value === undefined ? [] : [value])];
      const lo = seen.reduce((a, b) => Math.min(a, b), Infinity);
      const hi = seen.reduce((a, b) => Math.max(a, b), -Infinity);
      const room = Math.max(0.12 * (hi - lo), 0.005);
      const series: Series[] = [
        { name: k, x: data.t, y: data[k], color: 0, stale: old },
        { name: t('air.running'), x: data.t, y: runningMean(data[k], from), color: 1, dash: true, stale: old },
      ];
      const lines: Line[] = value === undefined ? [] : [{ y: value, label: `${t('air.lattice')} ${value.toFixed(k === 'CD' ? 4 : 3)}`, color: 2 }];
      return { k, series, lines, min: lo - room, max: hi + room };
    });
  }, [data, lattice, aircraft, speed, old, t('air.running')]);

  const unsteady = !!study.pitch || study.wind.length > 0;
  const worst = data?.checks.length ? verdict(data.checks) : null;
  return (
    <>
      <Tabs value={tab} items={[{ value: 'forces', label: t('air.forces') }, { value: 'checks', label: t('air.checks') }]} onChange={(v) => setTab(v)}>
        {unsteady && <span style={{ color: 'var(--warn)' }}>{t('air.steadyOnly')}</span>}
        {stale && <span style={{ color: 'var(--warn)' }}>{t('state.stale')}</span>}
        {data && <span>{(data.cells / 1e6).toFixed(2)} M · {(data.bytes / 1e9).toFixed(2)} GB{data.rate > 0 && ` · ${(data.rate / 1e6).toFixed(0)} M/s`}</span>}
        {worst && <span style={{ color: TONE[worst] }}>{t(`air.state.${worst}` as Key)}</span>}
      </Tabs>
      <div className="dock-body">
        {tab === 'forces' && plots && (
          <Plots>
            {plots.map((p) => (
              <Plot key={p.k} name={`tunnel-${p.k}`} x={{ label: 't', unit: 's' }} y={{ label: `C_${p.k[1]}`, min: p.min, max: p.max }} series={p.series} lines={p.lines} legend={p.k === 'CL'} />
            ))}
          </Plots>
        )}
        {tab === 'checks' && data && <Checks rows={data.checks} />}
        {!data && <div className="blank">{words ?? (running ? t('state.running') : t('state.none'))}</div>}
      </div>
    </>
  );
}

export function TunnelOverlay({ study }: { study: TunnelStudy }) {
  const now = useStore(flow, (f) => f);
  const run = useStudyRun<Sample, Sample>(study);
  const mine = now?.study === study.id && now.slab === (study.subject.kind === 'section') ? now : null;
  return (
    <>
      {study.subject.kind === 'section' && <Plank id={study.subject.id} chord={study.subject.chord} bare={!mine} />}
      {mine && <FlowLayer key={String(mine.slab)} now={mine} stale={mine.key !== run.key} />}
    </>
  );
}

// a section in place of the aircraft
function Plank({ id, chord, bare }: { id: string; chord: number; bare: boolean }) {
  const stage = useStage();
  const project = useRested();
  const shape = useTask(useMemo(() => plankShape(project, id, chord, 1), [project.foils, id, chord])).value;
  useLayoutEffect(() => {
    if (!stage) return;
    stage.plane.visible = false;
    stage.focus(new THREE.Box3(new THREE.Vector3(-0.3 * chord, -0.6 * chord, -0.35 * chord), new THREE.Vector3(1.8 * chord, 0, 0.35 * chord)));
    return () => {
      stage.plane.visible = true;
      stage.focus(null);
    };
  }, [stage, chord]);
  return bare && shape ? <Body parts={shape.parts} cp={null} stale={false} /> : null;
}

// the parts of a run, painted once there is a pressure
function Body({ parts, cp, stale }: { parts: PlanePart[]; cp: Float32Array | null; stale: boolean }) {
  const stage = useStage();
  const tk = useTokens();
  const skin = useMemo(() => new Skin(parts), [parts]);
  useLayoutEffect(() => {
    if (!stage) return;
    const own = stage.plane.getObjectByName('skin');
    stage.scene.add(skin.mesh);
    if (own) own.visible = false;
    return () => {
      stage.scene.remove(skin.mesh);
      if (own) own.visible = true;
      skin.dispose();
      stage.invalidate();
    };
  }, [stage, skin]);
  useLayoutEffect(() => {
    skin.set(cp);
    skin.fade(stale ? 0.7 : 0, tk.view[1]);
    stage?.invalidate();
  }, [stage, skin, cp, stale, tk]);
  return null;
}

// what is switched on stays so from run to run
const looks = {
  aircraft: createStore({ vortices: true, slice: false, streams: false, skin: false, boxes: false }),
  section: createStore({ vortices: false, slice: true, streams: false, skin: false, boxes: false }),
};

function FlowLayer({ now, stale }: { now: Flow; stale: boolean }) {
  const t = useT();
  const tk = useTokens();
  const stage = useStage();
  const look = looks[now.slab ? 'section' : 'aircraft'];
  const on = useStore(look, (v) => v);
  const [threshold, setThreshold] = useState(2);
  const [axis, setAxis] = useState<Axis>('y');
  const [at, setAt] = useState({ x: 0.3, y: 0, z: 0 });
  const [tone, setTone] = useState<Tone>('speed');
  const { levels, half, parts } = now;
  const view = useMemo(() => new FlowView(levels, half), [levels, half]);
  // the seeds of an aircraft lie side by side at one height, those of a section one above the other
  const [rake, setRake] = useState(() => {
    const y = parts.reduce((m, p) => p.positions.reduce((a, v, i) => (i % 3 === 1 ? Math.max(a, Math.abs(v)) : a), m), 0);
    return now.slab ? { from: -0.6 * y, to: 0.6 * y, z: 0 } : { from: -y, to: y, z: 0 };
  });
  const seeds: ['from' | 'to' | 'z', Key, 'y' | 'z'][] = now.slab
    ? [['from', 'air.rake.low', 'z'], ['to', 'air.rake.high', 'z']]
    : [['from', 'air.rake.from', 'y'], ['to', 'air.rake.to', 'y'], ['z', 'air.rake.z', 'z']];

  useLayoutEffect(() => {
    if (!stage) return;
    stage.scene.add(view.group);
    return () => {
      stage.scene.remove(view.group);
      view.dispose();
      stage.invalidate();
    };
  }, [stage, view]);
  useLayoutEffect(() => {
    view.threshold.value = threshold;
    view.tone.value = tone === 'speed' ? 0 : 1;
    view.fade(stale ? 0.7 : 0, tk.view[1]);
    view.show({ vortices: on.vortices, boxes: on.boxes, line: tk.text2, streams: on.streams, slice: on.slice ? { axis, at: at[axis] } : null });
    stage?.invalidate();
  }, [stage, view, on, threshold, axis, at, tone, stale, tk]);
  useLayoutEffect(() => {
    if (!stage) return;
    const draw = () => {
      if (on.streams) view.trace(stage.renderer, now.slab ? { from: [view.low.y / 2, rake.from], to: [view.low.y / 2, rake.to] } : { from: [rake.from, rake.z], to: [rake.to, rake.z] });
      stage.invalidate();
    };
    draw();
    return beat.subscribe(draw);
  }, [stage, view, on.streams, rake, now.slab]);

  const cp = useStore(pressure, (v) => v);
  const painted = on.skin && !!cp;

  const flip = (k: keyof typeof on) => (v: boolean) => look.set((s) => ({ ...s, [k]: v }));
  const scales: Tone[] = [];
  if (on.vortices || on.streams || (on.slice && tone === 'speed')) scales.push('speed');
  if (on.skin || (on.slice && tone === 'pressure')) scales.push('pressure');
  return (
    <>
      {(painted || now.slab) && <Body parts={parts} cp={painted ? cp : null} stale={stale} />}
      <InStrip>
        <Switch on={on.vortices} onChange={flip('vortices')} label={t('term.vortices')} />
        <Switch on={on.slice} onChange={flip('slice')} label={t('term.slice')} />
        <Switch on={on.streams} onChange={flip('streams')} label={t('term.streamlines')} />
        <Switch on={on.skin} onChange={flip('skin')} label={t('term.pressure')} />
        <Switch on={on.boxes} onChange={flip('boxes')} label={t('air.boxes')} />
      </InStrip>
      {(on.vortices || on.slice || on.streams) && (
        <div className="quick flow">
          {(on.vortices || on.streams) && (
            <div>
              {on.vortices && (
                <>
                  <label><Sym text="Q c̄²/V²" /></label>
                  <Field value={threshold} onChange={setThreshold} step={0.1} digits={1} min={0.1} max={500} label={t('air.threshold')} />
                </>
              )}
              {on.streams && seeds.map(([k, label, way]) => (
                <Fragment key={k}>
                  <label>{t(label)}</label>
                  <Field value={rake[k]} onChange={(v) => setRake((s) => ({ ...s, [k]: v }))} step={0.005} digits={3} min={view.low[way]} max={view.high[way]} unit="m" label={t(label)} />
                </Fragment>
              ))}
            </div>
          )}
          {on.slice && (
            <div>
              <label>{t('air.plane')}</label>
              <Select value={axis} options={(['x', 'y', 'z'] as const).map((v) => ({ value: v, label: v }))} onChange={(v) => setAxis(v)} label={t('air.plane')} />
              <label>{t('air.at')}</label>
              <Field value={at[axis]} onChange={(v) => setAt((s) => ({ ...s, [axis]: v }))} step={0.005} digits={3} min={view.low[axis]} max={view.high[axis]} unit="m" label={t('air.at')} />
              <label>{t('air.colour')}</label>
              <Select value={tone} options={[{ value: 'speed', label: t('term.speed') }, { value: 'pressure', label: t('term.pressure') }]} onChange={(v) => setTone(v)} label={t('air.colour')} />
            </div>
          )}
        </div>
      )}
      {scales.length > 0 && (
        <div className={cx('legends', stale && 'stale')}>
          {scales.map((k) => (
            <div key={k} className="legend3d">
              <Sym text={k === 'speed' ? 'V/V_∞' : 'c_p'} />
              <div>
                <i style={{ background: legend[k] }} />
                <p>{(k === 'speed' ? [0, SPEED / 2, SPEED] : [-PRESSURE, 0, PRESSURE]).map((v) => <span key={v}>{v}</span>)}</p>
              </div>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
