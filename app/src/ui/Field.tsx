import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { clamp, cx, fmt, snap } from './format';

export interface FieldProps {
  value: number;
  onChange(v: number): void;
  // end of a drag, a wheel run or a typed value: one undo step ends here
  onDone?(): void;
  step?: number;
  min?: number;
  max?: number;
  digits?: number;
  unit?: string;
  // shown value = value * scale, for metres shown as millimetres
  scale?: number;
  disabled?: boolean;
  label?: string;
  className?: string;
}

let scrolledAt = 0;
if (typeof document !== 'undefined') {
  document.addEventListener('wheel', (e) => {
    if (!e.defaultPrevented) scrolledAt = e.timeStamp;
  });
}

export function Field({ value, onChange, onDone, step, min = -Infinity, max = Infinity, digits = 3, unit, scale = 1, disabled, label, className }: FieldProps) {
  const [text, setText] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const drag = useRef<{ x: number; v: number; moved: boolean } | null>(null);
  const idle = useRef(0);
  const cancel = useRef(false);
  const stepped = useRef(false);
  const inc = step ?? 10 ** -digits / scale;
  const shown = fmt(value * scale, digits);

  const put = (v: number) => {
    const next = clamp(snap(v, inc / 10), min, max);
    if (next !== value) onChange(next);
  };
  const live = useRef({ value, put, onDone, disabled });
  live.current = { value, put, onDone, disabled };

  useEffect(() => {
    const el = box.current!;
    const wheel = (e: WheelEvent) => {
      const now = live.current;
      // a page that is being scrolled runs over fields: those do not move
      if (now.disabled || e.timeStamp - scrolledAt < 350) return;
      e.preventDefault();
      const d = e.deltaY || e.deltaX;
      now.put(now.value - Math.sign(d) * inc * (e.shiftKey ? 0.1 : e.ctrlKey ? 10 : 1));
      clearTimeout(idle.current);
      idle.current = window.setTimeout(() => live.current.onDone?.(), 400);
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  }, [inc]);

  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (disabled || text !== null || e.button !== 0) return;
    drag.current = { x: e.clientX, v: value, moved: false };
    box.current!.setPointerCapture(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.x;
    if (!d.moved && Math.abs(dx) < 3) return;
    d.moved = true;
    put(d.v + Math.round(dx) * inc * (e.shiftKey ? 0.1 : e.ctrlKey ? 10 : 1));
  };
  const up = () => {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    if (d.moved) onDone?.();
    else input.current!.focus();
  };

  const leave = () => {
    const typed = text;
    setText(null);
    if (typed === null) return;
    const v = Number(typed.replace(',', '.'));
    const changed = !cancel.current && typed.trim() !== '' && Number.isFinite(v) && typed !== shown;
    if (changed) onChange(clamp(v / scale, min, max));
    if (changed || stepped.current) onDone?.();
    cancel.current = stepped.current = false;
  };
  const key = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter' || e.key === 'Escape') {
      cancel.current = e.key === 'Escape';
      input.current!.blur();
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      const v = clamp(snap(value + (e.key === 'ArrowUp' ? inc : -inc) * (e.shiftKey ? 0.1 : e.ctrlKey ? 10 : 1), inc / 10), min, max);
      onChange(v);
      stepped.current = true;
      setText(fmt(v * scale, digits));
    }
  };

  return (
    <div
      ref={box}
      className={cx('field', className, text !== null && 'editing', disabled && 'disabled')}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
    >
      <input
        ref={input}
        value={text ?? shown}
        readOnly={text === null}
        disabled={disabled}
        aria-label={label}
        spellCheck={false}
        inputMode="decimal"
        onFocus={(e) => {
          setText(shown);
          e.target.select();
        }}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={key}
        onBlur={leave}
      />
      {unit && <span className="unit">{unit}</span>}
    </div>
  );
}
