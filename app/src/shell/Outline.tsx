import { useState, type KeyboardEvent, type ReactNode } from 'react';
import { errorText, useT, type Key, type T } from '../i18n';
import { addAircraft, addBody, addStudy, addSurface } from '../model/make';
import { allIds, edit, freeName, select, uid, useProject, useSelection, type Selection } from '../model/store';
import type { Project, Study, Surface } from '../model/types';
import { addSectionItems } from '../sections/add';
import { useStudyRun } from '../studies/registry';
import { cx } from '../ui/format';
import { openMenu, type MenuItem } from '../ui/Menu';
import { usePref } from '../ui/theme';

interface Row {
  id: string;
  depth: number;
  label: string;
  sel?: Selection;
  head?: boolean;
  fold?: boolean;
  add?(at: Element): void;
  rename?(name: string): void;
  copy?(): void;
  remove?(): void;
  mark?: ReactNode;
}

const same = (a: Selection, b: Selection | undefined) => !!b && JSON.stringify(a) === JSON.stringify(b);

function foilUsed(p: Project, id: string) {
  return p.aircraft.some((a) => a.surfaces.some((s) => s.stations.some((st) => st.foil === id)))
    || p.foils.some((f) => f.base.kind === 'blend' && (f.base.a === id || f.base.b === id))
    || p.studies.some((s) => (s.kind === 'section' && s.foil === id) || (s.kind === 'tunnel' && s.subject.kind === 'section' && s.subject.id === id));
}

function StudyMark({ study }: { study: Study }) {
  const t = useT();
  const lang = usePref('lang');
  const run = useStudyRun(study);
  if (!run.available) return null;
  if (run.state === 'running') return <span className="mark busy">{run.total > 0 ? `${Math.round((100 * run.done) / run.total)}%` : t('state.running')}</span>;
  if (run.state === 'failed' && run.error) return <span className={run.error.code === 'unavailable' ? 'mark' : 'mark error'}>{errorText(lang, run.error.code, run.error.values)}</span>;
  if (run.stale) return <span className="mark">{t('state.stale')}</span>;
  if (run.remark) return <span className="mark">{t(run.remark)}</span>;
  if (run.state === 'idle' && run.manual) return <span className="mark">{t('state.none')}</span>;
  return null;
}

const STUDY_KINDS: Study['kind'][] = ['section', 'polar', 'modes', 'flight', 'motion', 'tunnel'];

