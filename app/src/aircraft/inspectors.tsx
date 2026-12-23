import { useRef, useState } from 'react';
import { useT } from '../i18n';
import { aircraftOf, allIds, bodyOf, edit, freeName, seal, surfaceOf, uid, useProject } from '../model/store';
import type { Aircraft, Body, BodySection, Control, ControlRole, Foil, Mass, Station, Surface, Vec3 } from '../model/types';
import { Button, Check, Group, Note, Row, Select, Value } from '../ui/controls';
import { Field } from '../ui/Field';
import { DataTable, type Column } from '../ui/Table';
import { addStation, planform, setters, type Planform } from './planform';
import { useBalance, useErrorText, useShape } from './quick';

const AXES = ['x', 'y', 'z'] as const;
const INERTIA = ['xx', 'yy', 'zz', 'xz'];

function Position({ value, onChange }: { value: Vec3; onChange(axis: number, v: number): void }) {
  const t = useT();
  return (
    <Row wide label={`${t('term.position')} (m)`}>
      {AXES.map((name, k) => (
        <Field key={name} value={value[k]} onChange={(v) => onChange(k, v)} onDone={seal} step={0.001} digits={3} label={name} />
      ))}
    </Row>
  );
}

export function AircraftInspector({ aircraft }: { aircraft: Aircraft }) {
  const t = useT();
  const shape = useShape(aircraft);
  const balance = useBalance(aircraft);
  const noShape = useErrorText(shape);
  const noBalance = useErrorText(balance);
  const s = shape.value;
  const b = balance.value;
  const old = shape.stale;
  return (
    <>
      <Group title={t('air.reference')}>
        {noShape && <Note>{noShape}</Note>}
        {s && (
          <>
            <Row label={t('term.span')}><Value value={s.span} digits={3} unit="m" stale={old} /></Row>
            <Row label={t('term.area')}><Value value={s.area} digits={4} unit="m²" stale={old} /></Row>
            <Row label={t('term.aspect')}><Value value={s.aspect} digits={2} stale={old} /></Row>
            <Row label={t('term.taper')}><Value value={s.taper} digits={3} stale={old} /></Row>
            <Row label={t('term.mac')}><Value value={s.mac} digits={4} unit="m" stale={old} /></Row>
            <Row label={t('air.wetted')}><Value value={s.wetted} digits={4} unit="m²" stale={old} /></Row>
          </>
        )}
      </Group>
      <Group title={t('air.balance')}>
        {noBalance && <Note>{noBalance}</Note>}
        {b && (
          <>
            <Row label={t('term.mass')}><Value value={b.mass} digits={3} unit="kg" stale={balance.stale} /></Row>
            <Row label={`${t('term.cg')} x`}><Value value={b.cg[0]} digits={4} unit="m" stale={balance.stale} /></Row>
            <Row label={`${t('term.cg')} z`}><Value value={b.cg[2]} digits={4} unit="m" stale={balance.stale} /></Row>
            <Row label={`${t('term.np')} x`}><Value value={b.neutralPoint} digits={4} unit="m" stale={balance.stale} /></Row>
            <Row label={t('term.margin')}><Value value={b.staticMargin} digits={1} unit="%" stale={balance.stale} /></Row>
            {INERTIA.map((k, i) => (
              <Row key={k} label={`${t('term.inertia')} ${k}`}><Value value={b.inertia[i]} digits={4} unit="kg·m²" stale={balance.stale} /></Row>
            ))}
          </>
        )}
      </Group>
      <Measured aircraft={aircraft} />
    </>
  );
}

function Measured({ aircraft }: { aircraft: Aircraft }) {
  const t = useT();
  const b = useBalance(aircraft).value;
  const m = aircraft.measured ?? {};
  const put = (key: string, fn: (m: NonNullable<Aircraft['measured']>) => void) => edit((p) => {
    const a = aircraftOf(p, aircraft.id)!;
    a.measured ??= {};
    fn(a.measured);
    if (!Object.keys(a.measured).length) delete a.measured;
  }, `${aircraft.id}.measured.${key}`);
  const toggle = <K extends 'mass' | 'cg' | 'inertia'>(key: K, start: NonNullable<Aircraft['measured']>[K]) => (on: boolean) => {
    put(key, (d) => {
      if (on) d[key] = start;
      else delete d[key];
    });
    seal();
  };
  return (
    <Group title={t('air.measured')}>
      <Row label={t('term.mass')}>
        <Check checked={m.mass !== undefined} onChange={toggle('mass', b?.mass ?? 1)} />
        {m.mass !== undefined && <Field className="measured" value={m.mass} onChange={(v) => put('mass', (d) => void (d.mass = v))} onDone={seal} step={0.001} digits={3} min={0.001} unit="kg" />}
      </Row>
      <Row label={t('term.cg')}><Check checked={!!m.cg} onChange={toggle('cg', b ? [...b.cg] : [0, 0, 0])} /></Row>
      {m.cg && <Position value={m.cg} onChange={(k, v) => put(`cg${k}`, (d) => void (d.cg![k] = v))} />}
      <Row label={t('term.inertia')}><Check checked={!!m.inertia} onChange={toggle('inertia', b ? [...b.inertia] : [0.1, 0.1, 0.1, 0])} /></Row>
      {m.inertia?.map((value, k) => (
        <Row key={k} label={INERTIA[k]}>
          <Field value={value} onChange={(v) => put(`inertia${k}`, (d) => void (d.inertia![k] = v))} onDone={seal} step={0.0005} digits={4} min={k < 3 ? 0.0001 : undefined} unit="kg·m²" />
        </Row>
      ))}
    </Group>
  );
}

