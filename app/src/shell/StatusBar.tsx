import { useEffect } from 'react';
import { engineLoad } from '../engine/client';
import { useT } from '../i18n';
import { activity } from '../model/results';
import { useStore } from '../ui/store';
import { getGpu, gpuState } from '../view/gpu';
import { flashed } from './status';

export function StatusBar() {
  const t = useT();
  const running = useStore(activity, (a) => a);
  const load = useStore(engineLoad, (l) => l);
  const note = useStore(flashed, (f) => f);
  const gpu = useStore(gpuState, (g) => g);
  useEffect(() => void getGpu(), []);
  const first = running[0];
  return (
    <footer className="status">
      {note
        ? <span className={`grow ${note.kind}`}>{note.text}</span>
        : first
          ? (
            <>
              <span>{first.label}{running.length > 1 ? ` +${running.length - 1}` : ''}</span>
              {first.total > 0 && <span className="meter"><i style={{ width: `${(100 * first.done) / first.total}%` }} /></span>}
              <span className="grow" />
            </>
          )
          : <span className="grow">{load.busy + load.queued > 0 ? t('state.running') : t('state.ready')}</span>}
      <span className={gpu === null ? 'warn' : undefined}>{gpu ? gpu.name : gpu === null ? t('error.noGpu') : ''}</span>
    </footer>
  );
}