function build(p: Project, t: T, closed: Set<string>): Row[] {
  const rows: Row[] = [];
  const pick = (run: () => Selection | undefined) => () => {
    const s = run();
    if (s) select(s);
  };

  rows.push({
    id: 'sections', depth: 0, label: t('outline.sections'), head: true, fold: true,
    add: (el) => openMenu(addSectionItems(), el),
  });
  if (!closed.has('sections')) {
    for (const f of p.foils) {
      rows.push({
        id: `foil:${f.id}`, depth: 1, label: f.name, sel: { kind: 'foil', id: f.id },
        rename: (name) => edit((d) => void (d.foils.find((x) => x.id === f.id)!.name = name)),
        copy: pick(() => {
          const id = uid('foil', allIds(p));
          edit((d) => void d.foils.push({ ...f, id, name: freeName(`${f.name} ${t('edit.copy')}`, d.foils.map((x) => x.name)) }));
          return { kind: 'foil', id };
        }),
        remove: foilUsed(p, f.id) ? undefined : () => edit((d) => void d.foils.splice(d.foils.findIndex((x) => x.id === f.id), 1)),
      });
    }
  }

  rows.push({
    id: 'aircraft', depth: 0, label: t('outline.aircraft'), head: true, fold: true,
    add: pick(() => {
      let id = '';
      edit((d) => void (id = addAircraft(d, t('new.aircraft'), t('new.wing')).id));
      return { kind: 'aircraft', id };
    }),
  });
  if (!closed.has('aircraft')) {
    for (const a of p.aircraft) {
      const at = (d: Project) => d.aircraft.find((x) => x.id === a.id)!;
      const surface = (role: Surface['role'], name: Key) => ({
        label: t(name),
        run: pick(() => {
          let id = '';
          edit((d) => void (id = addSurface(d, at(d), role, t(name)).id));
          return { kind: 'surface', aircraft: a.id, id };
        }),
      });
      rows.push({
        id: `aircraft:${a.id}`, depth: 1, label: a.name, sel: { kind: 'aircraft', id: a.id }, fold: true,
        add: (el) => openMenu([
          surface('wing', 'new.wing'), surface('tail', 'new.tail'), surface('fin', 'new.fin'),
          {
            label: t('new.body'),
            run: pick(() => {
              let id = '';
              edit((d) => void (id = addBody(d, at(d), t('new.body')).id));
              return { kind: 'body', aircraft: a.id, id };
            }),
          },
        ], el),
        rename: (name) => edit((d) => void (at(d).name = name)),
        remove: () => edit((d) => {
          d.aircraft.splice(d.aircraft.findIndex((x) => x.id === a.id), 1);
          d.studies = d.studies.filter((s) => !('aircraft' in s && s.aircraft === a.id) && !(s.kind === 'tunnel' && s.subject.kind === 'aircraft' && s.subject.id === a.id));
        }),
      });
      if (closed.has(`aircraft:${a.id}`)) continue;
      for (const s of a.surfaces) {
        rows.push({
          id: `surface:${s.id}`, depth: 2, label: s.name, sel: { kind: 'surface', aircraft: a.id, id: s.id },
          rename: (name) => edit((d) => void (at(d).surfaces.find((x) => x.id === s.id)!.name = name)),
          copy: pick(() => {
            const id = uid(s.role, allIds(p));
            edit((d) => void at(d).surfaces.push({
              ...s, id, name: freeName(`${s.name} ${t('edit.copy')}`, a.surfaces.map((x) => x.name)),
              controls: s.controls.map((c, i) => ({ ...c, id: uid(c.role, [...allIds(d), id]) + (i ? `_${i}` : '') })),
            }));
            return { kind: 'surface', aircraft: a.id, id };
          }),
          remove: () => edit((d) => void at(d).surfaces.splice(at(d).surfaces.findIndex((x) => x.id === s.id), 1)),
        });
      }
      for (const b of a.bodies) {
        rows.push({
          id: `body:${b.id}`, depth: 2, label: b.name, sel: { kind: 'body', aircraft: a.id, id: b.id },
          rename: (name) => edit((d) => void (at(d).bodies.find((x) => x.id === b.id)!.name = name)),
          remove: () => edit((d) => void at(d).bodies.splice(at(d).bodies.findIndex((x) => x.id === b.id), 1)),
        });
      }
      rows.push({ id: `masses:${a.id}`, depth: 2, label: t('outline.masses'), sel: { kind: 'masses', aircraft: a.id } });
    }
  }

  rows.push({
    id: 'studies', depth: 0, label: t('outline.studies'), head: true, fold: true,
    add: (el) => openMenu(STUDY_KINDS.map((kind) => ({
      label: t(`study.${kind}`),
      disabled: kind !== 'section' && !p.aircraft.length,
      run: pick(() => {
        let id: string | undefined;
        edit((d) => void (id = addStudy(d, kind, t(`study.${kind}`))?.id));
        return id ? { kind: 'study', id } : undefined;
      }),
    })), el),
  });
  if (!closed.has('studies')) {
    for (const s of p.studies) {
      rows.push({
        id: `study:${s.id}`, depth: 1, label: s.name, sel: { kind: 'study', id: s.id }, mark: <StudyMark study={s} />,
        rename: (name) => edit((d) => void (d.studies.find((x) => x.id === s.id)!.name = name)),
        copy: pick(() => {
          const id = uid('s', allIds(p));
          edit((d) => void d.studies.push({ ...s, id, name: freeName(`${s.name} ${t('edit.copy')}`, d.studies.map((x) => x.name)) }));
          return { kind: 'study', id };
        }),
        remove: () => edit((d) => void d.studies.splice(d.studies.findIndex((x) => x.id === s.id), 1)),
      });
    }
  }
  return rows;
}

