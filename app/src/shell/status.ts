import { createStore } from '../ui/store';

export interface Flash {
  text: string;
  kind: 'info' | 'warn' | 'error';
}

export const flashed = createStore<Flash | null>(null);
let timer = 0;

export function flash(text: string, kind: Flash['kind'] = 'info') {
  flashed.set({ text, kind });
  clearTimeout(timer);
  timer = window.setTimeout(() => flashed.set(null), 8000);
}
