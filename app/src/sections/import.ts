import { run } from '../engine/client';
import { t, type Key } from '../i18n';
import { allIds, edit, freeName, select, uid } from '../model/store';

export async function importFoilText(text: string, file: string): Promise<string[]> {
  const got = await run('foil.read', { text });
  let id = '';
  edit((p) => {
    id = uid('foil', allIds(p));
    const name = freeName(got.name.trim() || file.replace(/\.[^.]+$/, '') || t('term.section'), p.foils.map((f) => f.name));
    p.foils.push({ id, name, base: { kind: 'points', points: got.points, file: file || undefined }, edits: [] });
  });
  select({ kind: 'foil', id });
  return got.notes.map((code) => t(`sec.note.${code}` as Key));
}
