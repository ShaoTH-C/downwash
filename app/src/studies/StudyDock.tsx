import { foilOf, useProject } from '../model/store';
import type { Study } from '../model/types';
import { SectionDock } from '../sections/SectionDock';
import { FlightDock } from './flight';
import { ModesDock } from './modes';
import { MotionDock } from './motion';
import { PolarDock } from './polar';
import { TunnelDock } from './tunnel';

export function StudyDock({ study }: { study: Study }) {
  const project = useProject();
  switch (study.kind) {
    case 'section': {
      const foil = foilOf(project, study.foil);
      return foil ? <SectionDock foil={foil} /> : null;
    }
    case 'polar': return <PolarDock study={study} />;
    case 'modes': return <ModesDock study={study} />;
    case 'flight': return <FlightDock study={study} />;
    case 'tunnel': return <TunnelDock study={study} />;
    case 'motion': return <MotionDock study={study} />;
  }
}
