import glider from '../../../crates/model/fixtures/glider.json';
import type { Lang } from '../ui/theme';
import type { Project } from './types';

const ZH: Record<string, string> = {
  'Two metre glider': '两米滑翔机',
  Glider: '滑翔机',
  Wing: '机翼',
  Tailplane: '平尾',
  Fin: '垂尾',
  Fuselage: '机身',
  Battery: '电池',
  'Receiver and servos': '接收机与舵机',
  'Motor and propeller': '电机与螺旋桨',
  'Root section': '根部翼型极曲线',
  'Level flight': '平飞极曲线',
  'Modes at 12 m/s': '12 m/s 模态',
  Gust: '阵风',
  Pitching: '俯仰振荡',
  'Tunnel at 6 degrees': '6° 风洞',
};

function renamed(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(renamed);
  if (v === null || typeof v !== 'object') return v;
  return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, k === 'name' && typeof x === 'string' ? (ZH[x] ?? x) : renamed(x)]));
}

const en = glider as unknown as Project;
const zh = renamed(glider) as Project;

export function startProject(lang: Lang): Project {
  return lang === 'zh' ? zh : en;
}

export function isStart(p: Project): boolean {
  return p === en || p === zh;
}
