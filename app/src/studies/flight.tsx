import { memo, useEffect, useMemo } from 'react';
import { run } from '../engine/client';
import { useT } from '../i18n';
import { hash, type Io } from '../model/results';
import { aircraftOf } from '../model/store';
import type { Study } from '../model/types';
import { Button, Tabs } from '../ui/controls';
import { Field } from '../ui/Field';
import { clamp } from '../ui/format';
import { Plot as LivePlot, Plots, type Series } from '../ui/Plot';
import { createStore, useStore } from '../ui/store';
import { usePref } from '../ui/theme';
import { useControlNames } from './controls';
import './docks.css';
import { sectionPolars, unnamed } from './polar';
import { refusal } from './refusal';
import { define, useStudyRun } from './run';
import { foilsOf } from './tasks';
import { joined, packed, type Track } from './track';

type FlightStudy = Extract<Study, { kind: 'flight' }>;

export interface FlightAnswer {
  track: Track;
  controls: string[];
}

export const flightView = createStore({ t: 0, playing: false });

const Plot = memo(LivePlot);
const TIME = { label: 't', unit: 's' };
const ANGLE = { label: 'α, θ', unit: '°' };
const SPEED = { label: 'V', unit: 'm/s' };
const HEIGHT = { label: 'Δz', unit: 'm' };
const LOAD = { label: 'n' };
const CONTROL = { label: 'δ', unit: '°' };

define('flight', {
  manual: false,
  task(project, study: FlightStudy) {
    const found = aircraftOf(project, study.aircraft);
    if (!found) return null;
    const aircraft = unnamed(found);
    const foils = foilsOf(project, found);
    const bare = { ...study, id: '', name: '' };
    return {
      key: hash(['study.flight', aircraft, foils, bare]),
      slot: `study:${study.id}`,
      label: study.name,
      async run(io: Io<Track>): Promise<FlightAnswer> {
        const polars = await sectionPolars(project, aircraft, foils, bare, io);
        const parts: Track[] = [];
        const end = await run('motion.flight', { aircraft, foils, study: bare, polars }, {
          signal: io.signal,
          onPart(frames) {
            const part = packed(frames);
            parts.push(part);
            io.part(part);
            io.progress(part.t[part.t.length - 1], study.duration);
          },
        }) as { controls?: string[] } | undefined;
        return { track: joined(parts), controls: end?.controls ?? [] };
      },
    };
  },
});

function usePlayer(end: number) {
  const { playing } = useStore(flightView, (v) => v);
  useEffect(() => {
    if (!playing) return;
    let last = performance.now();
    let id = requestAnimationFrame(function step(now) {
      const t = flightView.get().t + Math.max(0, now - last) / 1000;
      last = now;
      flightView.set({ t: Math.min(t, end), playing: t < end });
      if (t < end) id = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(id);
  }, [playing, end]);
  useEffect(() => () => flightView.set((v) => ({ ...v, playing: false })), []);
}

export function FlightDock({ study }: { study: FlightStudy }) {
  const t = useT();
  const lang = usePref('lang');
  const view = useStore(flightView, (v) => v);
  const r = useStudyRun<FlightAnswer, Track>(study);
  const failed = r.state === 'failed' ? r.error : undefined;
  const arriving = (r.state === 'running' || !!failed) && r.parts.length > 0;
  const old = failed ? undefined : r.value?.track;
  const track = useMemo(() => (arriving ? joined(r.parts) : old), [arriving, r.parts, old]);
  const name = useControlNames(study.aircraft);
  const names = r.value?.controls.map(name).join('\n');
  const stale = !arriving && r.stale;
  const end = track?.t.length ? track.t[track.t.length - 1] : 0;
  usePlayer(end);

  const data = useMemo(() => {
    if (!track?.t.length) return null;
    const called = names?.split('\n');
    const line = (y: Float32Array, name = '', color = 0): Series => ({ name, x: track.t, y, color, stale });
    return {
      angles: [line(track.alpha, 'α'), line(track.pitch, 'θ', 1)],
      speed: [line(track.speed)],
      height: [line(track.height)],
      load: [line(track.load)],
      controls: track.controls.map((y, i) => line(y, called?.[i] ?? '', i)),
    };
  }, [track, names, stale]);
  const seek = useMemo(() => (at: number) => flightView.set({ t: clamp(at, 0, end), playing: false }), [end]);
  const cursor = { cursor: view.t, onCursor: seek };
  const play = () => flightView.set((v) => ({ t: !v.playing && v.t >= end ? 0 : v.t, playing: !v.playing }));

  return (
    <>
      <Tabs value="plots" items={[{ value: 'plots', label: t('study.flight') }]} onChange={() => {}}>
        {failed && data && <span className="st-off">{refusal(lang, failed)}</span>}
        <Button disabled={!data} onClick={play}>{t(view.playing ? 'st.pause' : 'st.play')}</Button>
        <span>t</span>
        <Field value={view.t} disabled={!data} label={t('term.time')} unit="s" digits={2} step={0.05} min={0} max={end} onChange={seek} />
      </Tabs>
      <div className="dock-body">
        {failed && !data && <div className="blank">{refusal(lang, failed)}</div>}
        {data && (
          <Plots>
            <Plot name={`${study.id}-angles`} x={TIME} y={ANGLE} series={data.angles} {...cursor} />
            <Plot name={`${study.id}-speed`} x={TIME} y={SPEED} series={data.speed} {...cursor} />
            <Plot name={`${study.id}-height`} x={TIME} y={HEIGHT} series={data.height} {...cursor} />
            <Plot name={`${study.id}-load`} x={TIME} y={LOAD} series={data.load} {...cursor} />
            <Plot name={`${study.id}-controls`} x={TIME} y={CONTROL} series={data.controls} {...cursor} />
          </Plots>
        )}
      </div>
    </>
  );
}
