import { useEffect } from 'react';
import { EngineError } from '../engine/client';
import { errorText } from '../i18n';
import { flash } from '../shell/status';
import { useStore } from '../ui/store';
import { prefs } from '../ui/theme';
import { looksLikeSection } from './edits';
import { importFoilText } from './import';
import { Library, libraryOpen } from './Library';

async function paste(e: ClipboardEvent) {
  const el = e.target;
  if (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && !el.readOnly)) return;
  const text = e.clipboardData?.getData('text/plain') ?? '';
  if (!looksLikeSection(text)) return;
  e.preventDefault();
  try {
    const notes = await importFoilText(text, '');
    if (notes.length) flash(notes.join(' \u00b7 '));
  } catch (err) {
    if (!(err instanceof EngineError)) throw err;
    flash(errorText(prefs.get().lang, err.code, err.values), 'error');
  }
}

export function SectionDialogs() {
  const open = useStore(libraryOpen, (v) => v);
  useEffect(() => {
    const on = (e: ClipboardEvent) => void paste(e);
    addEventListener('paste', on);
    return () => removeEventListener('paste', on);
  }, []);
  return open ? <Library /> : null;
}
