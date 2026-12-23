import type { ReactNode } from 'react';
import { useT, type Key, type T } from '../i18n';
import { edit, foilOf, seal, useProject } from '../model/store';
import type { Air, ControlRole, Input, Range, Study, Wave, Wind } from '../model/types';
import { PolarSettings } from '../sections/PolarSettings';
import { symmetric } from './tunnel/task';
import { Button, Check, Group, Row, Select } from '../ui/controls';
import { Field } from '../ui/Field';
import { DataTable } from '../ui/Table';

type Of<K extends Study['kind']> = Extract<Study, { kind: K }>;
type Setter<S> = (change: (s: S) => void, key?: string) => void;

function setter<S extends Study>(study: S): Setter<S> {
  return (change, key) => edit((p) => {
    const s = p.studies.find((x) => x.id === study.id);
    if (s) change(s as S);
  }, key && `${study.id}.${key}`);
}

function Num({ label, value, onChange, ...field }: {
  label: string; value: number; onChange(v: number): void; unit?: string; step?: number; digits?: number; min?: number; max?: number; scale?: number;
}) {
  return (
    <Row label={label}>
      <Field value={value} onChange={onChange} onDone={seal} label={label} {...field} />
    </Row>
  );
}

function AircraftRow<S extends Study & { aircraft: string }>({ study, set }: { study: S; set: Setter<S> }) {
  const t = useT();
  const aircraft = useProject().aircraft;
  if (aircraft.length < 2) return null;
  return (
    <Row label={t('outline.aircraft')}>
      <Select value={study.aircraft} options={aircraft.map((a) => ({ value: a.id, label: a.name }))} onChange={(v) => set((s) => void (s.aircraft = v))} />
    </Row>
  );
}

function AirGroup<S extends Study & { air: Air }>({ study, set }: { study: S; set: Setter<S> }) {
  const t = useT();
  return (
    <Group title={t('st.air')}>
      <Num label={t('term.density')} value={study.air.density} unit="kg/m³" digits={3} step={0.005} min={0.01} onChange={(v) => set((s) => void (s.air.density = v), 'rho')} />
      <Num label={t('term.viscosity')} value={study.air.viscosity} unit="mm²/s" scale={1e6} digits={2} step={1e-7} min={1e-7} onChange={(v) => set((s) => void (s.air.viscosity = v), 'nu')} />
    </Group>
  );
}

function RangeRow({ label, range, onChange }: { label: string; range: Range; onChange(change: (r: Range) => void, key: string): void }) {
  const t = useT();
  return (
    <Row label={label} wide>
      <Field value={range.from} unit="°" digits={1} step={0.5} label={t('term.from')} onDone={seal} onChange={(v) => onChange((r) => void (r.from = v), 'from')} />
      <Field value={range.to} unit="°" digits={1} step={0.5} label={t('term.to')} onDone={seal} onChange={(v) => onChange((r) => void (r.to = v), 'to')} />
      <Field value={range.step} unit="°" digits={2} step={0.25} min={0.05} label={t('term.step')} onDone={seal} onChange={(v) => onChange((r) => void (r.step = v), 'step')} />
    </Row>
  );
}

function WaveRows({ label, wave, unit, set }: { label: string; wave: Wave | null; unit: string; set(change: Wave | null | ((w: Wave) => void), key: string): void }) {
  const t = useT();
  return (
    <>
      <Row label={label}>
        <Check checked={!!wave} onChange={(on) => set(on ? { amplitude: unit === '°' ? 4 : 0.02, frequency: 2 } : null, 'on')} />
      </Row>
      {wave && (
        <>
          <Num label={t('st.amplitude')} value={wave.amplitude} unit={unit} digits={unit === '°' ? 1 : 3} step={unit === '°' ? 0.5 : 0.005} min={0} onChange={(v) => set((w) => void (w.amplitude = v), 'amp')} />
          <Num label={t('st.frequency')} value={wave.frequency} unit="Hz" digits={2} step={0.1} min={0.01} onChange={(v) => set((w) => void (w.frequency = v), 'freq')} />
        </>
      )}
    </>
  );
}

const options = <V extends string>(t: T, prefix: string, values: readonly V[]) => values.map((value) => ({ value, label: t(`${prefix}.${value}` as Key) }));

