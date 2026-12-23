import type { Study } from '../model/types';
import { MotionOverlay } from './motion';
import { FlightOverlay, ModeOverlay, PolarOverlay } from './overlays';
import { TunnelOverlay } from './tunnel';

export function StudyOverlay({ study }: { study: Study }) {
  switch (study.kind) {
    case 'polar': return <PolarOverlay study={study} />;
    case 'modes': return <ModeOverlay study={study} />;
    case 'flight': return <FlightOverlay study={study} />;
    case 'motion': return <MotionOverlay study={study} />;
    case 'tunnel': return <TunnelOverlay study={study} />;
    case 'section': return null;
  }
}
