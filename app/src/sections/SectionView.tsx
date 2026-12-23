import { useEffect, useLayoutEffect, useMemo, useRef, useState, type PointerEvent } from 'react';
import type { FoilShape, Pts } from '../engine/calls';
import { errorText, useT } from '../i18n';
import { edit, foilOf, seal, useProject } from '../model/store';
import type { Foil } from '../model/types';
import { pairs } from '../studies/tasks';
import { Note } from '../ui/controls';
import { clamp, cx, fmt } from '../ui/format';
import { createStore, useStore } from '../ui/store';
import { usePref } from '../ui/theme';
import { tickLabel, ticks } from '../ui/ticks';
import { lastEdit, newEdit, outline, round, touch, withoutFlaps } from './edits';
import { hingeAt, lineAt, sidesAt, trailing, turn, turned, type P2 } from './geometry';
import './sections.css';
import { setBench, useBench, useCore, useShape } from './state';

interface Handle {
  id: string;
  at: P2;
  round?: boolean;
  aside?: number;
  label: string;
  cursor: string;
  // `dx` stays null until the pointer has clearly left the vertical
  drag(dx: number | null, dy: number): void;
}

const LEFT = 44;
const FOOT = 26;
const TOP = 0;

const pct = (v: number, digits = 1) => `${fmt(v * 100, digits)} %`;

export function SectionView({ foil }: { foil: Foil }) {
  return <Editor key={foil.id} foil={foil} />;
}

function useHandles(foil: Foil, shape: FoilShape | undefined, points: Pts | undefined): Handle[] {
  const t = useT();
  const camber = useMemo(() => (shape ? pairs(shape.camber) : []), [shape]);
  if (!shape || !points) return [];
  const change = (key: string, recipe: (f: Foil) => void) => edit((p) => recipe(foilOf(p, foil.id)!), `foil.${foil.id}.${key}`);
  const list: Handle[] = [];

  const th = lastEdit(foil.edits, 'thickness');
  const [max, at] = [th?.max ?? shape.thickness[0], th?.at ?? shape.thickness[1]];
  list.push({
    id: 'thickness', at: [at, lineAt(camber, at) + max / 2], cursor: 'move',
    label: `${t('term.thickness')} ${pct(max, 2)}  x ${pct(at)}`,
    drag: (dx, dy) => change('thickness', (f) => touch(f, 'thickness', newEdit('thickness', shape), (e) => {
      e.max = round(clamp(max + 2 * dy, 0.005, 0.6), 1e-4);
      if (dx !== null) e.at = round(clamp(at + dx, 0.05, 0.95), 1e-3);
    })),
  });

  const ca = lastEdit(foil.edits, 'camber');
  const flat = !ca && Math.abs(shape.camberMax[0]) < 1e-4;
  const [height, peak] = [ca?.max ?? (flat ? 0 : shape.camberMax[0]), ca?.at ?? (flat ? 0.4 : shape.camberMax[1])];
  list.push({
    id: 'camber', at: [peak, height], round: true, cursor: 'move',
    label: `${t('term.camber')} ${pct(height, 2)}  x ${pct(peak)}`,
    drag: (dx, dy) => change('camber', (f) => touch(f, 'camber', newEdit('camber', shape), (e) => {
      e.max = round(clamp(height + dy, -0.3, 0.3), 1e-4);
      if (dx !== null) e.at = round(clamp(peak + dx, 0.05, 0.95), 1e-3);
    })),
  });

  const flap = lastEdit(foil.edits, 'flap');
  const edge = trailing(points);
  const hinge = flap && hingeAt(points, flap.x, flap.y);
  const swing = (p: P2): P2 => (flap && hinge ? turn(p, hinge, flap.angle) : p);

  const gapEdit = lastEdit(foil.edits, 'trailingGap');
  const gap = gapEdit?.gap ?? shape.gap;
  list.push({
    id: 'gap', at: swing([edge.mid[0], edge.mid[1] + gap / 2]), aside: 16, cursor: 'ns-resize',
    label: `${t('term.trailingGap')} ${pct(gap, 2)}`,
    drag: (_, dy) => change('gap', (f) => touch(f, 'trailingGap', newEdit('trailingGap', shape), (e) => {
      e.gap = round(clamp(gap + 2 * dy, 0, 0.2), 1e-4);
    })),
  });

  if (flap && hinge) {
    const tip = swing(edge.mid);
    const label = `${t('term.flap')} ${fmt(flap.angle, 1)}°  x ${pct(flap.x)}`;
    list.push({
      id: 'hinge', at: hinge, round: true, cursor: 'move', label,
      drag: (dx, dy) => change('hinge', (f) => touch(f, 'flap', flap, (e) => {
        const x = round(clamp(flap.x + (dx ?? 0), 0.05, 0.97), 1e-3);
        const [up, low] = sidesAt(points, x);
        e.x = x;
        e.y = round(clamp((hinge[1] + dy - low) / Math.max(up - low, 1e-4), 0, 1), 1e-2);
      })),
    }, {
      id: 'flap', at: tip, round: true, cursor: 'ns-resize', label,
      drag: (dx, dy) => change('flap', (f) => touch(f, 'flap', flap, (e) => {
        e.angle = round(clamp(flap.angle + turned(tip, [tip[0] + (dx ?? 0), tip[1] + dy], hinge), -60, 60), 0.1);
      })),
    });
  }

  if (foil.base.kind === 'spline') {
    for (const side of ['upper', 'lower'] as const) {
      const ctl = foil.base[side];
      ctl.forEach((c, i) => {
        if (i === 0) return;
        const upright = i === 1 || i === ctl.length - 1;
        list.push({
          id: `${side}${i}`, at: c, round: true, cursor: upright ? 'ns-resize' : 'move',
          label: `${fmt(c[0], 4)}, ${fmt(c[1], 4)}`,
          drag: (dx, dy) => change(`${side}${i}`, (f) => {
            if (f.base.kind !== 'spline') return;
            f.base[side][i] = [upright ? c[0] : round(clamp(c[0] + (dx ?? 0), -0.05, 1), 1e-5), round(c[1] + dy, 1e-5)];
          }),
        });
      });
    }
  }
  return list;
}