function WindGroup<S extends Study & { wind: Wind[] }>({ study, set }: { study: S; set: Setter<S> }) {
  const t = useT();
  const gust = (i: number, change: (w: Extract<Wind, { kind: 'gust' }>) => void, key: string) => set((s) => {
    const w = s.wind[i];
    if (w.kind === 'gust') change(w);
  }, `wind${i}.${key}`);
  const turb = (i: number, change: (w: Extract<Wind, { kind: 'turbulence' }>) => void, key: string) => set((s) => {
    const w = s.wind[i];
    if (w.kind === 'turbulence') change(w);
  }, `wind${i}.${key}`);
  return (
    <Group
      title={t('st.wind')}
      actions={(
        <span className="actions">
          <Button onClick={() => set((s) => void s.wind.push({ kind: 'gust', direction: 'up', size: 2, length: 10, at: 30 }))}>{t('term.gust')}</Button>
          <Button onClick={() => set((s) => void s.wind.push({ kind: 'turbulence', size: 0.5, scale: 50, seed: 1 }))}>{t('st.turbulence')}</Button>
        </span>
      )}
    >
      {study.wind.map((w, i) => (
        <div key={i} className="block">
          <header>
            <span>{t(w.kind === 'gust' ? 'term.gust' : 'st.turbulence')}</span>
            <Button onClick={() => set((s) => void s.wind.splice(i, 1))}>{t('edit.remove')}</Button>
          </header>
          {w.kind === 'gust' ? (
            <>
              <Row label={t('st.dir')}>
                <Select value={w.direction} options={options(t, 'st.dir', ['up', 'side', 'head'] as const)} onChange={(v) => gust(i, (g) => void (g.direction = v), 'dir')} />
              </Row>
              <Num label={t('st.size')} value={w.size} unit="m/s" digits={2} step={0.1} onChange={(v) => gust(i, (g) => void (g.size = v), 'size')} />
              <Num label={t('st.length')} value={w.length} unit="m" digits={1} step={0.5} min={0.1} onChange={(v) => gust(i, (g) => void (g.length = v), 'length')} />
              <Num label={t('st.at')} value={w.at} unit="m" digits={1} step={1} min={0} onChange={(v) => gust(i, (g) => void (g.at = v), 'at')} />
            </>
          ) : (
            <>
              <Num label={t('st.size')} value={w.size} unit="m/s" digits={2} step={0.05} min={0} onChange={(v) => turb(i, (g) => void (g.size = v), 'size')} />
              <Num label={t('st.scale')} value={w.scale} unit="m" digits={0} step={5} min={1} onChange={(v) => turb(i, (g) => void (g.scale = v), 'scale')} />
              <Num label={t('st.seed')} value={w.seed} digits={0} step={1} min={0} onChange={(v) => turb(i, (g) => void (g.seed = v), 'seed')} />
            </>
          )}
        </div>
      ))}
    </Group>
  );
}

function Polar({ study }: { study: Of<'polar'> }) {
  const t = useT();
  const set = setter(study);
  return (
    <>
      <Group title={t('st.condition')}>
        <AircraftRow study={study} set={set} />
        <Row label={t('st.mode')}>
          <Select value={study.mode} options={options(t, 'st.mode', ['speed', 'level', 'trim'] as const)} onChange={(v) => set((s) => void (s.mode = v))} />
        </Row>
        {study.mode === 'speed' && <Num label={t('term.speed')} value={study.speed} unit="m/s" digits={1} step={0.1} min={0.5} onChange={(v) => set((s) => void (s.speed = v), 'speed')} />}
        <RangeRow label={t('term.alpha')} range={study.alpha} onChange={(c, k) => set((s) => c(s.alpha), k)} />
        <Num label={t('term.beta')} value={study.beta} unit="°" digits={1} step={0.5} onChange={(v) => set((s) => void (s.beta = v), 'beta')} />
      </Group>
      <Group title={t('st.method')}>
        <Row label={t('st.method')}>
          <Select value={study.method} options={options(t, 'st.method', ['lattice'] as const)} onChange={(v) => set((s) => void (s.method = v))} />
        </Row>
        <Row label={t('st.viscous')}>
          <Check checked={study.viscous} onChange={(v) => set((s) => void (s.viscous = v))} />
        </Row>
        {study.viscous && <Num label={t('term.ncrit')} value={study.ncrit} digits={1} step={0.5} min={1} max={14} onChange={(v) => set((s) => void (s.ncrit = v), 'ncrit')} />}
      </Group>
      <AirGroup study={study} set={set} />
    </>
  );
}

