import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { cx } from './format';
import { createStore, useStore } from './store';

export interface MenuItem {
  label?: string;
  run?(): void;
  disabled?: boolean;
  checked?: boolean;
  hint?: string;
  sep?: boolean;
}

interface Open {
  items: MenuItem[];
  x: number;
  y: number;
}

const menu = createStore<Open | null>(null);

export function openMenu(items: MenuItem[], at: { x: number; y: number } | Element) {
  if (at instanceof Element) {
    const r = at.getBoundingClientRect();
    menu.set({ items, x: r.left, y: r.bottom + 2 });
  } else {
    menu.set({ items, x: at.x, y: at.y });
  }
}

export function MenuHost() {
  const open = useStore(menu, (m) => m);
  const ref = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ x: 0, y: 0 });

  useLayoutEffect(() => {
    if (!open || !ref.current) return;
    const r = ref.current.getBoundingClientRect();
    setAt({ x: Math.max(4, Math.min(open.x, innerWidth - r.width - 4)), y: Math.max(4, Math.min(open.y, innerHeight - r.height - 4)) });
    ref.current.focus();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const close = () => menu.set(null);
    const down = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) close();
    };
    const key = (e: KeyboardEvent) => e.key === 'Escape' && close();
    addEventListener('pointerdown', down, true);
    addEventListener('keydown', key);
    addEventListener('resize', close);
    addEventListener('blur', close);
    return () => {
      removeEventListener('pointerdown', down, true);
      removeEventListener('keydown', key);
      removeEventListener('resize', close);
      removeEventListener('blur', close);
    };
  }, [open]);

  if (!open) return null;
  return (
    <div ref={ref} className="menu" role="menu" tabIndex={-1} style={{ left: at.x, top: at.y }} onContextMenu={(e) => e.preventDefault()}>
      {open.items.map((it, i) => it.sep ? <div key={i} className="menu-sep" /> : (
        <button
          key={i}
          type="button"
          role="menuitem"
          className={cx('menu-item', it.checked && 'checked')}
          disabled={it.disabled}
          onClick={() => {
            menu.set(null);
            it.run?.();
          }}
        >
          <span>{it.label}</span>
          {it.hint && <span className="menu-hint">{it.hint}</span>}
        </button>
      ))}
    </div>
  );
}
