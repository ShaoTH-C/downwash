import { memo, useMemo, useState, type ReactNode } from 'react';
import type { Args, Polar, PolarPoint } from '../engine/calls';
import { run } from '../engine/client';
import { errorText, useT } from '../i18n';
import { call, hash, result, useTask, type Task } from '../model/results';
import { useProject, useRested } from '../model/store';
import type { Foil, Project } from '../model/types';
import { pairs, polarTask, shapeTask } from '../studies/tasks';
import { Button, Note, Select, Tabs } from '../ui/controls';
import { Field } from '../ui/Field';
import { clamp, cx, fmt, fmtCount } from '../ui/format';
import { openMenu } from '../ui/Menu';
import { Plot as LivePlot, Plots, type Series } from '../ui/Plot';
import { DataTable } from '../ui/Table';
import { usePref } from '../ui/theme';
import { atLeast, clipDrag, polarSeries, type Curve } from './curves';
import { Inverse, type Span } from './Inverse';
import { anglesOf, MAX_CURVES } from './parse';
import './sections.css';
import { setBench, useBench, useShape } from './state';
import { useSettings } from './study';

// a pointer move redraws only the plots whose curves changed
const Plot = memo(LivePlot);
const ANGLE = { label: 'α', unit: '°' };
const LIFT = { label: 'C_l' };
const GLIDE = { label: 'C_l / C_d' };
const TRANSITION = { label: 'x_tr / c', min: 0, max: 1.05 };
const CHORD = { label: 'x/c' };
const PRESSURE = { label: 'C_p', flip: true };
const LAYER = [
  ['delta', { label: 'δ* / c', min: 0 }], ['cf', { label: 'C_f' }], ['h', { label: 'H' }], ['n', { label: 'N', min: 0 }],
] as const;

const setAlpha = (alpha: number) => setBench({ alpha: clamp(Math.round(alpha * 10) / 10, -30, 30) });

const SLOTS = Array.from({ length: MAX_CURVES }, (_, i) => i);

// asks as soon as the worker has the shape, not when the page has drawn it
function estimateTask(project: Project, foil: Foil, slot: number, op: Omit<Args['section.estimate'], 'points'>): Task<Polar[]> {
  const shape = shapeTask(project, foil, slot === 0);
  return {
    key: hash(['estimate', shape.key, op]),
    slot: `estimate.${foil.id}`,
    keep: 8,
    async run({ signal }) {
      const points = pairs((await result(shape, signal)).points);
      return run('section.estimate', { points, ...op }, { signal, urgent: true, slot: `estimate${slot}` });
    },
  };
}

export function SectionDock({ foil }: { foil: Foil }) {
  return <Bench key={foil.id} foil={foil} />;
}