function Modes({ study }: { study: Of<'modes'> }) {
  const t = useT();
  const set = setter(study);
  return (
    <>
      <Group title={t('st.condition')}>
        <AircraftRow study={study} set={set} />
        <Num label={t('term.speed')} value={study.speed} unit="m/s" digits={1} step={0.1} min={0.5} onChange={(v) => set((s) => void (s.speed = v), 'speed')} />
      </Group>
      <AirGroup study={study} set={set} />
    </>
  );
}

const ROLES: ControlRole[] = ['elevator', 'aileron', 'rudder', 'flap'];

function Flight({ study }: { study: Of<'flight'> }) {
  const t = useT();
  const set = setter(study);
  const input = (i: number, change: (x: Input) => void, key: string) => set((s) => change(s.inputs[i]), `in${i}.${key}`);
  const cell = (i: number, key: 'at' | 'duration' | 'size', digits: number, step: number): ReactNode => (
    <Field value={study.inputs[i][key]} digits={digits} step={step} min={key === 'size' ? undefined : 0} onDone={seal} onChange={(v) => input(i, (x) => void (x[key] = v), key)} />
  );
  return (
    <>
      <Group title={t('st.condition')}>
        <AircraftRow study={study} set={set} />
        <Num label={t('term.speed')} value={study.speed} unit="m/s" digits={1} step={0.1} min={0.5} onChange={(v) => set((s) => void (s.speed = v), 'speed')} />
        <Num label={t('st.duration')} value={study.duration} unit="s" digits={1} step={0.5} min={0.5} max={120} onChange={(v) => set((s) => void (s.duration = v), 'duration')} />
        <Row label={t('st.model')}>
          <Select value={study.model} options={options(t, 'st.model', ['linear', 'lattice', 'wake'] as const)} onChange={(v) => set((s) => void (s.model = v))} />
        </Row>
      </Group>
      <section className="group flush">
        <header><span>{t('st.inputs')}</span><span>s, °</span></header>
        <DataTable
          rows={study.inputs}
          columns={[
            { key: 'control', title: t('st.control'), align: 'left', width: '27%', cell: (x, i) => <Select value={x.control} options={ROLES.map((r) => ({ value: r, label: t(`term.${r}`) }))} onChange={(v) => input(i, (y) => void (y.control = v), 'c')} /> },
            { key: 'shape', title: t('st.shape'), align: 'left', width: '29%', cell: (x, i) => <Select value={x.shape} options={options(t, 'st.shape', ['step', 'pulse', 'doublet', 'sine'] as const)} onChange={(v) => input(i, (y) => void (y.shape = v), 's')} /> },
            { key: 'at', title: t('st.at'), width: '13%', cell: (_x, i) => cell(i, 'at', 1, 0.1) },
            { key: 'duration', title: t('st.duration'), width: '18%', cell: (_x, i) => cell(i, 'duration', 1, 0.1) },
            { key: 'size', title: t('st.size'), cell: (_x, i) => cell(i, 'size', 1, 0.5) },
          ]}
          foot={(
            <>
              <Button onClick={() => set((s) => void s.inputs.push({ control: 'elevator', shape: 'doublet', at: 1, duration: 0.8, size: 3 }))}>{t('edit.add')}</Button>
              <Button disabled={!study.inputs.length} onClick={() => set((s) => void s.inputs.pop())}>{t('edit.remove')}</Button>
            </>
          )}
        />
      </section>
      <WindGroup study={study} set={set} />
      <AirGroup study={study} set={set} />
    </>
  );
}

