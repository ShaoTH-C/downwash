import { prefs, usePref, type Lang } from '../ui/theme';
import aircraftEn from './aircraft.en';
import aircraftZh from './aircraft.zh';
import sectionsEn from './sections.en';
import sectionsZh from './sections.zh';
import shellEn from './shell.en';
import shellZh from './shell.zh';
import studiesEn from './studies.en';
import studiesZh from './studies.zh';

const en = { ...shellEn, ...sectionsEn, ...aircraftEn, ...studiesEn };
const zh: typeof en = { ...shellZh, ...sectionsZh, ...aircraftZh, ...studiesZh };

export type Key = keyof typeof en;
export type Vars = Record<string, string | number>;
export type T = (key: Key, vars?: Vars) => string;

const tables: Record<Lang, Record<string, string>> = { en, zh };

function fill(text: string, vars?: Vars) {
  return vars ? text.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m)) : text;
}

export function translate(lang: Lang, key: Key, vars?: Vars) {
  return fill(tables[lang][key], vars);
}

export const t: T = (key, vars) => translate(prefs.get().lang, key, vars);

export function useT(): T {
  const lang = usePref('lang');
  return (key, vars) => translate(lang, key, vars);
}

// engine errors arrive as codes; one without words shows as it is
export function errorText(lang: Lang, code: string, vars?: Vars) {
  const text = tables[lang][`error.${code}`];
  return text ? fill(text, vars) : code;
}