const PLAN: { key: keyof Planform; step: number; digits: number; unit?: string; min: number; max: number }[] = [
  { key: 'span', step: 0.005, digits: 3, unit: 'm', min: 0.02, max: 100 },
  { key: 'chord', step: 0.001, digits: 3, unit: 'm', min: 0.005, max: 20 },
  { key: 'taper', step: 0.005, digits: 3, min: 0.05, max: 5 },
  { key: 'sweep', step: 0.1, digits: 1, unit: '°', min: -70, max: 70 },
  { key: 'dihedral', step: 0.1, digits: 1, unit: '°', min: -90, max: 90 },
  { key: 'twist', step: 0.05, digits: 2, unit: '°', min: -30, max: 30 },
];

function PlanformGroup({ aircraft, surface }: { aircraft: string; surface: Surface }) {
  const t = useT();
  // a drag always starts from the wing it began with, so nothing is lost on the way through a taper of one
  const run = useRef<{ from: Surface; key: string; last: Station[] } | null>(null);
  const now = planform(surface);
  const labels: Record<keyof Planform, string> = {
    span: t('term.span'), chord: t('air.rootChord'), taper: t('term.taper'), sweep: t('term.sweep'), dihedral: t('term.dihedral'), twist: t('air.tipTwist'),
  };
  const change = (key: keyof Planform, v: number) => {
    const before = run.current;
    const from = before && before.key === key && before.last === surface.stations ? before.from : surface;
    const next = setters[key](from, v);
    edit((p) => {
      const s = surfaceOf(p, aircraft, surface.id)!;
      s.stations = next.stations;
      s.controls = next.controls;
    }, `${surface.id}.${key}`);
    run.current = { from, key, last: next.stations };
  };
  const done = () => {
    run.current = null;
    seal();
  };
  return (
    <Group title={t('air.planform')}>
      {PLAN.map(({ key, ...f }) => (
        <Row key={key} label={labels[key]}>
          <Field value={now[key]} onChange={(v) => change(key, v)} onDone={done} label={labels[key]} {...f} />
        </Row>
      ))}
    </Group>
  );
}

function FoilPick({ foils, value, onChange, label }: { foils: Foil[]; value: string; onChange(id: string): void; label: string }) {
  const name = foils.find((f) => f.id === value)?.name ?? value;
  return (
    <div className="pick" title={name}>
      {name.replace(/^NACA /, '')}
      <Select value={value} options={foils.map((f) => ({ value: f.id, label: f.name }))} onChange={onChange} label={label} />
    </div>
  );
}

