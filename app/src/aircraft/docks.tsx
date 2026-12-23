import { useMemo } from 'react';
import { useT } from '../i18n';
import type { Selection } from '../model/store';
import type { Aircraft, Body } from '../model/types';
import { Tabs } from '../ui/controls';
import { Plot, Plots, type Series } from '../ui/Plot';
import { loading, useBalance, useErrorText, useShape, useSolve } from './quick';

export function AircraftDock({ aircraft, selection }: { aircraft: Aircraft; selection: Selection }) {
  const body = selection.kind === 'body' ? aircraft.bodies.find((b) => b.id === selection.id) : undefined;
  if (body) return <BodyDock aircraft={aircraft} body={body} />;
  if (selection.kind === 'masses') return <BalanceDock aircraft={aircraft} />;
  return <LiftDock aircraft={aircraft} only={selection.kind === 'surface' ? selection.id : null} />;
}

function LiftDock({ aircraft, only }: { aircraft: Aircraft; only: string | null }) {
  const t = useT();
  const solve = useSolve(aircraft);
  const words = useErrorText(solve);
  const strips = solve.value?.strips;
  const { surfaces } = aircraft;
  const stale = !!words;
  const plots = useMemo(() => {
    const load: Series[] = [];
    const cl: Series[] = [];
    const wash: Series[] = [];
    let upright = false;
    surfaces.forEach((s, i) => {
      if (!strips || (only ? s.id !== only : s.role === 'fin')) return;
      const l = loading(strips, i, s);
      if (!l) return;
      upright ||= l.upright;
      const own = { name: s.name, x: l.s, color: i, stale };
      load.push({ ...own, y: l.load });
      if (only || s.role === 'wing') load.push({ name: t('air.elliptic'), x: l.elliptic.s, y: l.elliptic.load, color: 5, dash: true, stale });
      cl.push({ ...own, y: l.cl });
      wash.push({ ...own, y: l.alphaI });
    });
    return { load, cl, wash, x: { label: upright ? 'z' : 'y', unit: 'm' } };
  }, [strips, surfaces, only, stale, t('air.elliptic')]);
  return (
    <>
      <Tabs value="lift" items={[{ value: 'lift', label: t('air.distribution') }]} onChange={() => {}} />
      <div className="dock-body">
        {strips && (
          <Plots>
            <Plot name="lift-distribution" x={plots.x} y={{ label: 'C_l c / c̄' }} series={plots.load} />
            <Plot name="local-lift" x={plots.x} y={{ label: 'C_l' }} series={plots.cl} />
            <Plot name="induced-angle" x={plots.x} y={{ label: 'α_i', unit: '°' }} series={plots.wash} />
          </Plots>
        )}
        {!strips && words && <div className="blank">{words}</div>}
      </div>
    </>
  );
}

// every row of the mesh lies at one x
function silhouette(positions: Float32Array) {
  const rows = new Map<number, [x: number, low: number, high: number, wide: number]>();
  for (let i = 0; i < positions.length; i += 3) {
    const [x, y, z] = [positions[i], positions[i + 1], positions[i + 2]];
    const key = Math.round(x * 1e5);
    const r = rows.get(key) ?? [x, z, z, y];
    rows.set(key, [x, Math.min(r[1], z), Math.max(r[2], z), Math.max(r[3], y)]);
  }
  return [...rows.values()].sort((a, b) => a[0] - b[0]);
}

function BodyDock({ aircraft, body }: { aircraft: Aircraft; body: Body }) {
  const t = useT();
  const shape = useShape(aircraft);
  const words = useErrorText(shape);
  const part = shape.value?.parts.find((p) => p.kind === 'body' && p.id === body.id);
  const { side, top } = useMemo(() => {
    const rows = part ? silhouette(part.positions) : [];
    const x = [...rows.map((r) => r[0]), ...rows.map((r) => r[0]).reverse()];
    const closed = (low: number[], high: number[]) => [...high, ...low.reverse()];
    const [, y0, z0] = body.position;
    const at = body.sections.map((s) => body.position[0] + s.x);
    const dots = (y: number[]): Series => ({ name: '', x: at.flatMap((v) => [v, v, NaN]), y, color: 0, marks: true });
    return {
      side: [
        { name: '', x, y: closed(rows.map((r) => r[1]), rows.map((r) => r[2])), color: 0 },
        dots(body.sections.flatMap((s) => [z0 + s.z - s.height / 2, z0 + s.z + s.height / 2, NaN])),
      ],
      top: [
        { name: '', x, y: closed(rows.map((r) => 2 * y0 - r[3]), rows.map((r) => r[3])), color: 0 },
        dots(body.sections.flatMap((s) => [y0 - s.width / 2, y0 + s.width / 2, NaN])),
      ],
    };
  }, [part, body]);
  return (
    <>
      <Tabs value="outline" items={[{ value: 'outline', label: t('air.outline') }]} onChange={() => {}} />
      <div className="dock-body">
        {part && (
          <Plots>
            <Plot equal name="fuselage-side" x={{ label: 'x', unit: 'm' }} y={{ label: 'z', unit: 'm' }} series={side} />
            <Plot equal name="fuselage-top" x={{ label: 'x', unit: 'm' }} y={{ label: 'y', unit: 'm' }} series={top} />
          </Plots>
        )}
        {!part && words && <div className="blank">{words}</div>}
      </div>
    </>
  );
}

function BalanceDock({ aircraft }: { aircraft: Aircraft }) {
  const t = useT();
  const balance = useBalance(aircraft);
  const shape = useShape(aircraft);
  const words = useErrorText(balance) ?? useErrorText(shape);
  const b = balance.value;
  const mac = shape.value?.mac;
  const plot = useMemo(() => {
    if (!b || !mac) return null;
    const x = [b.neutralPoint - 0.4 * mac, b.neutralPoint + 0.15 * mac];
    if (b.cg[0] < x[0]) x[0] = b.cg[0] - 0.05 * mac;
    if (b.cg[0] > x[1]) x[1] = b.cg[0] + 0.05 * mac;
    return {
      series: [
        { name: t('term.margin'), x, y: x.map((v) => (100 * (b.neutralPoint - v)) / mac), color: 0 },
        { name: t('term.cg'), x: [b.cg[0]], y: [b.staticMargin], color: 1, marks: true },
      ],
      lines: [{ x: b.cg[0], label: t('term.cg'), color: 1 }, { x: b.neutralPoint, label: t('term.np'), color: 2, dash: true }, { y: 0 }],
    };
  }, [b, mac, t('term.margin')]);
  return (
    <>
      <Tabs value="balance" items={[{ value: 'balance', label: t('air.balance') }]} onChange={() => {}} />
      <div className="dock-body">
        {plot && <Plot name="balance" x={{ label: `${t('term.cg')} x`, unit: 'm' }} y={{ label: t('term.margin'), unit: '%' }} series={plot.series} lines={plot.lines} legend={false} />}
        {!plot && words && <div className="blank">{words}</div>}
      </div>
    </>
  );
}
