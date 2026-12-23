import { useMemo, useState } from 'react';
import { EngineError } from '../engine/client';
import { errorText, useT } from '../i18n';
import { useTask, type Task } from '../model/results';
import { allIds, edit, freeName, select, uid } from '../model/store';
import { pairs } from '../studies/tasks';
import { Button, Note } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { fmt } from '../ui/format';
import { createStore } from '../ui/store';
import { DataTable } from '../ui/Table';
import { usePref } from '../ui/theme';

import { outline } from './edits';

type Entry = [id: string, name: string, family: string, thickness: number, thicknessAt: number, camber: number, camberAt: number];

interface Outline {
  id: string;
  // x and y in turn, in 1e-5 of the chord
  points: number[];
}

export const libraryOpen = createStore(false);

const SHOWN = 200;

function fileTask<R>(file: string): Task<R> {
  return {
    key: file,
    async run({ signal }) {
      const r = await fetch(file, { signal }).catch(() => null);
      if (!r?.ok || !r.headers.get('content-type')?.includes('json')) throw new EngineError('unavailable');
      return await r.json() as R;
    },
  };
}

const INDEX = fileTask<Entry[]>('foils/index.json');
const ALL = fileTask<Outline[]>('foils/all.json');

export function Library() {
  const t = useT();
  const lang = usePref('lang');
  const index = useTask(INDEX);
  const all = useTask(ALL);
  const [find, setFind] = useState('');
  const [picked, setPicked] = useState('');
  const hits = useMemo(() => {
    const words = find.toLowerCase().split(/\s+/).filter(Boolean);
    return (index.value ?? []).filter((e) => words.every((w) => `${e[0]} ${e[1]} ${e[2]}`.toLowerCase().includes(w)));
  }, [index.value, find]);
  const rows = hits.slice(0, SHOWN);
  const chosen = rows.find((e) => e[0] === picked) ?? rows[0];
  const points = useMemo(() => {
    const flat = chosen && all.value?.find((f) => f.id === chosen[0])?.points;
    return flat && pairs(flat.map((v) => v / 1e5));
  }, [chosen, all.value]);
  const close = () => libraryOpen.set(false);
  const add = () => {
    if (!chosen || !points) return;
    let id = '';
    edit((p) => {
      id = uid('foil', allIds(p));
      p.foils.push({ id, name: freeName(chosen[1], p.foils.map((f) => f.name)), base: { kind: 'points', points }, edits: [] });
    });
    select({ kind: 'foil', id });
    close();
  };
  const failed = index.error ?? all.error;
  return (
    <Dialog title={t('sec.library')} width={560} onClose={close} footer={<><Button onClick={close}>{t('edit.cancel')}</Button><Button primary disabled={!points} onClick={add}>{t('edit.add')}</Button></>}>
      {failed ? <Note>{errorText(lang, failed.code, failed.values)}</Note> : (
        <div className="lib">
          <input className="text" autoFocus placeholder={t('sec.search')} aria-label={t('sec.search')} spellCheck={false} value={find} onChange={(e) => setFind(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && add()} />
          <div className="lib-list">
            <DataTable
              rows={rows}
              rowKey={(e) => e[0]}
              selected={chosen && rows.indexOf(chosen)}
              onSelect={(i) => setPicked(rows[i][0])}
              columns={[
                { key: 'name', title: t('term.name'), align: 'left', cell: (e) => <span>{e[1]}</span> },
                { key: 'family', title: t('sec.family'), align: 'left', width: 90, cell: (e) => <span>{e[2]}</span> },
                { key: 'thickness', title: t('term.thickness'), unit: '%', width: 110, cell: (e) => <span>{fmt(e[3] * 100, 1)}</span> },
                { key: 'camber', title: t('term.camber'), unit: '%', width: 110, cell: (e) => <span>{fmt(e[5] * 100, 1)}</span> },
              ]}
            />
          </div>
          <div className="lib-view">
            {points && <svg viewBox="-20 -140 1040 280"><path className="sec-line" fill="none" vectorEffect="non-scaling-stroke" d={outline(points, ([x, y]) => [x * 1000, -y * 1000])} /></svg>}
          </div>
        </div>
      )}
    </Dialog>
  );
}