const Chevron = () => (
  <svg width="8" height="8" viewBox="0 0 8 8"><path d="M2 1l4 3-4 3z" fill="currentColor" /></svg>
);

export function Outline() {
  const t = useT();
  const project = useProject();
  const selection = useSelection();
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [renaming, setRenaming] = useState<string | null>(null);
  const rows = build(project, t, closed);

  const toggle = (id: string) => setClosed((c) => {
    const next = new Set(c);
    if (!next.delete(id)) next.add(id);
    return next;
  });
  const menu = (r: Row): MenuItem[] => [
    { label: t('edit.rename'), disabled: !r.rename, run: () => setRenaming(r.id), hint: 'F2' },
    { label: t('edit.duplicate'), disabled: !r.copy, run: r.copy },
    { label: t('edit.delete'), disabled: !r.remove, run: r.remove, hint: 'Del' },
  ];
  const key = (e: KeyboardEvent) => {
    if (renaming) return;
    const i = rows.findIndex((r) => same(selection, r.sel));
    const cur = rows[i];
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const step = e.key === 'ArrowDown' ? 1 : -1;
      for (let j = i + step; j >= 0 && j < rows.length; j += step) {
        if (rows[j].sel) {
          select(rows[j].sel!);
          break;
        }
      }
    } else if (e.key === 'F2' && cur?.rename) {
      setRenaming(cur.id);
    } else if (e.key === 'Delete' && cur?.remove) {
      cur.remove();
    }
  };

  return (
    <div className="outline">
      <div className="tree" tabIndex={0} onKeyDown={key}>
        {rows.map((r) => (
          <div
            key={r.id}
            data-row={r.id}
            className={cx('tree-row', r.head && 'head', same(selection, r.sel) && 'on')}
            style={{ paddingLeft: 4 + r.depth * 14 }}
            onClick={() => (r.sel ? select(r.sel) : toggle(r.id))}
            onDoubleClick={() => r.rename && setRenaming(r.id)}
            onContextMenu={(e) => {
              e.preventDefault();
              if (r.sel) {
                select(r.sel);
                openMenu(menu(r), { x: e.clientX, y: e.clientY });
              } else {
                r.add?.(e.currentTarget);
              }
            }}
          >
            {r.fold ? (
              <button
                type="button"
                className={cx('fold', !closed.has(r.id) && 'open')}
                tabIndex={-1}
                onClick={(e) => {
                  e.stopPropagation();
                  toggle(r.id);
                }}
              >
                <Chevron />
              </button>
            ) : <span className="fold" />}
            {renaming === r.id ? (
              <input
                className="name"
                defaultValue={r.label}
                autoFocus
                spellCheck={false}
                onFocus={(e) => e.target.select()}
                onClick={(e) => e.stopPropagation()}
                onBlur={(e) => {
                  const name = e.target.value.trim();
                  if (name && name !== r.label) r.rename!(name);
                  setRenaming(null);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') e.currentTarget.blur();
                  if (e.key === 'Escape') {
                    e.currentTarget.value = r.label;
                    setRenaming(null);
                  }
                }}
              />
            ) : <span className="name">{r.label}</span>}
            {r.mark}
            {r.add && (
              <button
                type="button"
                className="add"
                tabIndex={-1}
                title={t('edit.add')}
                onClick={(e) => {
                  e.stopPropagation();
                  r.add!(e.currentTarget);
                }}
              >
                +
              </button>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
