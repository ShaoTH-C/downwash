import { useMemo, useState } from 'react';
import type { Mode, Modes } from '../engine/calls';
import { run } from '../engine/client';
import { useT, type Key } from '../i18n';
import { hash, useTask } from '../model/results';
import { aircraftOf, studyOf, useRested } from '../model/store';
import type { Study } from '../model/types';
import { Tabs, Value } from '../ui/controls';
import { cx, fmt, fmtSig } from '../ui/format';
import { Plot, type Series } from '../ui/Plot';
import { createStore, useStore } from '../ui/store';
import { DataTable } from '../ui/Table';
import { usePref } from '../ui/theme';
import { branches } from './branches';
import { useControlNames } from './controls';
import './docks.css';
import { locusTask } from './locus';
import { sectionPolars, unnamed } from './polar';
import { refusal } from './refusal';
import { define, useStudyRun } from './run';
import { foilsOf } from './tasks';

type ModesStudy = Extract<Study, { kind: 'modes' }>;

// the binding leaves out what a mode or an aircraft does not have
export interface ModeAnswer extends Omit<Mode, 'period' | 'half'> {
  period: number | null;
  half: number | null;
}

export interface ModesAnswer extends Omit<Modes, 'trim' | 'modes'> {
  trim: Omit<Modes['trim'], 'elevator'> & { elevator: number | null };
  modes: ModeAnswer[];
}

export const modesView = createStore({ mode: 0 });

define('modes', {
  manual: false,
  task(project, study: ModesStudy) {
    const found = aircraftOf(project, study.aircraft);
    if (!found) return null;
    const aircraft = unnamed(found);
    const foils = foilsOf(project, found);
    const bare = { ...study, id: '', name: '' };
    return {
      key: hash(['study.modes', aircraft, foils, bare]),
      slot: `study:${study.id}`,
      label: study.name,
      async run(io) {
        const polars = await sectionPolars(project, aircraft, foils, bare, io);
        return await run('motion.modes', { aircraft, foils, study: bare, polars }, { signal: io.signal }) as ModesAnswer;
      },
    };
  },
});

const COEFFICIENTS = ['CL', 'CD', 'CY', 'Cl', 'Cm', 'Cn'];
const BY = [['', '0'], ['V', 'V'], ['a', 'α'], ['b', 'β'], ['p', 'p'], ['q', 'q'], ['r', 'r']];
const REAL = { label: 'Re', unit: '1/s' };
const IMAGINARY = { label: 'Im', unit: 'rad/s' };
const AXES = [{ x: 0 }, { y: 0 }];

function root(m: ModeAnswer) {
  const re = fmtSig(m.re, 4).replace('-', '\u2212');
  return m.im ? `${re} ± ${fmtSig(Math.abs(m.im), 4)}i` : re;
}

