import type { EngineError } from '../engine/client';
import { errorText, translate } from '../i18n';
import type { Lang } from '../ui/theme';

// the dock has room for the numbers that the outline leaves out
export function refusal(lang: Lang, { code, values }: Pick<EngineError, 'code' | 'values'>): string {
  const n = (key: string, digits = 1) => Number(values?.[key]).toFixed(digits).replace('-', '\u2212');
  const text = errorText(lang, code, values);
  const colon = lang === 'zh' ? '：' : ': ';
  if (code === 'elevatorLimit' && values && 'needed' in values) return `${text}${colon}${translate(lang, 'st.needed', { needed: n('needed'), limit: n('limit') })}`;
  if (code === 'notEnoughLift' && values && 'share' in values) return `${text}${colon}${translate(lang, 'st.ofWeight', { share: (100 * Number(values.share)).toFixed(0) })}`;
  if (code === 'diverged' && values && 't' in values) return `${text}${colon}t = ${n('t', 2)} s`;
  return text;
}