function Ghost({ foil, color, at }: { foil: Foil; color?: string; at(p: P2): P2 }) {
  const { points, state } = useShape(useProject(), foil, false);
  return points && state !== 'failed' ? <path className="sec-ghost" d={outline(points, at)} style={{ stroke: color }} /> : null;
}

// apart from the editor, which has nothing to draw anew while the pointer only passes
const pointer = createStore<P2 | null>(null);

function Readout({ label }: { label?: string }) {
  const p = useStore(pointer, (v) => v);
  return <div className="sec-read">{label ?? (p && `${fmt(p[0], 4)}, ${fmt(p[1], 4)}`)}</div>;
}

function Editor({ foil }: { foil: Foil }) {
  const t = useT();
  const lang = usePref('lang');
  const project = useProject();
  const b = useBench();
  const shape = useShape(project, foil);
  const core = useMemo(() => withoutFlaps(foil), [foil]);
  const bare = useCore(project, core === foil ? null : core);
  const base = core === foil ? shape : bare;
  const handles = useHandles(foil, base.value, base.points);

  const host = useRef<SVGSVGElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [view, setView] = useState<{ x: number; y: number; s: number } | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const [held, setHeld] = useState<string | null>(null);
  const press = useRef<{ x: number; y: number; far: boolean; drag: Handle['drag'] | null; view: { x: number; y: number; s: number } } | null>(null);

  useLayoutEffect(() => {
    const el = host.current!;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const mid: P2 = [LEFT + (size.w - LEFT) / 2, TOP + (size.h - TOP - FOOT) / 2];
  const fit = { x: 0.5, y: 0.02, s: Math.max(50, Math.min(size.w - LEFT - 110, (size.h - TOP - FOOT) / 0.4)) };
  const v = view ?? fit;
  const at = (p: P2): P2 => [mid[0] + (p[0] - v.x) * v.s, mid[1] - (p[1] - v.y) * v.s];
  const back = (px: number, py: number): P2 => [v.x + (px - mid[0]) / v.s, v.y - (py - mid[1]) / v.s];

  const live = useRef({ v, back });
  live.current = { v, back };
  useEffect(() => {
    const el = host.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const { v, back } = live.current;
      const p = back(e.clientX - r.left, e.clientY - r.top);
      const s = clamp(v.s * 1.0015 ** -(e.deltaY || e.deltaX), 60, 400000);
      const k = v.s / s;
      setView({ x: p[0] + (v.x - p[0]) * k, y: p[1] + (v.y - p[1]) * k, s });
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  }, []);

  const local = (e: PointerEvent): P2 => {
    const r = host.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const down = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button > 1) return;
    const [x, y] = local(e);
    const id = e.button === 0 ? (e.target as Element).closest('[data-handle]')?.getAttribute('data-handle') : null;
    press.current = { x, y, far: false, drag: handles.find((h) => h.id === id)?.drag ?? null, view: v };
    setHeld(id ?? null);
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const move = (e: PointerEvent<SVGSVGElement>) => {
    const [x, y] = local(e);
    pointer.set(back(x, y));
    const p = press.current;
    if (!p) return;
    const [dx, dy] = [(x - p.x) / p.view.s, -(y - p.y) / p.view.s];
    if (!p.drag) {
      if (Math.hypot(x - p.x, y - p.y) > 2) setView({ ...p.view, x: p.view.x - dx, y: p.view.y - dy });
      return;
    }
    p.far ||= Math.abs(x - p.x) > 5;
    p.drag(p.far ? dx : null, dy);
  };
  const up = () => {
    if (press.current?.drag) seal();
    press.current = null;
    setHeld(null);
  };

  const camber = useMemo(() => (shape.value ? pairs(shape.value.camber) : []), [shape.value]);
  const compared = project.foils.filter((f) => f.id !== foil.id && b.compare.includes(f.id));
  const ghosts = compared.length ? compared : b.others ? project.foils.filter((f) => f.id !== foil.id) : [];
  const shown = handles.find((h) => h.id === (held ?? over));

  const [x0, y1] = back(LEFT, TOP);
  const [x1, y0] = back(size.w, size.h - FOOT);
  const tx = ticks(x0, x1, size.w / 90);
  const ty = ticks(y0, y1, size.h / 60);
  const foot = size.h - FOOT;

  return (
    <div className="sec-view">
      <svg
        ref={host}
        className={cx(held === null && 'free')}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={up}
        onPointerLeave={() => pointer.set(null)}
        onDoubleClick={() => setView(null)}
      >
        {size.w > 0 && (
          <>
            {shape.points && <path className="sec-fill" d={outline(shape.points, at, true)} />}
            <line className="sec-chord" x1={at([0, 0])[0]} x2={at([1, 0])[0]} y1={at([0, 0])[1]} y2={at([0, 0])[1]} />
            {ghosts.map((f, i) => <Ghost key={f.id} foil={f} at={at} color={compared.length ? `var(--s${i + 2})` : undefined} />)}
            {b.camber && <path className="sec-camber" d={outline(camber, at)} />}
            {shape.points && <path className={cx('sec-line', shape.state === 'failed' && 'old')} data-outline d={outline(shape.points, at)} />}
            {b.handles && foil.base.kind === 'spline' && [foil.base.upper, foil.base.lower].map((c, i) => <path key={i} className="sec-cage" d={outline(c, at)} />)}
            {b.handles && handles.map((h) => {
              const [px, py] = at(h.at);
              const x = px + (h.aside ?? 0);
              return (
                <g key={h.id} data-handle={h.id} className={cx('sec-handle', (h.id === held || (!held && h.id === over)) && 'on')} style={{ cursor: h.cursor }} onPointerEnter={() => setOver(h.id)} onPointerLeave={() => setOver(null)}>
                  {h.aside && <line x1={px} x2={x} y1={py} y2={py} />}
                  <rect className="hit" x={x - 9} y={py - 9} width={18} height={18} />
                  {h.round ? <circle cx={x} cy={py} r={4.5} /> : <rect x={x - 4} y={py - 4} width={8} height={8} />}
                </g>
              );
            })}
            <g className="sec-ruler">
              <path className="band" d={`M0 ${TOP}H${LEFT}V${foot}H${size.w}V${size.h}H0Z`} />
              <path d={`M${LEFT + 0.5} ${TOP}V${foot + 0.5}H${size.w}`} />
              {tx.major.map((x) => <path key={x} d={`M${at([x, 0])[0]} ${foot}v6`} />)}
              {tx.minor.map((x) => <path key={x} d={`M${at([x, 0])[0]} ${foot}v3`} />)}
              {ty.major.map((y) => <path key={y} d={`M${LEFT} ${at([0, y])[1]}h-6`} />)}
              {ty.minor.map((y) => <path key={y} d={`M${LEFT} ${at([0, y])[1]}h-3`} />)}
              {tx.major.filter((x) => at([x, 0])[0] > LEFT + 12 && at([x, 0])[0] < size.w - 44).map((x) => <text key={x} x={at([x, 0])[0]} y={foot + 18} textAnchor="middle">{tickLabel(x, tx.digits)}</text>)}
              {ty.major.filter((y) => at([0, y])[1] > TOP + 24 && at([0, y])[1] < foot - 6).map((y) => <text key={y} x={LEFT - 9} y={at([0, y])[1] + 4} textAnchor="end">{tickLabel(y, ty.digits)}</text>)}
              <text x={size.w - 10} y={foot + 18} textAnchor="end">x/c</text>
              <text x={LEFT - 9} y={TOP + 14} textAnchor="end">y/c</text>
            </g>
          </>
        )}
      </svg>
      <div className="sec-switches">
        {([['others', 'sec.others'], ['camber', 'sec.camberLine'], ['handles', 'sec.handles']] as const).map(([k, label]) => (
          <button key={k} type="button" aria-pressed={b[k]} className={cx('sec-switch', b[k] && 'on')} onClick={() => setBench({ [k]: !b[k] })}>{t(label)}</button>
        ))}
      </div>
      <Readout label={shown?.label} />
      {shape.state === 'failed' && <div className="sec-note"><Note kind="warn">{errorText(lang, shape.error!.code, shape.error!.values)}</Note></div>}
    </div>
  );
}