function StationTable({ aircraft, surface }: { aircraft: string; surface: Surface }) {
  const t = useT();
  const { foils } = useProject();
  const [picked, setPicked] = useState(0);
  const { stations } = surface;
  const on = Math.min(picked, stations.length - 1);
  const put = (i: number, key: keyof Station, v: number | string) => edit((p) => {
    Object.assign(surfaceOf(p, aircraft, surface.id)!.stations[i], { [key]: v });
  }, `${surface.id}.${i}.${key}`);
  const metres = (key: 'chord' | 'offset', title: string, width: number, min: number): Column<Station> => ({
    key, title, width,
    cell: (s, i) => <Field value={s[key]} onChange={(v) => put(i, key, v)} onDone={seal} step={0.001} scale={1000} digits={1} min={min} label={title} />,
  });
  const columns: Column<Station>[] = [
    { key: 'n', title: '', width: 18, cell: (_, i) => <span>{i + 1}</span> },
    {
      key: 'y', title: 'y', width: 42,
      cell: (s, i) => (
        <Field
          value={s.y} onChange={(v) => put(i, 'y', v)} onDone={seal} step={0.001} scale={1000} digits={0} label="y"
          min={i ? stations[i - 1].y + 0.001 : 0} max={stations[i + 1] ? stations[i + 1].y - 0.001 : undefined}
        />
      ),
    },
    metres('chord', t('term.chord'), 46, 0.001),
    metres('offset', t('term.offset'), 46, -Infinity),
    {
      key: 'dihedral', title: t('term.dihedral'), width: 54,
      cell: (s, i) => (
        <Field
          value={s.dihedral} onChange={(v) => put(i, 'dihedral', v)} onDone={seal} step={0.1} digits={1} min={-90} max={90}
          disabled={i === stations.length - 1} label={t('term.dihedral')}
        />
      ),
    },
    {
      key: 'twist', title: t('term.twist'), width: 40,
      cell: (s, i) => <Field value={s.twist} onChange={(v) => put(i, 'twist', v)} onDone={seal} step={0.1} digits={1} min={-45} max={45} label={t('term.twist')} />,
    },
    {
      key: 'foil', title: t('term.section'), align: 'left',
      cell: (s, i) => <FoilPick foils={foils} value={s.foil} onChange={(v) => { put(i, 'foil', v); seal(); }} label={t('term.section')} />,
    },
  ];
  const setAll = (next: Station[]) => edit((p) => void (surfaceOf(p, aircraft, surface.id)!.stations = next));
  return (
    <section className="group flush tight">
      <header><span>{t('air.stations')}</span><span className="units">mm, °</span></header>
      <DataTable
        rows={stations} columns={columns} selected={on} onSelect={setPicked}
        foot={(
          <>
            <Button onClick={() => { setAll(addStation(stations, on)); setPicked(on + 1); }}>{t('edit.add')}</Button>
            <Button disabled={stations.length < 3} onClick={() => setAll(stations.filter((_, i) => i !== on))}>{t('edit.remove')}</Button>
          </>
        )}
      />
    </section>
  );
}

const ROLES: ControlRole[] = ['flap', 'aileron', 'elevator', 'rudder'];
const USUAL: Record<Surface['role'], ControlRole> = { wing: 'aileron', tail: 'elevator', fin: 'rudder' };

function Controls({ aircraft, surface }: { aircraft: string; surface: Surface }) {
  const t = useT();
  const tip = surface.stations[surface.stations.length - 1].y;
  const put = (id: string, key: string, fn: (c: Control) => void) => edit((p) => {
    fn(surfaceOf(p, aircraft, surface.id)!.controls.find((c) => c.id === id)!);
  }, `${id}.${key}`);
  const add = () => edit((p) => {
    const role = USUAL[surface.role];
    const s = surfaceOf(p, aircraft, surface.id)!;
    s.controls.push({ id: uid(role, allIds(p)), role, from: role === 'aileron' ? 0.6 * tip : 0, to: tip, hinge: 0.75, deflection: 0, limits: [-20, 20] });
  });
  const remove = (id: string) => edit((p) => {
    const s = surfaceOf(p, aircraft, surface.id)!;
    s.controls = s.controls.filter((c) => c.id !== id);
  });
  return (
    <Group title={t('air.controls')} actions={<Button onClick={add}>{t('edit.add')}</Button>}>
      {surface.controls.map((c) => (
        <div key={c.id} className="block">
          <header><span>{t(`term.${c.role}`)}</span><Button onClick={() => remove(c.id)}>{t('edit.remove')}</Button></header>
          <Row wide label={t('air.role')}>
            <Select value={c.role} options={ROLES.map((r) => ({ value: r, label: t(`term.${r}`) }))} onChange={(v) => { put(c.id, 'role', (d) => void (d.role = v)); seal(); }} />
          </Row>
          <Row wide label={t('air.between')}>
            <Field value={c.from} onChange={(v) => put(c.id, 'from', (d) => void (d.from = v))} onDone={seal} step={0.001} scale={1000} digits={0} min={0} max={c.to - 0.001} unit="mm" label={t('term.from')} />
            <Field value={c.to} onChange={(v) => put(c.id, 'to', (d) => void (d.to = v))} onDone={seal} step={0.001} scale={1000} digits={0} min={c.from + 0.001} max={tip} unit="mm" label={t('term.to')} />
          </Row>
          <Row wide label={t('air.hinge')}>
            <Field value={c.hinge} onChange={(v) => put(c.id, 'hinge', (d) => void (d.hinge = v))} onDone={seal} step={0.005} scale={100} digits={1} min={0.3} max={0.95} unit="%" />
          </Row>
          <Row wide label={t('air.deflection')}>
            <Field value={c.deflection} onChange={(v) => put(c.id, 'deflection', (d) => void (d.deflection = v))} onDone={seal} step={0.1} digits={1} min={c.limits[0]} max={c.limits[1]} unit="°" />
          </Row>
          <Row wide label={t('air.limits')}>
            {([0, 1] as const).map((k) => (
              <Field
                key={k} value={c.limits[k]} onChange={(v) => put(c.id, `limit${k}`, (d) => void (d.limits[k] = v))} onDone={seal} step={0.5} digits={1}
                min={k ? 0 : -60} max={k ? 60 : 0} unit="°"
              />
            ))}
          </Row>
        </div>
      ))}
    </Group>
  );
}

