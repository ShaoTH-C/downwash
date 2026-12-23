import { memo, useMemo, useState } from 'react';
import type { PlanePoint, Polar, PolarNeed, SectionPolarRef } from '../engine/calls';
import { EngineError, run } from '../engine/client';
import { errorText, useT } from '../i18n';
import { hash, result, type Io } from '../model/results';
import { aircraftOf, useProject } from '../model/store';
import type { Aircraft, Foil, Project, Study } from '../model/types';
import { atLeast } from '../sections/curves';
import { Button, Tabs, Value } from '../ui/controls';
import { clamp, cx, fmt } from '../ui/format';
import { openMenu } from '../ui/Menu';
import { Plot as LivePlot, Plots, type Line, type Series } from '../ui/Plot';
import { createStore, useStore } from '../ui/store';
import { DataTable, type Column } from '../ui/Table';
import { usePref } from '../ui/theme';
import '../sections/sections.css';
import './docks.css';
import { bestOf, flown, sinkOf, type Best } from './performance';
import { refusal } from './refusal';
import { define, useStudyRun } from './run';
import { foilsOf, pairs, polarTask, shapeTask } from './tasks';

type PolarStudy = Extract<Study, { kind: 'polar' }>;

export const polarView = createStore({ alpha: 4 });

const Plot = memo(LivePlot);
const ALPHA = { label: 'α', unit: '°' };
const LIFT = { label: 'C_L' };
const DRAG = { label: 'C_D', min: 0 };
const GLIDE = { label: 'L/D' };
const SPEED = { label: 'V', unit: 'm/s' };

export function unnamed(a: Aircraft): Aircraft {
  const blank = <T extends { name: string }>(list: T[]) => list.map((x) => ({ ...x, name: '' }));
  return { ...a, name: '', surfaces: blank(a.surfaces), bodies: blank(a.bodies), masses: blank(a.masses) };
}

async function optional<T>(answer: Promise<T>): Promise<T | undefined> {
  try {
    return await answer;
  } catch (err) {
    if (err instanceof EngineError && err.code === 'unavailable') return undefined;
    throw err;
  }
}

// the solved section polars a wing looks up; without them the lattice asks the network
export async function sectionPolars(project: Project, aircraft: Aircraft, foils: Foil[], study: Study, io: Pick<Io<unknown>, 'signal' | 'progress'>): Promise<SectionPolarRef[]> {
  const needs: PolarNeed[] = await optional(run('plane.needs', { aircraft, foils, study }, { signal: io.signal })) ?? [];
  const plain = needs.filter((n) => !n.flap);
  const ncrit = study.kind === 'polar' ? study.ncrit : 9;
  let done = 0;
  const all = await Promise.all(plain.map(async (need) => {
    const foil = project.foils.find((f) => f.id === need.foil)!;
    const points = pairs((await result(shapeTask(project, foil), io.signal)).points);
    const op = { reynolds: need.reynolds, mach: 0, ncrit, trip: [1, 1] as [number, number] };
    const polar: Polar | undefined = await optional(result(polarTask(points, op, need.alpha, foil.name), io.signal));
    io.progress(++done, plain.length);
    return polar && { foil: need.foil, flap: 0, polar };
  }));
  return all.filter((p) => p !== undefined);
}

define('polar', {
  manual: false,
  task(project, study: PolarStudy) {
    const found = aircraftOf(project, study.aircraft);
    if (!found) return null;
    const aircraft = unnamed(found);
    const foils = foilsOf(project, found);
    const bare = { ...study, id: '', name: '' };
    return {
      key: hash(['study.polar', aircraft, foils, bare]),
      slot: `study:${study.id}`,
      label: study.name,
      async run(io: Io<PlanePoint>) {
        const polars = study.viscous ? await sectionPolars(project, aircraft, foils, bare, io) : [];
        const n = Math.round((study.alpha.to - study.alpha.from) / study.alpha.step) + 1;
        const points: PlanePoint[] = [];
        const whole = await run('plane.polar', { aircraft, foils, study: bare, polars }, {
          signal: io.signal,
          onPart(p) {
            points.push(p);
            io.part(p);
            io.progress(points.length, n);
          },
        });
        return whole ?? points;
      },
    };
  },
});

