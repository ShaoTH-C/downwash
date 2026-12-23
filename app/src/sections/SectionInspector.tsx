import { useMemo, type ReactNode } from 'react';
import { EngineError, run } from '../engine/client';
import type { FoilShape } from '../engine/calls';
import { errorText, useT, type Key } from '../i18n';
import { edit, foilOf, freeName, seal, useProject } from '../model/store';
import type { Foil, FoilBase, FoilEdit } from '../model/types';
import { flash } from '../shell/status';
import { Button, Group, Note, Row, Select, TextField, Value } from '../ui/controls';
import { Field } from '../ui/Field';
import { openMenu } from '../ui/Menu';
import { prefs, usePref } from '../ui/theme';
import { isFlap, newEdit, OPS, reaches, withoutFlaps } from './edits';
import { PolarSettings } from './PolarSettings';
import { useCore, useShape } from './state';
import './sections.css';

const KINDS: FoilBase['kind'][] = ['naca', 'points', 'spline', 'blend'];
const CONTROLS = 8;

function Num({ label, value, onChange, percent, digits, step, unit, min, max }: {
  label: string; value: number; onChange(v: number): void; percent?: boolean; digits?: number; step?: number; unit?: string; min?: number; max?: number;
}) {
  const props = percent ? { scale: 100, digits: digits ?? 2, step: step ?? 0.001, unit: '%' } : { digits: digits ?? 2, step: step ?? 0.01, unit };
  return (
    <Row label={label}>
      <Field value={value} label={label} min={min} max={max} onChange={onChange} onDone={seal} {...props} />
    </Row>
  );
}

export function SectionInspector({ foil }: { foil: Foil }) {
  const t = useT();
  const lang = usePref('lang');
  const shape = useShape(useProject(), foil);
  const m = shape.state === 'failed' ? undefined : shape.value;
  return (
    <>
      <BaseGroup foil={foil} />
      <EditsGroup foil={foil} measured={m} />
      <Group title={t('sec.measured')}>
        {shape.state === 'failed' && <Note kind="warn">{errorText(lang, shape.error!.code, shape.error!.values)}</Note>}
        <Row label={t('sec.thickness')}><Value value={m?.thickness[0]} scale={100} digits={2} unit="%" /></Row>
        <Row label={t('sec.thicknessAt')}><Value value={m?.thickness[1]} scale={100} digits={1} unit="%" /></Row>
        <Row label={t('sec.camber')}><Value value={m?.camberMax[0]} scale={100} digits={2} unit="%" /></Row>
        <Row label={t('sec.camberAt')}><Value value={m?.camberMax[1]} scale={100} digits={1} unit="%" /></Row>
        <Row label={t('term.noseRadius')}><Value value={m?.noseRadius} scale={100} digits={3} unit="%" /></Row>
        <Row label={t('term.trailingGap')}><Value value={m?.gap} scale={100} digits={3} unit="%" /></Row>
        <Row label={t('sec.trailingAngle')}><Value value={m?.trailingAngle} digits={1} unit="°" /></Row>
        <Row label={t('term.area')}><Value value={m?.area} digits={4} unit="c²" /></Row>
      </Group>
      <PolarSettings foil={foil} />
    </>
  );
}

function BaseGroup({ foil }: { foil: Foil }) {
  const t = useT();
  const project = useProject();
  const { base } = foil;
  const change = (recipe: (f: Foil) => void, key?: string) => edit((p) => recipe(foilOf(p, foil.id)!), key && `foil.${foil.id}.${key}`);
  const core = useMemo(() => withoutFlaps(foil), [foil]);
  const plain = useCore(project, core).points;
  const partners = project.foils.filter((f) => !reaches(project.foils, f.id, foil.id));

  // the shape on screen becomes the new base; flaps stay edits
  const bake = (next: FoilBase) => change((f) => {
    f.base = next;
    f.edits = f.edits.filter(isFlap);
  });
  const fit = async (controls: number) => {
    if (!plain) return;
    try {
      bake({ kind: 'spline', ...await run('foil.fit', { points: plain, controls }) });
    } catch (err) {
      if (!(err instanceof EngineError)) throw err;
      flash(errorText(prefs.get().lang, err.code, err.values), 'error');
    }
  };
  const turnInto = (kind: FoilBase['kind']) => {
    if (kind === base.kind) return;
    if (kind === 'naca') change((f) => void (f.base = { kind, code: '2412' }));
    else if (kind === 'points' && plain) bake({ kind, points: plain });
    else if (kind === 'spline') void fit(CONTROLS);
    else if (kind === 'blend' && partners[0]) change((f) => void (f.base = { kind, a: partners[0].id, b: (partners[1] ?? partners[0]).id, t: 0.5 }));
  };
  const partner = (side: 'a' | 'b', label: string) => base.kind === 'blend' && (
    <Row label={label}>
      <Select
        value={base[side]}
        options={partners.map((f) => ({ value: f.id, label: f.name }))}
        onChange={(v) => change((f) => void (f.base.kind === 'blend' && (f.base[side] = v)))}
      />
    </Row>
  );

  return (
    <Group
      title={t('sec.base')}
      actions={base.kind !== 'spline' && <Button disabled={!plain} onClick={() => void fit(CONTROLS)}>{t('sec.toSpline')}</Button>}
    >
      <Row label={t('sec.kind')}>
        <Select
          value={base.kind}
          options={KINDS.filter((k) => k !== 'blend' || base.kind === k || partners.length).map((value) => ({ value, label: t(`sec.kind.${value}` as Key) }))}
          onChange={turnInto}
        />
      </Row>
      {base.kind === 'naca' && (
        <Row label="NACA">
          <TextField
            value={base.code}
            label="NACA"
            onChange={(v) => {
              const code = v.replace(/naca/i, '').trim();
              if (!code) return;
              edit((p) => {
                const f = foilOf(p, foil.id)!;
                if (f.name === `NACA ${base.code}`) f.name = freeName(`NACA ${code}`, p.foils.filter((o) => o.id !== f.id).map((o) => o.name));
                f.base = { kind: 'naca', code };
              });
            }}
          />
        </Row>
      )}
      {base.kind === 'points' && (
        <>
          {base.file && <Row label={t('sec.file')} wide><div className="value">{base.file}</div></Row>}
          <Row label={t('sec.points')}><Value value={base.points.length} digits={0} /></Row>
        </>
      )}
      {base.kind === 'spline' && (
        <Row label={t('sec.controls')}>
          <div className="value">{base.upper.length}</div>
          <Button disabled={!plain || base.upper.length <= 5} onClick={() => void fit(base.upper.length - 1)}>−</Button>
          <Button disabled={!plain || base.upper.length >= 40} onClick={() => void fit(base.upper.length + 1)}>+</Button>
        </Row>
      )}
      {partner('a', 'A')}
      {partner('b', 'B')}
      {base.kind === 'blend' && (
        <Num label={t('sec.share')} value={base.t} percent digits={1} step={0.01} min={0} max={1} onChange={(v) => change((f) => void (f.base.kind === 'blend' && (f.base.t = v)), 't')} />
      )}
    </Group>
  );
}

