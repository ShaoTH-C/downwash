import { useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useT } from '../i18n';
import { select, type Selection } from '../model/store';
import type { Aircraft } from '../model/types';
import { Field } from '../ui/Field';
import { cx, fmtSig } from '../ui/format';
import { useTokens } from '../ui/theme';
import { divergingCss, limit } from '../view/colour';
import { Panels, Ribbon } from '../view/loads';
import { OUTLINE, PlaneModel } from '../view/plane';
import { openView, StageContext, StripContext, type View } from '../view/stage';
import './aircraft.css';
import { CgSymbol, Marks, NpSymbol, Triad, type Mark } from './marks';
import { layers, quick, useBalance, useErrorText, useLayers, useQuick, useShape, useSolve, type Layers } from './quick';
import { Sym } from './Sym';

export function Scene({ aircraft, selection, hidden, children }: { aircraft: Aircraft | undefined; selection: Selection; hidden: boolean; children?: ReactNode }) {
  const t = useT();
  const host = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View | null>(null);
  const [failed, setFailed] = useState(false);
  const [shown, setShown] = useState(false);
  const [strip, setStrip] = useState<HTMLElement | null>(null);
  const { view: back } = useTokens();

  useEffect(() => {
    let live = true;
    let open: View | null = null;
    openView(host.current!).then((v) => {
      open = v;
      if (live) setView(v);
      else v.dispose();
    }, () => live && setFailed(true));
    return () => {
      live = false;
      open?.dispose();
      setView(null);
    };
  }, []);

  useLayoutEffect(() => view?.hide(hidden), [view, hidden]);
  useLayoutEffect(() => view?.paint(back[0], back[1]), [view, back]);

  return (
    <div className={cx('scene', hidden && 'hidden')}>
      <div ref={host} className="scene-canvas" />
      {aircraft && !shown && !failed && <div className="blank">{t('state.loading')}</div>}
      {failed && <div className="blank">{t('error.noGpu')}</div>}
      {view && (
        <StageContext.Provider value={view}>
          {aircraft && <Plane key={aircraft.id} view={view} aircraft={aircraft} selection={selection} hidden={hidden} onShown={setShown} />}
          <Triad />
          <div ref={setStrip} className="switches">{aircraft && <Switches study={selection.kind === 'study'} />}</div>
          <StripContext.Provider value={strip}>{children}</StripContext.Provider>
        </StageContext.Provider>
      )}
    </div>
  );
}

function Plane({ view, aircraft, selection, hidden, onShown }: { view: View; aircraft: Aircraft; selection: Selection; hidden: boolean; onShown(v: boolean): void }) {
  const study = selection.kind === 'study';
  const asked = hidden ? undefined : aircraft;
  const shape = useShape(asked);
  const solve = useSolve(study ? undefined : asked);
  const balance = useBalance(asked);
  const on = useLayers();
  const tk = useTokens();
  const words = useErrorText(shape);
  const fitted = useRef(false);

  const model = useMemo(() => new PlaneModel(), []);
  const ribbon = useMemo(() => new Ribbon(), []);
  const panels = useMemo(() => new Panels(), []);
  useLayoutEffect(() => {
    view.plane.add(model.group, ribbon.group, panels.mesh);
    return () => {
      view.plane.remove(model.group, ribbon.group, panels.mesh);
      model.dispose();
      ribbon.dispose();
      panels.dispose();
    };
  }, [view, model, ribbon, panels]);

  useLayoutEffect(() => {
    view.onPick = (id) => {
      const kind = aircraft.surfaces.some((s) => s.id === id) ? 'surface' : 'body';
      select({ kind, aircraft: aircraft.id, id });
    };
  }, [view, aircraft]);

  const value = shape.value;
  useLayoutEffect(() => {
    if (!value) return;
    model.set(value, aircraft);
    view.changed();
    if (!fitted.current) view.fit();
    fitted.current = true;
  }, [view, model, value, aircraft]);
  useLayoutEffect(() => {
    if (value && shape.rest) view.settle();
  }, [view, value, shape.rest]);

  const failing = !value && !!words;
  useEffect(() => {
    if (failing) onShown(true);
    if (!value) return () => onShown(false);
    const end = view.onDraw(() => {
      onShown(true);
      end();
    });
    return end;
  }, [view, !value, failing, onShown]);

  const point = study ? undefined : solve.value;
  const strips = on.lift && value ? point?.strips : undefined;
  const pressure = on.pressure && value ? point?.panels : undefined;
  const top = useMemo(() => (pressure ? limit(pressure.dcp) : 1), [pressure]);

  useLayoutEffect(() => {
    ribbon.group.visible = !!strips;
    if (strips && value) ribbon.set(strips, (0.13 * value.span) / value.mac, tk.accent, tk.error);
    view.invalidate();
  }, [view, ribbon, strips, value?.span, value?.mac, tk]);

  useLayoutEffect(() => {
    panels.mesh.visible = !!pressure;
    if (pressure) panels.set(pressure.corners, pressure.dcp, top);
    view.invalidate();
  }, [view, panels, pressure, top]);

  const selected = selection.kind === 'surface' || selection.kind === 'body' ? selection.id : null;
  useLayoutEffect(() => {
    model.style({ selected, accent: tk.accent, line: '#2a313b', lines: on.lines, skin: !pressure });
    view.invalidate();
  }, [view, model, value, selected, tk, on.lines, !pressure]);

  const marks = useMemo(() => {
    const out: Mark[] = [];
    if (value && selection.kind === 'surface') {
      let at = 0;
      for (const s of aircraft.surfaces) {
        const nose = (k: number) => 3 * ((at + k) * OUTLINE + (OUTLINE - 1) / 2);
        if (s.id === selection.id && nose(s.stations.length - 1) < value.stations.length) {
          s.stations.forEach((_, k) => out.push({
            key: `s${k}`, at: [value.stations[nose(k)], value.stations[nose(k) + 1], value.stations[nose(k) + 2]], node: <span className="station">{k + 1}</span>,
          }));
        }
        at += s.stations.length;
      }
    }
    if (value && selection.kind === 'masses') {
      for (const m of aircraft.masses) out.push({ key: m.id, at: m.position, node: <span className="mass"><span>{m.name}</span></span> });
    }
    const b = balance.value;
    if (value && b) {
      out.push({ key: 'np', at: [b.neutralPoint, 0, b.cg[2]], node: <NpSymbol /> });
      out.push({ key: 'cg', at: b.cg, node: <CgSymbol /> });
    }
    return out;
  }, [value, aircraft, selection, balance.value]);

  return (
    <>
      {!value && words && <div className="blank">{words}</div>}
      <Marks marks={marks} />
      {!study && !hidden && <QuickPanel aircraft={aircraft} />}
      {pressure && (
        <div className="legend3d">
          <Sym text="Δc_p" />
          <div>
            <i style={{ background: divergingCss }} />
            <p><span>{fmtSig(-top, 2)}</span><span>0</span><span>{fmtSig(top, 2)}</span></p>
          </div>
        </div>
      )}
    </>
  );
}