export interface PolarCurve {
  name: string;
  points: PlanePoint[];
  stale: boolean;
}

const byAngle = (points: PlanePoint[]) => [...points].sort((a, b) => a.alpha - b.alpha);

export function polarPlots(curves: PolarCurve[]) {
  const sorted = curves.map((c) => byAngle(c.points));
  const line = (x: (p: PlanePoint) => number, y: (p: PlanePoint) => number): Series[] => curves.map(({ name, stale }, i) => (
    { name, x: sorted[i].map(x), y: sorted[i].map((p) => (p.ok ? y(p) : NaN)), color: i, marks: true, stale }
  ));
  const alpha = (p: PlanePoint) => p.alpha;
  const moment = line(alpha, (p) => p.Cm);
  return {
    momentAxis: { label: 'C_m', ...atLeast(moment, 0.1) },
    lift: line(alpha, (p) => p.CL),
    drag: line((p) => p.CD, (p) => p.CL),
    moment,
    glide: line(alpha, (p) => p.CL / p.CD),
    speed: line(alpha, (p) => p.speed),
  };
}

// the fast end of a polar is long and flat and would push the slow end into a corner
const FASTEST = 2.5;

function performancePlots(curves: PolarCurve[]) {
  const flights = curves.map((c) => flown(c.points));
  const all = flights.flat();
  const best = bestOf(flights[0]);
  const slowest = Math.min(...all.map((p) => p.speed));
  const fast = all.length ? Math.min(FASTEST * (best.glide?.speed ?? slowest), Math.max(...all.map((p) => p.speed)) * 1.02) : undefined;
  const sinks = all.filter((p) => p.speed <= (fast ?? 0)).map(sinkOf);
  const line = (y: (p: PlanePoint) => number): Series[] => curves.map(({ name, stale }, i) => (
    { name, x: flights[i].map((p) => p.speed), y: flights[i].map(y), color: i, marks: true, stale }
  ));
  // next to other curves a label has no place that is free
  const said = (text: string) => (curves.length > 1 ? undefined : text);
  const at = (b: Best | undefined, label: (b: Best) => string): Line[] => (b ? [{ x: b.speed, label: said(label(b)) }] : []);
  // room above the curves for the labels of the lines
  const roof = (label: string, y: (p: PlanePoint) => number) => ({ label, min: 0, max: all.length ? 1.2 * Math.max(...all.map(y)) : undefined });
  const [ld, endurance] = [(p: PlanePoint) => p.CL / p.CD, (p: PlanePoint) => p.CL ** 1.5 / p.CD];
  return {
    any: all.length > 0,
    best,
    speed: { label: 'V', unit: 'm/s', min: all.length ? Math.floor(slowest * 0.9) : undefined, max: fast },
    deepest: sinks.length ? Math.max(...sinks) * 1.05 : undefined,
    sink: line(sinkOf),
    glide: line(ld),
    endurance: line(endurance),
    glideAxis: roof('L/D', ld),
    enduranceAxis: roof('C_L\u200a³ᐟ² / C_D', endurance),
    sinkLines: [...at(best.glide, (b) => `${fmt(b.speed, 1)} m/s`), ...(best.sink ? [{ y: best.sink.sink, label: said(`${fmt(best.sink.sink, 2)} m/s`) }] : [])],
    glideLines: at(best.glide, (b) => `L/D ${fmt(b.glide, 1)}`),
    enduranceLines: at(best.sink, (b) => `${fmt(b.speed, 1)} m/s`),
  };
}

