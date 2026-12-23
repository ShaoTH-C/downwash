import { expect, test } from 'vitest';
import { decode, EngineError, parseError } from './decode';

test('arrays take the place of their marks, at any depth', () => {
  const a = new Float32Array([1, 2, 3]);
  const b = new Uint32Array([7]);
  const out = decode('{"n":2,"parts":[{"id":"wing","positions":{"$":0},"indices":{"$":1}}],"note":{"$":"text"}}', [a, b]) as {
    n: number; parts: { positions: Float32Array; indices: Uint32Array }[]; note: { $: string };
  };
  expect(out.n).toBe(2);
  expect(out.parts[0].positions).toBe(a);
  expect(out.parts[0].indices).toBe(b);
  expect(out.note).toEqual({ $: 'text' });
});

test('a reply without arrays is plain JSON', () => {
  expect(decode('[{"alpha":1.5,"ok":true}]', [])).toEqual([{ alpha: 1.5, ok: true }]);
});

test('an error keeps its code and values', () => {
  const e = parseError('{"code":"unknownFoil","id":"tip"}');
  expect(e).toBeInstanceOf(EngineError);
  expect(e.code).toBe('unknownFoil');
  expect(e.values).toEqual({ id: 'tip' });
});

test('anything else that is thrown counts as a crash', () => {
  const e = parseError('RuntimeError: unreachable');
  expect(e.code).toBe('crash');
  expect(e.values.detail).toBe('RuntimeError: unreachable');
});
