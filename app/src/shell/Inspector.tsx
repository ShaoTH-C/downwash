import { AircraftInspector, BodyInspector, MassesInspector, SurfaceInspector } from '../aircraft/inspectors';
import { useT, type Key } from '../i18n';
import { aircraftOf, bodyOf, edit, foilOf, studyOf, surfaceOf, useProject, useSelection } from '../model/store';
import type { Project } from '../model/types';
import { SectionInspector } from '../sections/SectionInspector';
import { StudyInspector } from '../studies/StudyInspector';
import { TextField } from '../ui/controls';

function Head({ kind, name, rename }: { kind: string; name: string; rename?(d: Project, name: string): void }) {
  return (
    <div className="insp-head">
      <span className="kind">{kind}</span>
      {rename ? <TextField value={name} onChange={(v) => v.trim() && edit((d) => rename(d, v.trim()))} /> : <div className="text" style={{ display: 'flex', alignItems: 'center' }}>{name}</div>}
    </div>
  );
}

export function Inspector() {
  const t = useT();
  const p = useProject();
  const sel = useSelection();
  let body = null;
  switch (sel.kind) {
    case 'foil': {
      const foil = foilOf(p, sel.id);
      if (!foil) break;
      body = (
        <>
          <Head kind={t('term.section')} name={foil.name} rename={(d, v) => void (foilOf(d, sel.id)!.name = v)} />
          <SectionInspector foil={foil} />
        </>
      );
      break;
    }
    case 'aircraft': {
      const a = aircraftOf(p, sel.id);
      if (!a) break;
      body = (
        <>
          <Head kind={t('outline.aircraft')} name={a.name} rename={(d, v) => void (aircraftOf(d, sel.id)!.name = v)} />
          <AircraftInspector aircraft={a} />
        </>
      );
      break;
    }
    case 'surface': {
      const a = aircraftOf(p, sel.aircraft);
      const s = surfaceOf(p, sel.aircraft, sel.id);
      if (!a || !s) break;
      body = (
        <>
          <Head kind={t(`term.${s.role}`)} name={s.name} rename={(d, v) => void (surfaceOf(d, sel.aircraft, sel.id)!.name = v)} />
          <SurfaceInspector aircraft={a} surface={s} />
        </>
      );
      break;
    }
    case 'body': {
      const a = aircraftOf(p, sel.aircraft);
      const b = bodyOf(p, sel.aircraft, sel.id);
      if (!a || !b) break;
      body = (
        <>
          <Head kind={t('term.fuselage')} name={b.name} rename={(d, v) => void (bodyOf(d, sel.aircraft, sel.id)!.name = v)} />
          <BodyInspector aircraft={a} body={b} />
        </>
      );
      break;
    }
    case 'masses': {
      const a = aircraftOf(p, sel.aircraft);
      if (!a) break;
      body = (
        <>
          <Head kind={a.name} name={t('outline.masses')} />
          <MassesInspector aircraft={a} />
        </>
      );
      break;
    }
    case 'study': {
      const s = studyOf(p, sel.id);
      if (!s) break;
      body = (
        <>
          <Head kind={t(`study.${s.kind}` as Key)} name={s.name} rename={(d, v) => void (studyOf(d, sel.id)!.name = v)} />
          <StudyInspector study={s} />
        </>
      );
      break;
    }
    case 'none':
      break;
  }
  return <aside className="inspector">{body}</aside>;
}