function Optimum({ name, best, stale }: { name: string; best?: Best; stale: boolean }) {
  return best && (
    <span className={cx('st-best', stale && 'st-stale')}>
      {name}
      <span>V</span><Value value={best.speed} digits={1} unit="m/s" />
      <span>L/D</span><Value value={best.glide} digits={1} />
      <span>w</span><Value value={best.sink} digits={2} unit="m/s" />
    </span>
  );
}

export const polarCompare = createStore<string[]>([]);
const SLOTS = [0, 1, 2, 3, 4];

const pick = (alpha: number) => polarView.set({ alpha: clamp(Math.round(alpha * 10) / 10, -30, 30) });

export function PolarDock({ study }: { study: PolarStudy }) {
  const t = useT();
  const lang = usePref('lang');
  const [asked, setTab] = useState<'plots' | 'performance' | 'table'>('plots');
  const { alpha } = useStore(polarView, (v) => v);
  const ticked = useStore(polarCompare, (v) => v);
  const project = useProject();
  const others = project.studies.filter((s): s is PolarStudy => s.kind === 'polar' && s.id !== study.id);
  const compared = others.filter((s) => ticked.includes(s.id)).slice(0, SLOTS.length);
  const glides = study.mode !== 'speed';
  const tab = asked === 'performance' && !glides ? 'plots' : asked;

  const shown = [study, ...compared];
  const main = useStudyRun<PlanePoint[], PlanePoint>(study);
  const more = SLOTS.map((i) => useStudyRun<PlanePoint[], PlanePoint>(compared[i] ?? study));
  const runs = [main, ...more.slice(0, compared.length)].map((r) => {
    const error = r.state === 'failed' ? r.error : undefined;
    const arriving = r.state === 'running' && r.parts.length > 0;
    return { points: arriving ? r.parts : error ? undefined : r.value, stale: !arriving && r.stale, error };
  });
  const names = compared.length ? shown.map((s) => s.name) : [''];
  const { stale, error } = runs[0];
  const same = [names.join('\n'), ...SLOTS.flatMap((i) => [runs[i + 1]?.points, runs[i + 1]?.stale, compared[i]?.mode]), runs[0].points, stale];
  const curves = useMemo<PolarCurve[]>(() => runs.map((r, i) => ({ name: names[i], points: r.points ?? [], stale: r.stale })), same);
  const data = useMemo(() => (curves.some((c) => c.points.length) ? polarPlots(curves) : null), [curves]);
  const sorted = useMemo(() => byAngle(curves[0].points), [curves]);
  const perf = useMemo(() => (data && glides ? performancePlots(curves.map((c, i) => (shown[i].mode === 'speed' ? { ...c, points: [] } : c))) : null), [curves, data, glides]);
  const sink = useMemo(() => ({ label: t('st.sink'), unit: 'm/s', flip: true, min: 0, max: perf?.deepest }), [lang, perf]);
  const file = study.id;
  const cursor = { cursor: alpha, onCursor: pick, legend: false };

  const num = (key: string, title: string, digits: number, value: (p: PlanePoint) => number, unit?: string): Column<PlanePoint> => ({
    key, title, unit, cell: (p) => <span className={cx(!p.ok && 'st-off')}>{fmt(value(p), digits)}</span>,
  });
  const columns = [
    num('alpha', 'α', 2, (p) => p.alpha, '°'), num('speed', 'V', 2, (p) => p.speed, 'm/s'),
    num('CL', 'CL', 4, (p) => p.CL), num('CD', 'CD', 5, (p) => p.CD), num('CDi', 'CDi', 5, (p) => p.CDi), num('CDv', 'CDv', 5, (p) => p.CDv),
    num('Cm', 'Cm', 4, (p) => p.Cm), num('ld', 'L/D', 2, (p) => p.CL / p.CD), num('e', 'e', 3, (p) => p.e),
    num('stalled', t('error.stalled'), 0, (p) => p.stalled * 100, '%'),
    { key: 'note', title: '', width: '14%', align: 'left' as const, cell: (p: PlanePoint) => <span className="st-off">{p.note ? errorText(lang, p.note) : ''}</span> },
  ];
  const nearest = (list: PlanePoint[], off: (p: PlanePoint) => number) => list.reduce((a, p, i) => (off(p) < off(list[a]) ? i : a), 0);
  const chosen = nearest(sorted, (p) => Math.abs(p.alpha - alpha));
  const flights = useMemo(() => flown(sorted), [sorted]);
  const ride = {
    cursor: sorted[chosen]?.speed,
    onCursor: (v: number) => flights.length && pick(flights[nearest(flights, (p) => Math.abs(p.speed - v))].alpha),
    legend: false,
    empty: sorted.length > 0 && !perf?.any ? errorText(lang, sorted.find((p) => p.note)?.note ?? 'noTrim') : undefined,
  };
  const toggle = (id: string) => polarCompare.set((v) => (v.includes(id) ? v.filter((x) => x !== id) : [...v, id]));

  return (
    <>
      <Tabs<typeof tab>
        value={tab}
        items={[{ value: 'plots', label: t('st.plots') }, ...(glides ? [{ value: 'performance' as const, label: t('st.performance') }] : []), { value: 'table', label: t('st.table') }]}
        onChange={setTab}
      >
        {tab === 'performance' && perf && <><Optimum name={t('st.bestGlide')} best={perf.best.glide} stale={stale} /><Optimum name={t('st.minSink')} best={perf.best.sink} stale={stale} /></>}
        {tab !== 'table' && compared.length > 0 && (
          <span className="sec-legend">
            {shown.map((s, i) => (
              <span key={s.id}><i className="sec-key" style={{ color: `var(--s${i + 1})` }} />{s.name}{runs[i].error && <span className="st-off"> {errorText(lang, runs[i].error!.code)}</span>}</span>
            ))}
          </span>
        )}
        <span data-compare onClick={(e) => openMenu(others.map((s) => ({ label: s.name, checked: ticked.includes(s.id), run: () => toggle(s.id) })), e.currentTarget)}>
          <Button active={compared.length > 0} disabled={!others.length}>{t('sec.compare')}</Button>
        </span>
      </Tabs>
      <div className="dock-body">
        {error && !data && <div className="blank">{refusal(lang, error)}</div>}
        {data && tab === 'plots' && (
          <Plots>
            <Plot name={`${file}-CL-alpha`} x={ALPHA} y={LIFT} series={data.lift} {...cursor} />
            <Plot name={`${file}-CL-CD`} x={DRAG} y={LIFT} series={data.drag} legend={false} />
            <Plot name={`${file}-Cm-alpha`} x={ALPHA} y={data.momentAxis} series={data.moment} {...cursor} />
            <Plot name={`${file}-LD-alpha`} x={ALPHA} y={GLIDE} series={data.glide} {...cursor} />
            {shown.some((s) => s.mode !== 'speed') && <Plot name={`${file}-V-alpha`} x={ALPHA} y={SPEED} series={data.speed} {...cursor} />}
          </Plots>
        )}
        {perf && tab === 'performance' && (
          <Plots>
            <Plot name={`${file}-sink-V`} x={perf.speed} y={sink} series={perf.sink} lines={perf.sinkLines} {...ride} />
            <Plot name={`${file}-LD-V`} x={perf.speed} y={perf.glideAxis} series={perf.glide} lines={perf.glideLines} {...ride} />
            <Plot name={`${file}-endurance-V`} x={perf.speed} y={perf.enduranceAxis} series={perf.endurance} lines={perf.enduranceLines} {...ride} />
          </Plots>
        )}
        {data && tab === 'table' && (
          <div className={cx('st-scroll', stale && 'st-stale')}>
            <DataTable rows={sorted} columns={columns} selected={chosen} onSelect={(i) => polarView.set({ alpha: sorted[i].alpha })} />
          </div>
        )}
      </div>
    </>
  );
}
