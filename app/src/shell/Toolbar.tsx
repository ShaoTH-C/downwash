import { useT } from '../i18n';
import { forget, start, stop } from '../model/results';
import { edit, redo, studyOf, undo, useDoc } from '../model/store';
import { studyTask, useStudyRun } from '../studies/registry';
import type { Study } from '../model/types';
import { TextField } from '../ui/controls';
import { setPref, usePref } from '../ui/theme';
import { importAny, newProject, openProject, saveProject } from './files';

function RunButton({ study }: { study: Study }) {
  const t = useT();
  const run = useStudyRun(study);
  const project = useDoc((d) => d.project);
  const task = studyTask(project, study);
  if (run.state === 'running' && task) return <button type="button" className="tb go" onClick={() => stop(task.key)}>{t('run.stop')}</button>;
  return (
    <button
      type="button"
      className="tb go"
      disabled={!task}
      onClick={() => {
        if (!task) return;
        forget(task.key);
        start(task);
      }}
    >
      {t('run.run')}
    </button>
  );
}

export function Toolbar({ onExport }: { onExport(at: Element): void }) {
  const t = useT();
  const lang = usePref('lang');
  const theme = usePref('theme');
  const name = useDoc((d) => d.project.name);
  const dirty = useDoc((d) => d.project !== d.saved);
  const canUndo = useDoc((d) => d.undo.length > 0);
  const canRedo = useDoc((d) => d.redo.length > 0);
  const study = useDoc((d) => (d.selection.kind === 'study' ? studyOf(d.project, d.selection.id) : undefined));
  return (
    <header className="toolbar">
      <span className="brand">Downwash</span>
      <TextField className="file" value={name} label={t('term.name')} placeholder={t('file.untitled')} onChange={(v) => edit((p) => void (p.name = v))} />
      <button type="button" className="tb" onClick={newProject}>{t('file.new')}</button>
      <button type="button" className="tb" onClick={() => void openProject()}>{t('file.open')}</button>
      <button type="button" className="tb" onClick={() => void saveProject()}>{t('file.save')}{dirty ? ' \u2022' : ''}</button>
      <span className="tb-sep" />
      <button type="button" className="tb" disabled={!canUndo} onClick={undo}>{t('edit.undo')}</button>
      <button type="button" className="tb" disabled={!canRedo} onClick={redo}>{t('edit.redo')}</button>
      <span className="tb-sep" />
      <button type="button" className="tb" onClick={() => void importAny()}>{t('file.import')}</button>
      <button type="button" className="tb" onClick={(e) => onExport(e.currentTarget)}>{t('file.export')}</button>
      <span className="tb-space" />
      {study ? <RunButton study={study} /> : <button type="button" className="tb go" disabled>{t('run.run')}</button>}
      <span className="tb-sep" />
      <a className="tb" href="https://github.com/ShaoTH-C/downwash" target="_blank" rel="noreferrer">GitHub</a>
      <button type="button" className="tb" onClick={() => setPref('lang', lang === 'en' ? 'zh' : 'en')}>{lang === 'en' ? '\u4e2d\u6587' : 'English'}</button>
      <button type="button" className="tb" onClick={() => setPref('theme', theme === 'dark' ? 'light' : 'dark')}>{t(theme === 'dark' ? 'theme.light' : 'theme.dark')}</button>
    </header>
  );
}
