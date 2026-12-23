import { useEffect } from 'react';
import { Scene } from '../aircraft/Scene';
import { startLong } from '../engine/client';
import { aircraftOf, foilOf, studyOf, useProject, useSelection } from '../model/store';
import type { Aircraft, Foil, Study } from '../model/types';
import { SectionView } from '../sections/SectionView';
import { StudyOverlay } from '../studies/StudyOverlay';

export function Viewport() {
  const p = useProject();
  const sel = useSelection();
  // studies start to compute when the first frame of the aircraft is drawn, or after twelve seconds without one
  useEffect(() => {
    let frame = 0;
    const look = () => {
      if (Number(document.querySelector<HTMLCanvasElement>('.viewport canvas')?.dataset.rev) > 0) startLong();
      else frame = requestAnimationFrame(look);
    };
    look();
    const late = setTimeout(startLong, 12000);
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(late);
    };
  }, []);
  let foil: Foil | undefined;
  let aircraft: Aircraft | undefined;
  let study: Study | undefined;
  if (sel.kind === 'foil') {
    foil = foilOf(p, sel.id);
  } else if (sel.kind === 'study') {
    study = studyOf(p, sel.id);
    if (study?.kind === 'section') foil = foilOf(p, study.foil);
    else if (study?.kind === 'tunnel') aircraft = study.subject.kind === 'aircraft' ? aircraftOf(p, study.subject.id) : undefined;
    else if (study) aircraft = aircraftOf(p, study.aircraft);
  } else if (sel.kind !== 'none') {
    aircraft = aircraftOf(p, sel.kind === 'aircraft' ? sel.id : sel.aircraft);
  }
  // the 3D view stays alive behind the section editor, its device and meshes are expensive to make again
  return (
    <section className="viewport">
      <Scene aircraft={aircraft ?? p.aircraft[0]} selection={sel} hidden={!!foil}>
        {study && study.kind !== 'section' && <StudyOverlay study={study} />}
      </Scene>
      {foil && <SectionView foil={foil} />}
    </section>
  );
}