function Bench({ foil }: { foil: Foil }) {
  const t = useT();
  const lang = usePref('lang');
  const project = useProject();
  const rested = useRested();
  const still = rested.foils === project.foils && rested.studies === project.studies;
  const b = useBench();
  const s = useSettings(foil.id);

  const [lost, setLost] = useState(false);
  const inverse = b.inverse && !foil.edits.length;

  const others = project.foils.filter((f) => f.id !== foil.id);
  const compared = others.filter((f) => b.compare.includes(f.id));
  const foils = [foil, ...compared].slice(0, MAX_CURVES);
  const comparing = foils.length > 1;
  const one = s.reynolds.includes(b.reynolds) ? b.reynolds : s.reynolds[s.reynolds.length >> 1];
  const list = comparing ? [one] : s.reynolds.slice(0, MAX_CURVES);
  const wanted = comparing ? foils.map((f, i) => ({ foil: i, reynolds: one, name: f.name })) : list.map((reynolds) => ({ foil: 0, reynolds, name: `Re ${fmtCount(reynolds)}` }));

  const shapes = SLOTS.map((i) => useShape(project, foils[i], i === 0));
  // under a moving hand every degree is enough, the network costs by the angle
  const step = still ? s.alpha.step : Math.max(1, s.alpha.step);
  const key = list.join();
  const estimates = SLOTS.map((i) => {
    const f = foils[i];
    const task = useMemo(() => (f ? estimateTask(project, f, i, { reynolds: list, alpha: anglesOf({ ...s.alpha, step }), ncrit: s.ncrit, trip: s.trip }) : null),
      [project.foils, f, key, s.alpha, step, s.ncrit, s.trip, i]);
    return useTask(task);
  });
  const solved = SLOTS.map((i) => {
    const w = wanted[i];
    const shape = w && shapes[w.foil];
    const points = shape && still && shape.state === 'done' ? shape.points : undefined;
    const name = w ? foils[w.foil].name : '';
    const task = useMemo(() => (points
      ? polarTask(points, { reynolds: w.reynolds, mach: s.mach, ncrit: s.ncrit, trip: s.trip }, s.alpha, name)
      : null), [points, w?.reynolds, s.mach, s.ncrit, s.trip, s.alpha]);
    return useTask<Polar, PolarPoint>(task);
  });

  const curves: Curve[] = wanted.map((w, i) => {
    const est = estimates[w.foil];
    const run = solved[i];
    const kept = run.stale && !comparing && run.value?.reynolds === w.reynolds;
    return {
      name: w.name,
      color: i,
      estimate: est.state !== 'failed' && run.state !== 'done' ? est.value?.find((p) => p.reynolds === w.reynolds)?.points : undefined,
      solved: run.state === 'done' ? run.value?.points : run.state === 'running' && run.parts.length ? run.parts : kept ? run.value?.points : undefined,
      stale: run.state !== 'done' && !run.parts.length,
    };
  });

  const bad = shapes[0].error ?? estimates[0].error;
  const empty = bad && errorText(lang, bad.code, bad.values);
  const refused = solved.find((r) => r.state === 'failed')?.error;

  return (
    <>
      <Tabs
        value={b.tab}
        items={[{ value: 'polars', label: t('sec.polars') }, { value: 'pressure', label: t('term.pressure') }, { value: 'layer', label: t('sec.layer') }]}
        onChange={(tab) => setBench({ tab })}
      >
        {b.tab === 'polars' && refused && refused.code !== 'unavailable' && !empty && <Note>{`${t('state.solved')}: ${errorText(lang, refused.code, refused.values)}`}</Note>}
        {b.tab === 'polars' && curves.some((c) => c.estimate) && <span>{t('state.estimated')}</span>}
        {b.tab !== 'pressure' && (
          <span className="sec-legend">
            {curves.map((c) => <span key={c.name}><i className={cx('sec-key', b.tab === 'polars' && (!c.solved || c.stale) && 'dash')} style={{ color: `var(--s${c.color + 1})` }} />{c.name}</span>)}
            <span className="sec-side"><i className={cx('sec-key', b.tab === 'polars' && !curves.some((c) => c.solved && !c.stale) && 'dash')} />{t('term.upper')}</span>
            <span><i className="sec-key dot" />{t('term.lower')}</span>
          </span>
        )}
        {b.tab === 'pressure' && inverse && lost && <Note>{errorText(lang, 'noSolution')}</Note>}
        {b.tab === 'pressure' && <span data-inverse><Button active={inverse} disabled={foil.edits.length > 0} onClick={() => setBench({ inverse: !b.inverse })}>{t('sec.inverse')}</Button></span>}
        <span
          data-compare
          onClick={(e) => openMenu(others.map((f) => ({
            label: f.name,
            checked: b.compare.includes(f.id),
            run: () => setBench({ compare: b.compare.includes(f.id) ? b.compare.filter((id) => id !== f.id) : [...b.compare, f.id] }),
          })), e.currentTarget)}
        >
          <Button active={comparing} disabled={!others.length}>{t('sec.compare')}</Button>
        </span>
        {comparing && <Select label={t('term.reynolds')} value={String(one)} options={s.reynolds.map((r) => ({ value: String(r), label: `Re ${fmtCount(r)}` }))} onChange={(v) => setBench({ reynolds: Number(v) })} />}
        <span>α</span>
        <Field value={b.alpha} label={t('term.alpha')} unit="°" digits={1} step={0.1} min={-30} max={30} onChange={setAlpha} />
      </Tabs>
      <div className="dock-body">
        {b.tab === 'polars'
          ? <Polars curves={curves} file={foil.id} alpha={b.alpha} empty={empty} />
          : <Local tab={b.tab} wanted={wanted} shapes={shapes.map((x) => (x.state === 'failed' ? undefined : x.points))} op={s} alpha={b.alpha} file={foil.id} empty={shapes[0].error && empty} inverse={inverse} onLost={setLost} />}
      </div>
    </>
  );
}

function Polars({ curves, file, alpha, empty }: { curves: Curve[]; file: string; alpha: number; empty: ReactNode }) {
  const t = useT();
  const sig = curves.map((c) => [c.name, c.color, c.stale]).join();
  const data = useMemo(() => polarSeries(curves, [t('term.upper'), t('term.lower')]), [sig, t('term.upper'), ...SLOTS.flatMap((i) => [curves[i]?.estimate, curves[i]?.solved])]);
  const most = clipDrag(curves);
  const moment = useMemo(() => ({ label: 'C_m', ...atLeast(data.moment, 0.05) }), [data]);
  const drag = useMemo(() => ({ label: 'C_d', min: 0, max: most }), [most]);
  const pick = { cursor: alpha, onCursor: setAlpha, empty };
  return (
    <Plots>
      <Plot name={`${file}-cl-alpha`} x={ANGLE} y={LIFT} series={data.lift} legend={false} {...pick} />
      <Plot name={`${file}-cl-cd`} x={drag} y={LIFT} series={data.drag} legend={false} empty={empty} />
      <Plot name={`${file}-cm-alpha`} x={ANGLE} y={moment} series={data.moment} legend={false} {...pick} />
      <Plot name={`${file}-glide-alpha`} x={ANGLE} y={GLIDE} series={data.glide} legend={false} {...pick} />
      <Plot name={`${file}-transition-alpha`} x={ANGLE} y={TRANSITION} series={data.transition} legend={false} {...pick} />
    </Plots>
  );
}