function Motion({ study }: { study: Of<'motion'> }) {
  const t = useT();
  const set = setter(study);
  const wave = (which: 'pitch' | 'plunge') => (change: Wave | null | ((w: Wave) => void), key: string) => set((s) => {
    if (typeof change === 'function') {
      const w = s[which];
      if (w) change(w);
    } else {
      s[which] = change;
    }
  }, `${which}.${key}`);
  return (
    <>
      <Group title={t('st.condition')}>
        <AircraftRow study={study} set={set} />
        <Num label={t('term.speed')} value={study.speed} unit="m/s" digits={1} step={0.1} min={0.5} onChange={(v) => set((s) => void (s.speed = v), 'speed')} />
        <Num label={t('term.alpha')} value={study.alpha} unit="°" digits={1} step={0.5} onChange={(v) => set((s) => void (s.alpha = v), 'alpha')} />
        <Num label={t('st.duration')} value={study.duration} unit="s" digits={1} step={0.5} min={0.1} max={60} onChange={(v) => set((s) => void (s.duration = v), 'duration')} />
      </Group>
      <Group>
        <WaveRows label={t('st.pitch')} wave={study.pitch} unit="°" set={wave('pitch')} />
        <WaveRows label={t('st.plunge')} wave={study.plunge} unit="m" set={wave('plunge')} />
      </Group>
      <WindGroup study={study} set={set} />
      <AirGroup study={study} set={set} />
    </>
  );
}

// cell budgets of tunnel/: 2, 6 and 14 million
const QUALITY = [{ value: '1', label: '2 M' }, { value: '2', label: '6 M' }, { value: '3', label: '14 M' }];

function Tunnel({ study }: { study: Of<'tunnel'> }) {
  const t = useT();
  const p = useProject();
  const set = setter(study);
  const subject = study.subject.kind === 'aircraft' ? p.aircraft.find((a) => a.id === study.subject.id) : undefined;
  // sideslip or a turned aileron or rudder needs both sides
  const mirror = study.beta === 0 && !!subject && symmetric(subject);
  const subjects = [
    ...p.aircraft.map((a) => ({ value: `aircraft:${a.id}`, label: a.name })),
    ...p.foils.map((f) => ({ value: `section:${f.id}`, label: f.name })),
  ];
  return (
    <>
      <Group title={t('st.condition')}>
        <Row label={t('st.subject')}>
          <Select
            value={`${study.subject.kind}:${study.subject.id}`}
            options={subjects}
            onChange={(v) => {
              const [kind, id] = v.split(':');
              set((s) => void (s.subject = kind === 'aircraft' ? { kind, id } : { kind: 'section', id, chord: 0.2 }));
            }}
          />
        </Row>
        {study.subject.kind === 'section' && (
          <Num label={t('term.chord')} value={study.subject.chord} unit="m" digits={3} step={0.005} min={0.01} onChange={(v) => set((s) => void (s.subject.kind === 'section' && (s.subject.chord = v)), 'chord')} />
        )}
        <Num label={t('term.speed')} value={study.speed} unit="m/s" digits={1} step={0.1} min={0.5} onChange={(v) => set((s) => void (s.speed = v), 'speed')} />
        <Num label={t('term.alpha')} value={study.alpha} unit="°" digits={1} step={0.5} onChange={(v) => set((s) => void (s.alpha = v), 'alpha')} />
        {subject && <Num label={t('term.beta')} value={study.beta} unit="°" digits={1} step={0.5} onChange={(v) => set((s) => void (s.beta = v), 'beta')} />}
        <Row label={t('st.quality')}>
          <Select value={String(study.quality)} options={QUALITY} onChange={(v) => set((s) => void (s.quality = Number(v)))} />
        </Row>
        {subject && (
          <Row label={t('st.half')}>
            <Check checked={study.half && mirror} disabled={!mirror} onChange={(v) => set((s) => void (s.half = v))} />
          </Row>
        )}
      </Group>
      <Group>
        <WaveRows
          label={t('st.pitch')}
          wave={study.pitch}
          unit="°"
          set={(change, key) => set((s) => {
            if (typeof change === 'function') {
              if (s.pitch) change(s.pitch);
            } else {
              s.pitch = change;
            }
          }, `pitch.${key}`)}
        />
      </Group>
      <WindGroup study={study} set={set} />
      <AirGroup study={study} set={set} />
    </>
  );
}

function Section({ study }: { study: Of<'section'> }) {
  const foil = foilOf(useProject(), study.foil);
  return foil ? <PolarSettings foil={foil} /> : null;
}

export function StudyInspector({ study }: { study: Study }) {
  switch (study.kind) {
    case 'section': return <Section study={study} />;
    case 'polar': return <Polar study={study} />;
    case 'modes': return <Modes study={study} />;
    case 'flight': return <Flight study={study} />;
    case 'motion': return <Motion study={study} />;
    case 'tunnel': return <Tunnel study={study} />;
  }
}
