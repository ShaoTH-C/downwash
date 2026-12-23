import { useRef, useState, type PointerEvent, type ReactNode } from 'react';
import type { Pts, SectionPoint } from '../engine/calls';
import { EngineError, run } from '../engine/client';
import { edit, foilOf, seal } from '../model/store';
import { bump } from './bump';

export interface Span {
  min: number;
  max: number;
}

interface Pull {
  key: string;
  at: number;
  y: number;
  scale: number;
  points: Pts;
  x: ArrayLike<number>;
  cp: ArrayLike<number>;
  asked: number;
  shown: number;
  waiting: number;
  released: boolean;
}

const NEAR = 14;
let pulls = 0;

// The plot keeps its axes to itself, but the drawn curve and its numbers together say where they are.
function look(host: HTMLElement, cp: ArrayLike<number>, e: PointerEvent) {
  const svg = host.querySelector('svg');
  const frame = svg?.querySelector('clipPath rect');
  const d = svg?.querySelector('path[stroke-dasharray="5 3"]')?.getAttribute('d');
  if (!svg || !frame || !d) return null;
  const drawn = d.slice(1).split(/[ML]/).map((p) => p.split(' ').map(Number));
  if (drawn.length !== cp.length) return null;
  const box = svg.getBoundingClientRect();
  const [mx, my] = [e.clientX - box.left, e.clientY - box.top];
  let at = 0;
  let low = 0;
  let high = 0;
  const off = (i: number) => Math.hypot(drawn[i][0] - mx, drawn[i][1] - my);
  for (let i = 1; i < drawn.length; i++) {
    if (off(i) < off(at)) at = i;
    if (cp[i] < cp[low]) low = i;
    if (cp[i] > cp[high]) high = i;
  }
  const scale = (cp[high] - cp[low]) / (drawn[high][1] - drawn[low][1]);
  if (off(at) > NEAR || !Number.isFinite(scale)) return null;
  const top = Number(frame.getAttribute('y'));
  const value = (py: number) => cp[low] + (py - drawn[low][1]) * scale;
  return { at, scale, span: { min: value(top), max: value(top + Number(frame.getAttribute('height'))) } };
}

export function Inverse({ foil, points, alpha, answer, onLost, onSpan, children }: {
  foil: string; points?: Pts; alpha: number; answer?: SectionPoint; onLost(lost: boolean): void; onSpan(span: Span | null): void; children: ReactNode;
}) {
  const host = useRef<HTMLDivElement>(null);
  const pull = useRef<Pull | null>(null);
  const [held, setHeld] = useState(false);

  const settle = (p: Pull) => {
    if (!p.released || p.waiting) return;
    seal();
    pull.current = null;
    onSpan(null);
  };

  const down = (e: PointerEvent) => {
    if (e.button !== 0 || e.shiftKey || !points || !answer || pull.current) return;
    const seen = look(host.current!, answer.cpInviscid, e);
    if (!seen) return;
    e.stopPropagation();
    host.current!.setPointerCapture(e.pointerId);
    pull.current = {
      key: `inverse.${foil}.${++pulls}`, at: seen.at, y: e.clientY, scale: seen.scale, points, x: answer.x, cp: answer.cpInviscid,
      asked: 0, shown: 0, waiting: 0, released: false,
    };
    setHeld(true);
    onSpan(seen.span);
    onLost(false);
  };

  const move = (e: PointerEvent) => {
    const p = pull.current;
    if (!p) return;
    e.stopPropagation();
    if (p.released) return;
    const mine = ++p.asked;
    p.waiting++;
    run('section.inverse', { points: p.points, alpha, cp: bump(p.x, p.cp, p.at, (e.clientY - p.y) * p.scale) }, { urgent: true, slot: 'inverse' }).then(
      (r) => {
        if (mine < p.shown) return;
        p.shown = mine;
        onLost(false);
        edit((d) => {
          const f = foilOf(d, foil);
          if (f) f.base = { kind: 'points', points: r.points };
        }, p.key);
      },
      (err: unknown) => {
        if (err instanceof EngineError && err.code !== 'aborted' && mine > p.shown) onLost(true);
      },
    ).finally(() => {
      p.waiting--;
      settle(p);
    });
  };

  const up = () => {
    const p = pull.current;
    if (!p || p.released) return;
    p.released = true;
    setHeld(false);
    settle(p);
  };

  return (
    <div
      ref={host}
      className={held ? 'sec-inverse held' : 'sec-inverse'}
      onPointerDownCapture={down}
      onPointerMoveCapture={move}
      onPointerUpCapture={up}
      onPointerCancelCapture={up}
      onLostPointerCapture={up}
    >
      {children}
    </div>
  );
}