function Local({ tab, wanted, shapes, op, alpha, file, empty, inverse, onLost }: {
  tab: 'pressure' | 'layer'; wanted: { foil: number; reynolds: number; name: string }[]; shapes: ([number, number][] | undefined)[];
  op: { mach: number; ncrit: number; trip: [number, number] }; alpha: number; file: string; empty: ReactNode;
  inverse: boolean; onLost(lost: boolean): void;
}) {
  const t = useT();
  const lang = usePref('lang');
  const [span, setSpan] = useState<Span | null>(null);
  const pressure = useMemo(() => ({ ...PRESSURE, ...span }), [span]);
  const answers = SLOTS.map((i) => {
    const w = wanted[i];
    const points = w && shapes[w.foil];
    const task = useMemo(() => (points ? {
      ...call('section.point', { points, reynolds: w.reynolds, mach: op.mach, ncrit: op.ncrit, trip: op.trip, alpha }, { urgent: true, slot: `point${i}` }),
      slot: `point.${file}.${i}`,
    } : null), [points, w?.reynolds, op.mach, op.ncrit, op.trip, alpha]);
    return useTask(task);
  });
  const good = wanted.map((_, i) => (answers[i].state === 'failed' ? undefined : answers[i].value));
  const names = wanted.map((w) => w.name).join();
  const series = useMemo<Series[]>(() => good.flatMap((r, i) => (r ? [
    { name: `${wanted[i].name} ${t('sec.inviscid')}`, x: r.x, y: r.cpInviscid, color: i, dash: true, stale: !inverse || i > 0, legend: false },
    { name: wanted[i].name, x: r.x, y: r.cp, color: i },
  ] : [])), [names, inverse, ...SLOTS.map((i) => good[i])]);
  const bad = answers.find((r) => r.state === 'failed')?.error;
  const word = empty ?? (bad && errorText(lang, bad.code, bad.values));
  const num = (key: 'cl' | 'cd' | 'cm', title: string, digits: number) => ({
    key, title, width: 62, cell: (_: unknown, i: number) => <span>{good[i] && good[i].ok ? fmt(good[i][key], digits) : ''}</span>,
  });
  const layers = useMemo(() => LAYER.map(([key, y]) => ({
    key, y,
    series: good.flatMap((r, i) => (['upper', 'lower'] as const).flatMap((side): Series[] => (
      r ? [{ name: `${wanted[i].name} ${t(`term.${side}`)}`, x: r[side].x, y: r[side][key], color: i, dash: side === 'lower' ? 'dot' : undefined, legend: false }] : []
    ))),
  })), [names, lang, ...SLOTS.map((i) => good[i])]);
  // the friction at the stagnation point would flatten the rest
  const friction = good.flatMap((r) => (r ? [r.upper, r.lower] : []).flatMap((side) => Array.from(side.cf).filter((_, i) => side.x[i] > 0.05)));
  const most = friction.length ? { max: 1.15 * Math.max(...friction) } : {};
  if (tab === 'layer') {
    return <Plots>{layers.map((l) => <Plot key={l.key} name={`${file}-${l.key}`} x={CHORD} y={l.key === 'cf' ? { ...l.y, ...most } : l.y} series={l.series} empty={word} />)}</Plots>;
  }
  return (
    <div className="sec-pressure">
      {inverse
        ? (
          <Inverse foil={file} points={shapes[0]} alpha={alpha} answer={answers[0].state === 'done' ? answers[0].value : undefined} onLost={onLost} onSpan={setSpan}>
            <Plot name={`${file}-cp`} x={CHORD} y={pressure} series={series} empty={word} />
          </Inverse>
        )
        : <Plot name={`${file}-cp`} x={CHORD} y={PRESSURE} series={series} empty={word} />}
      <div>
        <DataTable<{ name: string }>
          rows={wanted}
          columns={[
            { key: 'name', title: '', align: 'left', cell: (w: { name: string }, i: number) => <><i className="sec-key" style={{ color: `var(--s${i + 1})` }} />{w.name}</> },
            num('cl', 'Cl', 3), num('cd', 'Cd', 5), num('cm', 'Cm', 3),
            { key: 'xtr', title: 'xtr/c', width: 82, cell: (_: unknown, i: number) => <span>{good[i]?.ok ? good[i].xtr.map((x) => fmt(x, 2)).join(' ') : ''}</span> },
          ]}
        />
      </div>
    </div>
  );
}