function Switches({ study }: { study: boolean }) {
  const t = useT();
  const on = useLayers();
  const items: [keyof Layers, string][] = [['lift', t('term.lift')], ['pressure', t('air.dcp')], ['lines', t('air.lines')]];
  return (
    <>
      {items.filter(([k]) => !study || k === 'lines').map(([k, label]) => (
        <Switch key={k} on={on[k]} onChange={(v) => layers.set((s) => ({ ...s, [k]: v }))} label={label} />
      ))}
    </>
  );
}

export function Switch({ on, onChange, label }: { on: boolean; onChange(v: boolean): void; label: string }) {
  return <button type="button" aria-pressed={on} className={cx('switch', on && 'on')} onClick={() => onChange(!on)}>{label}</button>;
}

export function InStrip({ children }: { children: ReactNode }) {
  const strip = useContext(StripContext);
  return strip && createPortal(children, strip);
}

function QuickPanel({ aircraft }: { aircraft: Aircraft }) {
  const t = useT();
  const q = useQuick();
  const solve = useSolve(aircraft);
  const words = useErrorText(solve);
  const v = solve.value;
  const d = solve.drag;
  const totals: [name: string, text: string, old: boolean][] = v
    ? [
      ['C_L', v.CL.toFixed(3), false], ['C_D', d ? d.CD.toFixed(4) : '', solve.rough],
      ['C_m', v.Cm.toFixed(3), false], ['L/D', d && d.CD > 0 ? (d.CL / d.CD).toFixed(1) : '', solve.rough],
    ]
    : [];
  return (
    <div className="quick">
      <label>{t('term.speed')}</label>
      <Field value={q.speed} onChange={(speed) => quick.set((s) => ({ ...s, speed }))} step={0.1} digits={1} min={0.5} max={150} unit="m/s" label={t('term.speed')} />
      <label>{t('term.alpha')}</label>
      <Field value={q.alpha} onChange={(alpha) => quick.set((s) => ({ ...s, alpha }))} step={0.1} digits={1} min={-90} max={90} unit="°" label={t('term.alpha')} />
      {words && <span className="wide note">{words}</span>}
      {!words && v && (
        <dl className="wide">
          {totals.map(([name, text, old]) => (
            <div key={name} className={cx(old && 'stale')}><dt><Sym text={name} /></dt><dd>{text}</dd></div>
          ))}
        </dl>
      )}
      {!words && v && v.stalled > 0 && <span className="wide note error">{t('error.stalled')} {(100 * v.stalled).toFixed(0)} %</span>}
    </div>
  );
}
