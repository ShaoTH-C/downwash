import { addStudy } from '../model/make';
import { doc, edit, emptyProject, studyOf, useProject, useSelection } from '../model/store';
import type { Foil, Project, Study } from '../model/types';

export type SectionStudy = Extract<Study, { kind: 'section' }>;

export function sectionStudy(project: Project, foilId: string): SectionStudy | undefined {
  return project.studies.find((s): s is SectionStudy => s.kind === 'section' && s.foil === foilId);
}

const blank = { ...emptyProject(), foils: [{ id: 'f', name: '', base: { kind: 'naca', code: '0012' }, edits: [] } satisfies Foil] };
const DEFAULTS = addStudy(blank, 'section', '') as SectionStudy;

function chosen(project: Project, foilId: string): SectionStudy | undefined {
  const { selection } = doc.get();
  const s = selection.kind === 'study' ? studyOf(project, selection.id) : undefined;
  return s?.kind === 'section' && s.foil === foilId ? s : sectionStudy(project, foilId);
}

export function useSettings(foilId: string): SectionStudy {
  useSelection();
  return chosen(useProject(), foilId) ?? DEFAULTS;
}

export function editStudy(foilId: string, name: string, change: (s: SectionStudy) => void, key?: string) {
  edit((p) => {
    let s = chosen(p, foilId);
    if (!s) {
      s = addStudy(p, 'section', name) as SectionStudy;
      s.foil = foilId;
      s = p.studies[p.studies.length - 1] as SectionStudy;
    }
    change(s);
  }, key && `polar.${chosen(doc.get().project, foilId)?.id ?? foilId}.${key}`);
}