function EditsGroup({ foil, measured }: { foil: Foil; measured?: FoilShape }) {
  const t = useT();
  const change = (recipe: (edits: FoilEdit[]) => void, key?: string) => edit((p) => recipe(foilOf(p, foil.id)!.edits), key && `foil.${foil.id}.${key}`);
  const add = (at: Element) => openMenu(OPS.map((op) => ({
    label: t(`sec.op.${op}` as Key), run: () => change((edits) => void edits.push(newEdit(op, measured))),
  })), at);
  const swap = (i: number, j: number) => change((edits) => {
    [edits[i], edits[j]] = [edits[j], edits[i]];
  });
  return (
    <Group title={t('sec.edits')} actions={<span data-add onClick={(e) => add(e.currentTarget)}><Button>{t('edit.add')}</Button></span>}>
      {foil.edits.map((e, i) => (
        <div key={i} className="block sec-edit">
          <header>
            <span>{t(`sec.op.${e.op}` as Key)}</span>
            <span className="actions">
              <Button disabled={i === 0} onClick={() => swap(i, i - 1)}>{t('sec.up')}</Button>
              <Button disabled={i === foil.edits.length - 1} onClick={() => swap(i, i + 1)}>{t('sec.down')}</Button>
              <Button onClick={() => change((edits) => void edits.splice(i, 1))}>{t('edit.remove')}</Button>
            </span>
          </header>
          <EditFields e={e} measured={measured} set={(patch, key) => change((edits) => void Object.assign(edits[i], patch), `${i}.${key}`)} />
        </div>
      ))}
    </Group>
  );
}

function EditFields({ e, measured, set }: { e: FoilEdit; measured?: FoilShape; set(patch: Partial<Record<string, number>>, key: string): void }): ReactNode {
  const t = useT();
  const num = (key: string, label: Key, value: number, more: Partial<Parameters<typeof Num>[0]> = {}) => (
    <Num key={key} label={t(label)} value={value} percent onChange={(v) => set({ [key]: v }, key)} {...more} />
  );
  const angle = { percent: false, digits: 1, step: 0.5, unit: '°', min: -60, max: 60 };
  switch (e.op) {
    case 'thickness': return [
      num('max', 'sec.max', e.max, { min: 0.005, max: 0.6 }),
      num('at', 'term.position', e.at ?? measured?.thickness[1] ?? 0.3, { min: 0.05, max: 0.95, digits: 1, step: 0.005 }),
    ];
    case 'camber': return [
      num('max', 'sec.max', e.max, { min: -0.3, max: 0.3 }),
      num('at', 'term.position', e.at ?? measured?.camberMax[1] ?? 0.4, { min: 0.05, max: 0.95, digits: 1, step: 0.005 }),
    ];
    case 'noseRadius': return [
      num('factor', 'sec.factor', e.factor, { percent: false, digits: 2, step: 0.02, unit: '×', min: 0 }),
      num('blend', 'sec.blend', e.blend, { digits: 1, step: 0.005, min: 0.005, max: 1 }),
    ];
    case 'trailingGap': return [
      num('gap', 'sec.gap', e.gap, { step: 0.0005, min: 0, max: 0.2 }),
      num('blend', 'sec.blend', e.blend, { digits: 1, step: 0.01, min: 0.005, max: 1 }),
    ];
    case 'flap':
    case 'noseFlap': return [
      num('x', 'sec.hingeX', e.x, { digits: 1, step: 0.005, min: 0.01, max: 0.99 }),
      num('y', 'sec.hingeY', e.y, { digits: 0, step: 0.05, min: 0, max: 1 }),
      num('angle', 'sec.angle', e.angle, angle),
    ];
    case 'smooth': return num('amount', 'sec.amount', e.amount, { digits: 0, step: 0.02, min: 0, max: 1 });
  }
}
