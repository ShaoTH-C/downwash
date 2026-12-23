import { useLayoutEffect, useRef, type ReactNode } from 'react';
import * as THREE from 'three/webgpu';
import type { Vec3 } from '../model/types';
import { useStage, type Stage } from '../view/stage';

export interface Mark {
  key: string;
  at: Vec3;
  node: ReactNode;
}

function place(stage: Stage, marks: Mark[], box: HTMLElement) {
  const names: [number, number][] = [];
  marks.forEach((m, i) => {
    const el = box.children[i] as HTMLElement;
    const p = stage.plane.localToWorld(new THREE.Vector3(...m.at));
    const [x, y, front] = stage.toScreen([p.x, p.y, p.z]);
    el.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
    el.style.display = front ? '' : 'none';
    if (!el.querySelector('.mass')) return;
    let line = y;
    while (names.some(([a, b]) => Math.abs(a - x) < 140 && Math.abs(b - line) < 14)) line += 2;
    names.push([x, line]);
    el.style.setProperty('--drop', `${(line - y).toFixed(1)}px`);
  });
}

export function Marks({ marks }: { marks: Mark[] }) {
  const stage = useStage();
  const box = useRef<HTMLDivElement>(null);
  const now = useRef(marks);
  useLayoutEffect(() => {
    now.current = marks;
    if (stage && box.current) place(stage, marks, box.current);
  }, [stage, marks]);
  useLayoutEffect(() => stage?.onDraw(() => box.current && place(stage, now.current, box.current)), [stage]);
  return <div ref={box} className="marks">{marks.map((m) => <div key={m.key} className="mark3d">{m.node}</div>)}</div>;
}

export function Triad() {
  const stage = useStage();
  const svg = useRef<SVGSVGElement>(null);
  useLayoutEffect(() => {
    if (!stage) return;
    const draw = () => {
      const m = stage.camera.matrixWorldInverse.elements;
      [0, 1, 2].forEach((k) => {
        const g = svg.current!.children[k];
        const [x, y] = [24 * m[4 * k], -24 * m[4 * k + 1]];
        g.children[0].setAttribute('d', `M0 0L${x} ${y}`);
        g.children[1].setAttribute('x', String(x * 1.36));
        g.children[1].setAttribute('y', String(y * 1.36 + 4));
      });
    };
    draw();
    return stage.onDraw(draw);
  }, [stage]);
  return (
    <svg ref={svg} className="triad" width={84} height={84} viewBox="-42 -42 84 84">
      {(['x', 'y', 'z'] as const).map((name, k) => (
        <g key={name} style={{ color: `var(--s${[5, 3, 1][k]})` }}>
          <path stroke="currentColor" strokeWidth={1.6} />
          <text fill="currentColor" textAnchor="middle" fontSize={11}>{name}</text>
        </g>
      ))}
    </svg>
  );
}

export function CgSymbol() {
  return (
    <svg className="symbol" width={18} height={18} viewBox="-9 -9 18 18">
      <circle r={7.5} fill="#fff" />
      <path d="M0 0V-7.5A7.5 7.5 0 0 1 7.5 0ZM0 0V7.5A7.5 7.5 0 0 1 -7.5 0Z" fill="#1b222c" />
      <circle r={7.5} fill="none" stroke="#1b222c" strokeWidth={1.4} />
    </svg>
  );
}

export function NpSymbol() {
  return (
    <svg className="symbol" width={18} height={18} viewBox="-9 -9 18 18">
      <circle r={6.4} fill="none" stroke="#fff" strokeWidth={4} />
      <circle r={6.4} fill="none" stroke="var(--s2)" strokeWidth={2.2} />
    </svg>
  );
}
