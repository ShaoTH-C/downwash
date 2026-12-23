import { EngineError, run } from '../engine/client';
import { errorText, t } from '../i18n';
import { result } from '../model/results';
import { aircraftOf, doc, foilOf, studyOf } from '../model/store';
import type { Aircraft, Foil } from '../model/types';
import { pairs, shapeTask } from '../studies/tasks';
import { download } from '../ui/export';
import type { MenuItem } from '../ui/Menu';
import { prefs } from '../ui/theme';
import { saveProject } from './files';
import { flash } from './status';

async function exportFoil(foil: Foil, format: 'selig' | 'lednicer') {
  try {
    const shape = await result(shapeTask(doc.get().project, foil));
    const text = await run('foil.write', { points: pairs(shape.points), name: foil.name, format });
    download(text, `${foil.name}.dat`);
  } catch (err) {
    if (!(err instanceof EngineError)) throw err;
    flash(`${foil.name}: ${errorText(prefs.get().lang, err.code, err.values)}`, 'error');
  }
}

const FORMATS = [['xflr5', 'XFLR5 (.xml)', 'xml'], ['avl', 'AVL (.avl)', 'avl'], ['stl', 'STL (.stl)', 'stl']] as const;

async function exportAircraft(aircraft: Aircraft, format: 'xflr5' | 'avl' | 'stl', ending: string) {
  const file = `${aircraft.name}.${ending}`;
  try {
    const out = await run('file.save', { project: doc.get().project, what: aircraft.id, format });
    download(new Blob([out.bytes as Uint8Array<ArrayBuffer>]), file);
    if (out.notes.length) flash(`${file} \u00b7 ${out.notes.join(', ')}`, 'warn');
  } catch (err) {
    if (!(err instanceof EngineError)) throw err;
    flash(`${file}: ${errorText(prefs.get().lang, err.code, err.values)}`, 'error');
  }
}

export function exportItems(): MenuItem[] {
  const { project, selection } = doc.get();
  const items: MenuItem[] = [{ label: t('file.project'), run: () => void saveProject() }];
  const study = selection.kind === 'study' ? studyOf(project, selection.id) : undefined;
  const foil = foilOf(project, selection.kind === 'foil' ? selection.id : study?.kind === 'section' ? study.foil : '');
  const from = selection.kind === 'aircraft' ? selection.id : 'aircraft' in selection ? selection.aircraft : study && 'aircraft' in study ? study.aircraft : '';
  const aircraft = aircraftOf(project, from);
  if (aircraft) {
    items.push({ sep: true }, ...FORMATS.map(([format, label, ending]) => ({ label: `${aircraft.name} \u00b7 ${label}`, run: () => void exportAircraft(aircraft, format, ending) })));
  }
  if (foil) {
    items.push(
      { sep: true },
      { label: `${foil.name} \u00b7 Selig (.dat)`, run: () => void exportFoil(foil, 'selig') },
      { label: `${foil.name} \u00b7 Lednicer (.dat)`, run: () => void exportFoil(foil, 'lednicer') },
    );
  }
  return items;
}
