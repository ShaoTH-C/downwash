import { AircraftDock } from '../aircraft/docks';
import { aircraftOf, foilOf, studyOf, useProject, useSelection } from '../model/store';
import { SectionDock } from '../sections/SectionDock';
import { StudyDock } from '../studies/StudyDock';

export function Dock() {
  const p = useProject();
  const sel = useSelection();
  let body = null;
  if (sel.kind === 'foil') {
    const foil = foilOf(p, sel.id);
    body = foil && <SectionDock foil={foil} />;
  } else if (sel.kind === 'study') {
    const study = studyOf(p, sel.id);
    body = study && <StudyDock study={study} />;
  } else if (sel.kind !== 'none') {
    const a = aircraftOf(p, sel.kind === 'aircraft' ? sel.id : sel.aircraft);
    body = a && <AircraftDock aircraft={a} selection={sel} />;
  }
  return <section className="dock">{body}</section>;
}
