import { useEffect, useLayoutEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from 'react';
import { useT } from '../i18n';
import { csv, download, savePng, saveSvg } from './export';
import { fmtSig } from './format';
import { openMenu } from './Menu';
import { setPref, usePref, useTokens } from './theme';
import { fitRange, tickLabel, ticks } from './ticks';

export interface Series {
  name: string;
  x: ArrayLike<number>;
  y: ArrayLike<number>;
  color: number | string;
  dash?: boolean | 'dot';
  marks?: boolean;
  stale?: boolean;
  legend?: boolean;
}

export interface Axis {
  // C_l gives a subscript
  label: string;
  unit?: string;
  min?: number;
  max?: number;
  flip?: boolean;
}

export interface Line {
  x?: number;
  y?: number;
  label?: string;
  color?: number | string;
  dash?: boolean;
}

export interface PlotProps {
  x: Axis;
  y: Axis;
  series: Series[];
  lines?: Line[];
  name?: string;
  legend?: boolean;
  // same length of a unit on both axes
  equal?: boolean;
  cursor?: number;
  onCursor?(x: number): void;
  empty?: ReactNode;
}

type Box = [x0: number, x1: number, y0: number, y1: number];

const M = { l: 52, r: 12, t: 10, b: 38 };
const NONE: Line[] = [];
const FONT = '"Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", system-ui, sans-serif';

const dashOf = (d: Series['dash']) => (d === 'dot' ? '1.5 3' : d ? '5 3' : undefined);

// close enough for placing a legend, CJK glyphs are about twice as wide
function textWidth(text: string): number {
  let w = 0;
  for (const ch of text) w += ch.charCodeAt(0) > 0x2e80 ? 12.5 : 6.9;
  return w;
}

function extent(series: Series[], pick: 'x' | 'y'): [number, number] {
  let lo = Infinity;
  let hi = -Infinity;
  for (const s of series) {
    const a = s[pick];
    for (let i = 0; i < a.length; i++) {
      const v = a[i];
      if (Number.isFinite(v)) {
        if (v < lo) lo = v;
        if (v > hi) hi = v;
      }
    }
  }
  return [lo, hi];
}

function label(text: string): ReactNode {
  const parts = text.split(/(_\S+)/);
  return parts.map((p, i) => p.startsWith('_')
    ? [<tspan key={i} dy={3} fontSize={10}>{p.slice(1)}</tspan>, <tspan key={`${i}r`} dy={-3}>{'\u200b'}</tspan>]
    : p);
}

function title(a: Axis): ReactNode {
  return a.unit ? [label(a.label), ` (${a.unit})`] : label(a.label);
}

export function Plot({ x, y, series, lines = NONE, name = 'plot', legend = true, equal, cursor, onCursor, empty }: PlotProps) {
  const t = useT();
  const tk = useTokens();
  const grid = usePref('grid');
  const host = useRef<HTMLDivElement>(null);
  const svg = useRef<SVGSVGElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [view, setView] = useState<Box | null>(null);
  const [hover, setHover] = useState<{ s: number; i: number } | null>(null);
  const drag = useRef<{ x: number; y: number; box: Box; pick: boolean } | null>(null);

  useLayoutEffect(() => {
    const el = host.current!;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const iw = Math.max(10, size.w - M.l - M.r);
  const ih = Math.max(10, size.h - M.t - M.b);

  const fit = useMemo<Box>(() => {
    const ex = extent(series, 'x');
    const ey = extent(series, 'y');
    let [x0, x1] = fitRange(ex[0], ex[1], iw / 70);
    let [y0, y1] = fitRange(ey[0], ey[1], ih / 44);
    if (equal) {
      const scale = Math.max((x1 - x0) / iw, (y1 - y0) / ih);
      const cx = (x0 + x1) / 2;
      const cy = (y0 + y1) / 2;
      [x0, x1, y0, y1] = [cx - (scale * iw) / 2, cx + (scale * iw) / 2, cy - (scale * ih) / 2, cy + (scale * ih) / 2];
    }
    return [x.min ?? x0, x.max ?? x1, y.min ?? y0, y.max ?? y1];
  }, [series, iw, ih, equal, x.min, x.max, y.min, y.max]);

  const [x0, x1, y0, y1] = view ?? fit;
  const sx = (v: number) => M.l + ((x.flip ? x1 - v : v - x0) / (x1 - x0)) * iw;
  const sy = (v: number) => M.t + ((y.flip ? v - y0 : y1 - v) / (y1 - y0)) * ih;
  const ux = (px: number) => (x.flip ? x1 - ((px - M.l) / iw) * (x1 - x0) : x0 + ((px - M.l) / iw) * (x1 - x0));
  const uy = (px: number) => (y.flip ? y0 + ((px - M.t) / ih) * (y1 - y0) : y1 - ((px - M.t) / ih) * (y1 - y0));

  const live = useRef({ box: [x0, x1, y0, y1] as Box, ux, uy });
  live.current = { box: [x0, x1, y0, y1], ux, uy };

  useEffect(() => {
    const el = host.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const { box, ux, uy } = live.current;
      const k = 1.0015 ** (e.deltaY || e.deltaX);
      const px = ux(e.clientX - r.left);
      const py = uy(e.clientY - r.top);
      const kx = e.ctrlKey ? 1 : k;
      const ky = e.shiftKey ? 1 : k;
      setView([px + (box[0] - px) * kx, px + (box[1] - px) * kx, py + (box[2] - py) * ky, py + (box[3] - py) * ky]);
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  }, []);

  const colour = (c: number | string | undefined) => (typeof c === 'string' ? c : tk.series[(c ?? 0) % tk.series.length]);
  const tx = ticks(x0, x1, iw / 70);
  const ty = ticks(y0, y1, ih / 44);
  const any = series.some((s) => s.x.length > 0);

  const paths = useMemo(() => series.map((s) => {
    let d = '';
    let pen = false;
    for (let i = 0; i < s.x.length; i++) {
      const px = sx(s.x[i]);
      const py = sy(s.y[i]);
      if (!Number.isFinite(px) || !Number.isFinite(py)) {
        pen = false;
        continue;
      }
      d += `${pen ? 'L' : 'M'}${px.toFixed(1)} ${py.toFixed(1)}`;
      pen = true;
    }
    return d;
  }), [series, x0, x1, y0, y1, iw, ih, x.flip, y.flip]);

  const nearest = (mx: number, my: number) => {
    let best: { s: number; i: number } | null = null;
    let dist = 24 * 24;
    series.forEach((s, si) => {
      for (let i = 0; i < s.x.length; i++) {
        const d = (sx(s.x[i]) - mx) ** 2 + (sy(s.y[i]) - my) ** 2;
        if (d < dist) {
          dist = d;
          best = { s: si, i };
        }
      }
    });
    return best;
  };

  const local = (e: PointerEvent) => {
    const r = host.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top] as const;
  };
  const down = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0 && e.button !== 1) return;
    const [mx, my] = local(e);
    const pick = !!onCursor && e.button === 0 && !e.shiftKey;
    drag.current = { x: mx, y: my, box: [x0, x1, y0, y1], pick };
    e.currentTarget.setPointerCapture(e.pointerId);
    if (pick) onCursor(ux(mx));
  };
  const move = (e: PointerEvent<SVGSVGElement>) => {
    const [mx, my] = local(e);
    const d = drag.current;
    if (!d) {
      setHover(nearest(mx, my));
      return;
    }
    if (d.pick) {
      onCursor?.(ux(mx));
      return;
    }
    const dx = ((mx - d.x) / iw) * (d.box[1] - d.box[0]) * (x.flip ? 1 : -1);
    const dy = ((my - d.y) / ih) * (d.box[3] - d.box[2]) * (y.flip ? -1 : 1);
    if (Math.abs(mx - d.x) + Math.abs(my - d.y) > 2) setView([d.box[0] + dx, d.box[1] + dx, d.box[2] + dy, d.box[3] + dy]);
  };
  const up = () => (drag.current = null);

  const menu = (at: Element) => openMenu([
    { label: t('plot.fit'), run: () => setView(null) },
    { label: t('plot.grid'), checked: grid, run: () => setPref('grid', !grid) },
    { sep: true },
    { label: t('plot.png'), run: () => svg.current && savePng(svg.current, name, tk.panel) },
    { label: t('plot.svg'), run: () => svg.current && saveSvg(svg.current, name, tk.panel) },
    {
      label: t('plot.csv'),
      run: () => download(csv(series.flatMap((s) => [
        { title: `${s.name} ${x.label}`.trim(), values: s.x }, { title: `${s.name} ${y.label}`.trim(), values: s.y },
      ])), `${name}.csv`, 'text/csv'),
    },
  ], at);

  const shown = series.filter((s) => s.legend !== false && s.name);
  const legendW = 28 + Math.max(0, ...shown.map((s) => textWidth(s.name)));
  const legendH = shown.length * 17 + 2;
  const [lx, ly] = useMemo(() => {
    let best: [number, number] = [0, 0];
    let least = Infinity;
    for (const fy of [0, 1, 0.5]) {
      for (const fx of [1, 0, 0.5]) {
        const x = M.l + 8 + fx * (iw - legendW - 16);
        const y = M.t + 6 + fy * (ih - legendH - 12);
        let hits = 0;
        for (const l of lines) {
          if (!l.label) continue;
          const lw = textWidth(l.label) + 8;
          const [bx, by] = l.x !== undefined ? [sx(l.x) + 4, M.t + 2] : [M.l + iw - 6 - lw, sy(l.y ?? 0) - 16];
          if (bx < x + legendW + 6 && bx + lw > x - 6 && by < y + legendH + 6 && by + 16 > y - 6) hits += 100;
        }
        for (const s of series) {
          const n = s.x.length;
          for (let i = 0; i < n; i += Math.max(1, Math.floor(n / 80))) {
            const px = sx(s.x[i]);
            const py = sy(s.y[i]);
            if (px > x - 6 && px < x + legendW + 6 && py > y - 6 && py < y + legendH + 6) hits++;
          }
        }
        if (hits < least) {
          least = hits;
          best = [x, y];
        }
      }
    }
    return best;
  }, [series, lines, x0, x1, y0, y1, iw, ih, legendW, legendH]);

  const hs = hover ? series[hover.s] : null;
  const hx = hs ? sx(hs.x[hover!.i]) : 0;
  const hy = hs ? sy(hs.y[hover!.i]) : 0;
  const tip = hs ? `${fmtSig(hs.x[hover!.i])}, ${fmtSig(hs.y[hover!.i])}` : '';
  const tipW = tip.length * 6.6 + 12;

  return (
    <div ref={host} className="plot">
      {size.w > 0 && (
        <svg
          ref={svg}
          width={size.w}
          height={size.h}
          fontFamily={FONT}
          fontSize={11}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
          onPointerLeave={() => setHover(null)}
          onDoubleClick={() => setView(null)}
        >
          <clipPath id={`clip-${name}`}>
            <rect x={M.l} y={M.t} width={iw} height={ih} />
          </clipPath>
          {grid && (
            <g stroke={tk.border} strokeWidth={1} shapeRendering="crispEdges">
              {tx.major.map((v) => <line key={`gx${v}`} x1={sx(v)} x2={sx(v)} y1={M.t} y2={M.t + ih} />)}
              {ty.major.map((v) => <line key={`gy${v}`} x1={M.l} x2={M.l + iw} y1={sy(v)} y2={sy(v)} />)}
            </g>
          )}
          <g stroke={tk.text} strokeWidth={1} fill="none" shapeRendering="crispEdges">
            {tx.major.map((v) => <path key={`x${v}`} d={`M${sx(v)} ${M.t + ih}v-5M${sx(v)} ${M.t}v5`} />)}
            {tx.minor.map((v) => <path key={`xm${v}`} d={`M${sx(v)} ${M.t + ih}v-3M${sx(v)} ${M.t}v3`} />)}
            {ty.major.map((v) => <path key={`y${v}`} d={`M${M.l} ${sy(v)}h5M${M.l + iw} ${sy(v)}h-5`} />)}
            {ty.minor.map((v) => <path key={`ym${v}`} d={`M${M.l} ${sy(v)}h3M${M.l + iw} ${sy(v)}h-3`} />)}
          </g>
          <g fill={tk.text} style={{ fontVariantNumeric: 'tabular-nums' }}>
            {tx.major.map((v) => <text key={v} x={sx(v)} y={M.t + ih + 14} textAnchor="middle">{tickLabel(v, tx.digits)}</text>)}
            {ty.major.map((v) => <text key={v} x={M.l - 6} y={sy(v) + 4} textAnchor="end">{tickLabel(v, ty.digits)}</text>)}
          </g>
          <g fill={tk.text} fontSize={12}>
            <text x={M.l + iw / 2} y={size.h - 7} textAnchor="middle">{title(x)}</text>
            <text transform={`translate(13 ${M.t + ih / 2}) rotate(-90)`} textAnchor="middle">{title(y)}</text>
          </g>
          <g clipPath={`url(#clip-${name})`}>
            {lines.map((l, i) => {
              const c = l.color === undefined ? tk.text2 : colour(l.color);
              const at = Math.round(l.x !== undefined ? sx(l.x) : sy(l.y ?? 0)) + 0.5;
              return (
                <g key={i}>
                  {l.x !== undefined
                    ? <line x1={at} x2={at} y1={M.t} y2={M.t + ih} stroke={c} strokeWidth={1} strokeDasharray={l.dash ? '4 3' : undefined} shapeRendering="crispEdges" />
                    : <line x1={M.l} x2={M.l + iw} y1={at} y2={at} stroke={c} strokeWidth={1} strokeDasharray={l.dash ? '4 3' : undefined} shapeRendering="crispEdges" />}
                  {l.label && (l.x !== undefined
                    ? <text x={at + 4} y={M.t + 13} fill={c}>{l.label}</text>
                    : <text x={M.l + iw - 6} y={at - 4} fill={c} textAnchor="end">{l.label}</text>)}
                </g>
              );
            })}
            {series.map((s, i) => (
              <g key={i} opacity={s.stale ? 0.4 : 1} stroke={s.stale ? tk.text2 : colour(s.color)}>
                <path d={paths[i]} fill="none" strokeWidth={1.3} strokeLinejoin="round" strokeDasharray={dashOf(s.dash)} />
                {s.marks && Array.from({ length: s.x.length }, (_, j) => j)
                  .filter((j) => j % Math.ceil(s.x.length / 90) === 0 && Number.isFinite(s.y[j]))
                  .map((j) => <circle key={j} cx={sx(s.x[j])} cy={sy(s.y[j])} r={2.2} fill={tk.panel} strokeWidth={1.1} />)}
              </g>
            ))}
            {cursor !== undefined && <path d={`M${Math.round(sx(cursor)) + 0.5} ${M.t}v${ih}`} stroke={tk.accent} strokeWidth={1} fill="none" shapeRendering="crispEdges" />}
          </g>
          <rect x={M.l + 0.5} y={M.t + 0.5} width={iw - 1} height={ih - 1} fill="none" stroke={tk.text} strokeWidth={1} shapeRendering="crispEdges" />
          {legend && shown.length > 1 && (
            <g fontSize={12}>
              <rect x={lx - 4} y={ly - 2} width={legendW + 8} height={legendH + 4} fill={tk.panel} opacity={0.85} />
              {shown.map((s, i) => (
                <g key={i} transform={`translate(${lx} ${ly + 13 + i * 17})`} opacity={s.stale ? 0.4 : 1}>
                  <line x1={0} x2={18} y1={-4} y2={-4} stroke={s.stale ? tk.text2 : colour(s.color)} strokeWidth={1.3} strokeDasharray={dashOf(s.dash)} />
                  <text x={24} y={0} fill={tk.text}>{s.name}</text>
                </g>
              ))}
            </g>
          )}
          {hs && (
            <g data-live pointerEvents="none">
              <circle cx={hx} cy={hy} r={3.2} fill={colour(hs.color)} />
              <g transform={`translate(${Math.min(hx + 8, size.w - tipW - 4)} ${Math.max(hy - 26, M.t + 2)})`}>
                <rect width={tipW} height={19} fill={tk.panel} stroke={tk.border} />
                <text x={6} y={13.5} fill={tk.text} style={{ fontVariantNumeric: 'tabular-nums' }}>{tip}</text>
              </g>
            </g>
          )}
        </svg>
      )}
      {!any && empty && <div className="plot-empty">{empty}</div>}
      <button type="button" className="plot-menu" title={t('file.export')} onClick={(e) => menu(e.currentTarget)}>
        <svg width="14" height="14" viewBox="0 0 14 14"><path d="M2 7h.01M7 7h.01M12 7h.01" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
      </button>
    </div>
  );
}

export function Plots({ children }: { children: ReactNode }) {
  return <div className="plots">{children}</div>;
}
