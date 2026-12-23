import { createStore, useStore } from './store';

export type Theme = 'light' | 'dark';
export type Lang = 'en' | 'zh';

export const tokens = {
  light: {
    window: '#eef0f3', panel: '#ffffff', raised: '#f6f7f9', border: '#d5d9e0', text: '#1b222c', text2: '#5d6877',
    accent: '#1763d8', select: '#dbe8ff', warn: '#b76a00', error: '#c62d2d', hover: '#eceff4', faint: '#9aa3b0',
    series: ['#2f6fdd', '#e0762b', '#2e9d6a', '#8a5bd6', '#d64f5a', '#6b7684'],
    view: ['#f2f4f7', '#dfe3e9'],
  },
  dark: {
    window: '#0e1116', panel: '#161a21', raised: '#1c212a', border: '#2a303b', text: '#e4e8ee', text2: '#8c97a6',
    accent: '#5aa2ff', select: '#1d3352', warn: '#e2a03f', error: '#f06a6a', hover: '#20262f', faint: '#5f6978',
    series: ['#5b93f0', '#ee8f4a', '#4cba87', '#a783ea', '#ea6f79', '#8e99a8'],
    view: ['#1a1f27', '#0e1116'],
  },
};

export type Tokens = typeof tokens.light;

export interface Prefs {
  theme: Theme;
  lang: Lang;
  left: number;
  right: number;
  dock: number;
  grid: boolean;
}

const KEY = 'downwash.prefs';

function initial(): Prefs {
  const base: Prefs = {
    theme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
    lang: navigator.language.toLowerCase().startsWith('zh') ? 'zh' : 'en',
    left: 224, right: 320, dock: 286, grid: false,
  };
  const saved = localStorage.getItem(KEY);
  return saved ? { ...base, ...(JSON.parse(saved) as Partial<Prefs>) } : base;
}

export const prefs = createStore<Prefs>(initial());

function apply(p: Prefs) {
  const root = document.documentElement;
  const t = tokens[p.theme];
  root.dataset.theme = p.theme;
  root.lang = p.lang === 'zh' ? 'zh-CN' : 'en';
  root.style.colorScheme = p.theme;
  for (const k of ['window', 'panel', 'raised', 'border', 'text', 'text2', 'accent', 'select', 'warn', 'error', 'hover', 'faint'] as const) {
    root.style.setProperty(`--${k}`, t[k]);
  }
  t.series.forEach((c, i) => root.style.setProperty(`--s${i + 1}`, c));
}

apply(prefs.get());
prefs.subscribe(() => {
  apply(prefs.get());
  localStorage.setItem(KEY, JSON.stringify(prefs.get()));
});

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
  prefs.set((p) => ({ ...p, [key]: value }));
}

export function usePref<K extends keyof Prefs>(key: K): Prefs[K] {
  return useStore(prefs, (p) => p[key]);
}

export function useTokens(): Tokens {
  return tokens[usePref('theme')];
}
