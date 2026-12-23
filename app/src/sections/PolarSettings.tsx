import { useState } from 'react';
import { useT } from '../i18n';
import { seal } from '../model/store';
import type { Foil } from '../model/types';
import { Group, Row, TextField } from '../ui/controls';
import { Field } from '../ui/Field';
import { fmtCount } from '../ui/format';
import { parseReynolds } from './parse';
import { editStudy, useSettings, type SectionStudy } from './study';

export { sectionStudy } from './study';

export function PolarSettings({ foil }: { foil: Foil }) {
  const t = useT();
  const s = useSettings(foil.id);
  const [refused, setRefused] = useState(0);
  const set = (change: (s: SectionStudy) => void, key?: string) => editStudy(foil.id, `${foil.name} ${t('term.polar')}`, change, key);
  return (
    <Group title={t('term.polar')}>
      <Row label="Re" wide>
        <TextField
          key={refused}
          value={s.reynolds.map(fmtCount).join(', ')}
          label={t('term.reynolds')}
          onChange={(v) => {
            const list = parseReynolds(v);
            if (list) set((d) => void (d.reynolds = list));
            setRefused(refused + 1);
          }}
        />
      </Row>
      <Row label={t('term.mach')}>
        <Field value={s.mach} label={t('term.mach')} digits={2} step={0.01} min={0} max={0.7} onDone={seal} onChange={(v) => set((d) => void (d.mach = v), 'mach')} />
      </Row>
      <Row label={t('term.ncrit')}>
        <Field value={s.ncrit} label={t('term.ncrit')} digits={1} step={0.1} min={1} max={14} onDone={seal} onChange={(v) => set((d) => void (d.ncrit = v), 'ncrit')} />
      </Row>
      {(['sec.tripUpper', 'sec.tripLower'] as const).map((side, i) => (
        <Row key={side} label={t(side)}>
          <Field value={s.trip[i]} label={t(side)} scale={100} digits={1} unit="%" step={0.01} min={0} max={1} onDone={seal} onChange={(v) => set((d) => void (d.trip[i] = v), `trip${i}`)} />
        </Row>
      ))}
      <Row label={t('term.alpha')} wide>
        <Field value={s.alpha.from} label={t('term.from')} digits={1} unit="°" step={0.5} min={-30} max={s.alpha.to} onDone={seal} onChange={(v) => set((d) => void (d.alpha.from = v), 'from')} />
        <Field value={s.alpha.to} label={t('term.to')} digits={1} unit="°" step={0.5} min={s.alpha.from} max={30} onDone={seal} onChange={(v) => set((d) => void (d.alpha.to = v), 'to')} />
      </Row>
      <Row label={t('term.step')}>
        <Field value={s.alpha.step} label={t('term.step')} digits={2} unit="°" step={0.05} min={0.1} max={5} onDone={seal} onChange={(v) => set((d) => void (d.alpha.step = v), 'step')} />
      </Row>
    </Group>
  );
}
