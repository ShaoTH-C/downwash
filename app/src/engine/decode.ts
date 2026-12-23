export class EngineError extends Error {
  code: string;
  values: Record<string, string | number>;

  constructor(code: string, values: Record<string, string | number> = {}) {
    super(code);
    this.code = code;
    this.values = values;
  }
}

export function decode(json: string, arrays: ArrayBufferView[]): unknown {
  return JSON.parse(json, (_key, v: unknown) => {
    const at = v !== null && typeof v === 'object' ? (v as { $?: unknown }).$ : undefined;
    return typeof at === 'number' ? arrays[at] : v;
  });
}

export function parseError(text: string): EngineError {
  if (text.startsWith('{')) {
    const { code, ...values } = JSON.parse(text) as { code?: string } & Record<string, string | number>;
    if (code) return new EngineError(code, values);
  }
  return new EngineError('crash', { detail: text });
}
