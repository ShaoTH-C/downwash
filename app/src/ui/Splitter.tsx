import { useRef, type PointerEvent } from 'react';

export function Splitter({ dir, onMove }: { dir: 'col' | 'row'; onMove(delta: number): void }) {
  const last = useRef<number | null>(null);
  const pos = (e: PointerEvent) => (dir === 'col' ? e.clientX : e.clientY);
  return (
    <div
      className={`splitter split-${dir}`}
      role="separator"
      onPointerDown={(e) => {
        last.current = pos(e);
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        if (last.current === null) return;
        onMove(pos(e) - last.current);
        last.current = pos(e);
      }}
      onPointerUp={() => (last.current = null)}
      onPointerCancel={() => (last.current = null)}
    />
  );
}