export function SurfaceInspector({ aircraft, surface }: { aircraft: Aircraft; surface: Surface }) {
  const t = useT();
  const put = (key: string, fn: (s: Surface) => void) => edit((p) => fn(surfaceOf(p, aircraft.id, surface.id)!), `${surface.id}.${key}`);
  const { mesh } = surface;
  return (
    <>
      <PlanformGroup key={surface.id} aircraft={aircraft.id} surface={surface} />
      <StationTable key={`t${surface.id}`} aircraft={aircraft.id} surface={surface} />
      <Controls aircraft={aircraft.id} surface={surface} />
      <Group title={t('air.placement')}>
        <Position value={surface.position} onChange={(k, v) => put(`position${k}`, (s) => void (s.position[k] = v))} />
        <Row label={t('term.incidence')}>
          <Field value={surface.incidence} onChange={(v) => put('incidence', (s) => void (s.incidence = v))} onDone={seal} step={0.1} digits={1} min={-45} max={45} unit="°" />
        </Row>
        <Row label={t('term.mirrored')}>
          <Check checked={surface.mirrored} onChange={(v) => { put('mirrored', (s) => void (s.mirrored = v)); seal(); }} />
        </Row>
      </Group>
      <Group title={t('air.structure')}>
        <Row label={t('term.mass')}>
          <Field value={surface.mass} onChange={(v) => put('mass', (s) => void (s.mass = v))} onDone={seal} step={0.005} digits={3} min={0} unit="kg" />
        </Row>
      </Group>
      <Group title={t('air.mesh')}>
        <Row label={t('air.mesh')}>
          <Select
            value={mesh ? 'fixed' : 'auto'} options={[{ value: 'auto', label: t('air.auto') }, { value: 'fixed', label: t('air.fixed') }]}
            onChange={(v) => {
              put('mesh', (s) => {
                if (v === 'fixed') s.mesh = { chordwise: 8, spanwise: 24 };
                else delete s.mesh;
              });
              seal();
            }}
          />
        </Row>
        {mesh && (['chordwise', 'spanwise'] as const).map((k) => (
          <Row key={k} label={t(`air.${k}`)}>
            <Field value={mesh[k]} onChange={(v) => put(k, (s) => void (s.mesh![k] = Math.round(v)))} onDone={seal} step={1} digits={0} min={2} max={k === 'chordwise' ? 30 : 100} />
          </Row>
        ))}
      </Group>
    </>
  );
}

