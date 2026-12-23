import { t } from '../i18n';
import { addFoil } from '../model/make';
import { edit, select } from '../model/store';
import { openFiles, pickFiles } from '../shell/files';
import type { MenuItem } from '../ui/Menu';
import { libraryOpen } from './Library';

export function addSectionItems(): MenuItem[] {
  return [
    {
      label: 'NACA',
      run() {
        let id = '';
        edit((p) => void (id = addFoil(p).id));
        select({ kind: 'foil', id });
      },
    },
    { label: t('sec.fromFile'), run: () => void pickFiles('.dat,.txt', true).then(openFiles) },
    { label: t('sec.library'), run: () => libraryOpen.set(true) },
  ];
}