export function ModesDock({ study }: { study: ModesStudy }) {
  const t = useT();
  const lang = usePref('lang');
  const [tab, setTab] = useState<'modes' | 'derivatives'>('modes');
  const { mode } = useStore(modesView, (v) => v);
  const r = useStudyRun<ModesAnswer>(study);
  const failed = r.state === 'failed' ? r.error : undefined;
  const v = failed ? undefined : r.value;
  const name = (m: ModeAnswer) => t((m.name === 'other' ? 'st.other' : `term.${m.name}`) as Key);
  const series = useMemo<Series[]>(() => (v?.modes ?? []).map((m, i) => ({
    name: name(m), color: i, marks: true, stale: r.stale, x: m.im ? [m.re, NaN, m.re] : [m.re], y: m.im ? [m.im, NaN, -m.im] : [0],
  })), [v, r.stale, lang]);
  const rest = useRested();
  const path = useMemo(() => {
    const s = studyOf(rest, study.id);
    return s?.kind === 'modes' ? locusTask(rest, s) : null;
  }, [rest, study.id]);
  const locus = useTask(path, r.state === 'done' && !r.stale);
  const arriving = locus.state === 'running' && locus.parts.length > 0;
  const steps = arriving ? locus.parts : locus.value;
  const lines = useMemo(() => (v && steps ? branches(steps, v.modes.map((m) => m.name), r.stale || (!arriving && locus.stale)) : []), [v, steps, r.stale, arriving, locus.stale]);
  const roots = useMemo(() => [...lines, ...series], [lines, series]);
  const controlName = useControlNames(study.aircraft);
  const controls = Object.keys(v?.derivatives ?? {}).filter((k) => k.startsWith('CL.')).map((k) => k.slice(2));

  return (
    <>
      <Tabs<typeof tab> value={tab} items={[{ value: 'modes', label: t('study.modes') }, { value: 'derivatives', label: t('st.derivatives') }]} onChange={setTab} />
      <div className="dock-body">
        {failed && <div className="blank">{refusal(lang, failed)}</div>}
        {v && tab === 'modes' && (
          <div className={cx('st-modes', r.stale && 'st-stale')}>
            <Plot equal legend={false} name={`${study.id}-roots`} x={REAL} y={IMAGINARY} series={roots} lines={AXES} />
            <div>
              <div className="st-trim">
                <span>{t('term.trim')}</span>
                <span>α</span><Value value={v.trim.alpha} digits={2} unit="°" />
                {v.trim.elevator !== null && <><span>{t('term.elevator')}</span><Value value={v.trim.elevator} digits={2} unit="°" /></>}
                <span>{t('st.glideAngle')}</span><Value value={v.trim.gamma} digits={2} unit="°" />
                <span>V</span><Value value={v.trim.speed} digits={2} unit="m/s" />
              </div>
              <DataTable
                rows={v.modes}
                selected={mode}
                onSelect={(i) => modesView.set({ mode: i })}
                columns={[
                  { key: 'name', title: t('term.mode'), align: 'left', width: 98, cell: (m, i) => <span><i className="st-dot" style={{ background: `var(--s${(i % 6) + 1})` }} />{name(m)}</span> },
                  { key: 'root', title: t('st.root'), unit: '1/s', width: 118, cell: (m) => <span>{root(m)}</span> },
                  { key: 'wn', title: 'ωₙ', unit: 'rad/s', width: 64, cell: (m) => <span>{fmtSig(m.wn, 3)}</span> },
                  { key: 'zeta', title: 'ζ', width: 44, cell: (m) => <span>{fmt(m.zeta, 3)}</span> },
                  { key: 'period', title: t('term.period'), unit: 's', width: 58, cell: (m) => <span>{m.period === null ? '' : fmtSig(m.period, 3)}</span> },
                  { key: 'half', title: 'T½', unit: 's', width: 52, cell: (m) => <span>{m.half !== null && m.half > 0 ? fmtSig(m.half, 3) : ''}</span> },
                  { key: 'double', title: 'T₂', unit: 's', width: 42, cell: (m) => <span>{m.half !== null && m.half < 0 ? fmtSig(-m.half, 3) : ''}</span> },
                  { key: 'level', title: t('term.level'), width: 40, cell: (m) => <span>{m.level ?? ''}</span> },
                ]}
              />
            </div>
          </div>
        )}
        {v && tab === 'derivatives' && (
          <div className={cx('st-scroll', r.stale && 'st-stale')}>
            <DataTable
              rows={COEFFICIENTS}
              columns={[
                { key: 'name', title: '', align: 'left', width: 48, cell: (c) => <span>{c}</span> },
                ...BY.map(([by, title]) => ({ key: by || '0', title, cell: (c: string) => <span>{fmt(v.derivatives[c + by], 4)}</span> })),
                ...controls.map((k) => ({ key: k, title: controlName(k.slice(1)), cell: (c: string) => <span>{fmt(v.derivatives[c + k], 4)}</span> })),
              ]}
            />
          </div>
        )}
      </div>
    </>
  );
}
