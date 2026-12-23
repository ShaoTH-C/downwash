import { useEffect, useState, type ReactNode } from 'react';
import { cx, fmt } from './format';

export function Button({ children, onClick, primary, disabled, title, active }: {
  children: ReactNode; onClick?(): void; primary?: boolean; disabled?: boolean; title?: string; active?: boolean;
}) {
  return (
    <button type="button" className={cx('btn', primary && 'primary', active && 'active')} onClick={onClick} disabled={disabled} title={title}>
      {children}
    </button>
  );
}

export interface Option<V extends string> {
  value: V;
  label: string;
}

export function Select<V extends string>({ value, options, onChange, disabled, label }: {
  value: V; options: Option<V>[]; onChange(v: V): void; disabled?: boolean; label?: string;
}) {
  return (
    <select className="select" value={value} disabled={disabled} aria-label={label} onChange={(e) => onChange(e.target.value as V)}>
      {options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
    </select>
  );
}

export function Check({ checked, onChange, label, disabled }: { checked: boolean; onChange(v: boolean): void; label?: string; disabled?: boolean }) {
  return (
    <label className={cx('check', disabled && 'disabled')}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      {label && <span>{label}</span>}
    </label>
  );
}

export function TextField({ value, onChange, label, className, placeholder }: {
  value: string; onChange(v: string): void; label?: string; className?: string; placeholder?: string;
}) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  return (
    <input
      className={cx('text', className)}
      value={text}
      aria-label={label}
      placeholder={placeholder}
      spellCheck={false}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => text !== value && onChange(text)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
        if (e.key === 'Escape') {
          setText(value);
          e.currentTarget.blur();
        }
      }}
    />
  );
}

export function Tabs<V extends string>({ value, items, onChange, children }: {
  value: V; items: Option<V>[]; onChange(v: V): void; children?: ReactNode;
}) {
  return (
    <div className="tabs" role="tablist">
      {items.map((it) => (
        <button key={it.value} type="button" role="tab" aria-selected={it.value === value} className={cx('tab', it.value === value && 'on')} onClick={() => onChange(it.value)}>
          {it.label}
        </button>
      ))}
      {children && <div className="tabs-end">{children}</div>}
    </div>
  );
}

export function Group({ title, children, actions }: { title?: string; children: ReactNode; actions?: ReactNode }) {
  return (
    <section className="group">
      {(title || actions) && (
        <header>
          <span>{title}</span>
          {actions}
        </header>
      )}
      {children}
    </section>
  );
}

export function Row({ label, children, wide }: { label: string; children: ReactNode; wide?: boolean }) {
  return (
    <div className={cx('row', wide && 'wide')}>
      <span className="row-label">{label}</span>
      <div className="row-value">{children}</div>
    </div>
  );
}

// a number the program worked out: same place and alignment as a field, not editable
export function Value({ value, digits = 3, unit, scale = 1, stale }: { value: number | undefined; digits?: number; unit?: string; scale?: number; stale?: boolean }) {
  return (
    <div className={cx('value', stale && 'stale')}>
      <span>{value === undefined ? '' : fmt(value * scale, digits)}</span>
      {unit && <span className="unit">{unit}</span>}
    </div>
  );
}

// stands where an answer would stand: no trim, stalled, not available
export function Note({ children, kind = 'muted' }: { children: ReactNode; kind?: 'muted' | 'warn' | 'error' }) {
  return <div className={cx('note', kind)}>{children}</div>;
}
