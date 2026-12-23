import type { ReactNode } from 'react';
import { cx } from './format';

export interface Column<T> {
  key: string;
  title: string;
  unit?: string;
  width?: number | string;
  align?: 'left' | 'right';
  cell(row: T, index: number): ReactNode;
}

// cells hold fields: a row is 26 px and a number sits where the one above it sits
export function DataTable<T>({ rows, columns, selected, onSelect, rowKey, foot }: {
  rows: readonly T[];
  columns: Column<T>[];
  selected?: number;
  onSelect?(index: number): void;
  rowKey?(row: T, index: number): string;
  foot?: ReactNode;
}) {
  return (
    <table className="table">
      <colgroup>
        {columns.map((c) => <col key={c.key} style={{ width: c.width }} />)}
      </colgroup>
      <thead>
        <tr>
          {columns.map((c) => (
            <th key={c.key} className={c.align ?? 'right'}>
              {c.title}
              {c.unit && <span className="unit">{c.unit}</span>}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row, i) => (
          <tr key={rowKey ? rowKey(row, i) : i} className={cx(i === selected && 'on')} onPointerDown={() => onSelect?.(i)}>
            {columns.map((c) => <td key={c.key} className={c.align ?? 'right'}>{c.cell(row, i)}</td>)}
          </tr>
        ))}
      </tbody>
      {foot && (
        <tfoot>
          <tr>
            <td colSpan={columns.length}>{foot}</td>
          </tr>
        </tfoot>
      )}
    </table>
  );
}