export function BodyInspector({ aircraft, body }: { aircraft: Aircraft; body: Body }) {
  const t = useT();
  const [picked, setPicked] = useState(0);
  const { sections } = body;
  const on = Math.min(picked, sections.length - 1);
  const put = (key: string, fn: (b: Body) => void) => edit((p) => fn(bodyOf(p, aircraft.id, body.id)!), `${body.id}.${key}`);
  const column = (key: keyof BodySection, title: string, more: { min?: number; max?: number; scale?: number; step?: number }): Column<BodySection> => ({
    key, title,
    cell: (s, i) => (
      <Field
        value={s[key]} onChange={(v) => put(`${i}.${key}`, (b) => void (b.sections[i][key] = v))} onDone={seal} step={0.001} scale={1000} digits={1} label={title} {...more}
        {...(key === 'x' ? { min: i ? sections[i - 1].x + 0.001 : undefined, max: sections[i + 1] ? sections[i + 1].x - 0.001 : undefined } : {})}
      />
    ),
  });
  const columns: Column<BodySection>[] = [
    { key: 'n', title: '', width: 22, cell: (_, i) => <span>{i + 1}</span> },
    column('x', 'x', {}), column('z', 'z', {}), column('width', t('air.width'), { min: 0.0005 }), column('height', t('air.height'), { min: 0.0005 }),
    column('square', t('air.square'), { min: 1, max: 10, scale: 1, step: 0.1 }),
  ];
  const add = () => {
    const [a, b] = [sections[on], sections[on + 1]];
    const mid = (k: keyof BodySection) => (a[k] + b[k]) / 2;
    const made = b ? { x: mid('x'), z: mid('z'), width: mid('width'), height: mid('height'), square: mid('square') } : { ...a, x: 2 * a.x - (sections[on - 1]?.x ?? a.x - 0.1) };
    put('sections', (d) => void d.sections.splice(on + 1, 0, made));
    seal();
    setPicked(on + 1);
  };
  return (
    <>
      <Group title={t('air.placement')}>
        <Position value={body.position} onChange={(k, v) => put(`position${k}`, (b) => void (b.position[k] = v))} />
      </Group>
      <Group title={t('air.structure')}>
        <Row label={t('term.mass')}>
          <Field value={body.mass} onChange={(v) => put('mass', (b) => void (b.mass = v))} onDone={seal} step={0.005} digits={3} min={0} unit="kg" />
        </Row>
      </Group>
      <section className="group flush tight">
        <header><span>{t('air.sections')}</span><span className="units">mm</span></header>
        <DataTable
          rows={sections} columns={columns} selected={on} onSelect={setPicked}
          foot={(
            <>
              <Button onClick={add}>{t('edit.add')}</Button>
              <Button disabled={sections.length < 3} onClick={() => { put('sections', (b) => void b.sections.splice(on, 1)); seal(); }}>{t('edit.remove')}</Button>
            </>
          )}
        />
      </section>
    </>
  );
}

export function MassesInspector({ aircraft }: { aircraft: Aircraft }) {
  const t = useT();
  const [picked, setPicked] = useState(0);
  const on = Math.min(picked, aircraft.masses.length - 1);
  const put = (key: string, fn: (a: Aircraft) => void) => edit((p) => fn(aircraftOf(p, aircraft.id)!), `${aircraft.id}.${key}`);
  const columns: Column<Mass>[] = [
    {
      key: 'name', title: t('term.name'), align: 'left',
      cell: (m, i) => (
        <input
          key={m.name} className="text" defaultValue={m.name} aria-label={t('term.name')} title={m.name} spellCheck={false}
          onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
          onBlur={(e) => { const v = e.target.value.trim(); if (v) put(`name${i}`, (a) => void (a.masses[i].name = v)); seal(); }}
        />
      ),
    },
    {
      key: 'mass', title: 'g', width: 44,
      cell: (m, i) => <Field value={m.mass} onChange={(v) => put(`mass${i}`, (a) => void (a.masses[i].mass = v))} onDone={seal} step={0.001} scale={1000} digits={0} min={0} label={t('term.mass')} />,
    },
    ...AXES.map((name, k): Column<Mass> => ({
      key: name, title: name, width: 42,
      cell: (m, i) => <Field value={m.position[k]} onChange={(v) => put(`${name}${i}`, (a) => void (a.masses[i].position[k] = v))} onDone={seal} step={0.001} scale={1000} digits={0} label={name} />,
    })),
  ];
  const add = () => {
    edit((p) => {
      const a = aircraftOf(p, aircraft.id)!;
      a.masses.push({ id: uid('mass', allIds(p)), name: freeName(t('air.newMass'), a.masses.map((m) => m.name)), mass: 0.05, position: [0, 0, 0] });
    });
    setPicked(aircraft.masses.length);
  };
  return (
    <>
      <section className="group flush tight">
        <header><span>{t('air.pointMasses')}</span><span className="units">g, mm</span></header>
        <DataTable
          rows={aircraft.masses} columns={columns} selected={on} onSelect={setPicked} rowKey={(m) => m.id}
          foot={(
            <>
              <Button onClick={add}>{t('edit.add')}</Button>
              <Button disabled={on < 0} onClick={() => { put('masses', (a) => void a.masses.splice(on, 1)); seal(); }}>{t('edit.remove')}</Button>
            </>
          )}
        />
      </section>
      <Group title={t('air.structureMass')}>
        {aircraft.surfaces.map((s, i) => (
          <Row key={s.id} label={s.name}>
            <Field value={s.mass} onChange={(v) => put(`surface${i}`, (a) => void (a.surfaces[i].mass = v))} onDone={seal} step={0.005} digits={3} min={0} unit="kg" />
          </Row>
        ))}
        {aircraft.bodies.map((b, i) => (
          <Row key={b.id} label={b.name}>
            <Field value={b.mass} onChange={(v) => put(`body${i}`, (a) => void (a.bodies[i].mass = v))} onDone={seal} step={0.005} digits={3} min={0} unit="kg" />
          </Row>
        ))}
      </Group>
    </>
  );
}
