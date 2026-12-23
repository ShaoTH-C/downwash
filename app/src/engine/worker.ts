import init, * as wasm from './pkg/wasm.js';
import wasmUrl from './pkg/wasm_bg.wasm?url';

type Reply = [string, ...ArrayBufferView[]];
interface Stepper {
  step(): Reply | null | undefined;
  result?(): Reply;
  free(): void;
}
type Call = (args: string) => Reply | Stepper;
type Ctor = new (args: string) => Stepper;

const exported = wasm as unknown as Record<string, unknown>;
const ready = init({ module_or_path: wasmUrl });
const cancelled = new Set<number>();
const tick = new MessageChannel();
let held = false;
let release: (() => void) | null = null;

function pause() {
  return new Promise<void>((done) => {
    tick.port1.onmessage = () => done();
    tick.port2.postMessage(0);
  });
}

function open(fn: string, args: string): Reply | Stepper {
  const plain = exported[fn.replace('.', '_')];
  if (typeof plain === 'function') return (plain as Call)(args);
  const cls = exported[fn.split('.').map((w) => w[0].toUpperCase() + w.slice(1)).join('')];
  if (typeof cls === 'function') return new (cls as Ctor)(args);
  throw JSON.stringify({ code: 'unavailable', fn });
}

function pack(r: Reply) {
  const [json, ...arrays] = r;
  return { msg: { json, arrays }, transfer: arrays.map((a) => a.buffer as ArrayBuffer) };
}

async function handle(id: number, fn: string, args: string) {
  await ready;
  const got = open(fn, args);
  if (Array.isArray(got)) {
    const { msg, transfer } = pack(got);
    postMessage({ id, done: msg }, { transfer });
    return;
  }
  try {
    for (;;) {
      if (cancelled.delete(id)) throw JSON.stringify({ code: 'aborted' });
      const part = got.step();
      if (!part) break;
      const { msg, transfer } = pack(part);
      postMessage({ id, part: msg }, { transfer });
      await pause();
      if (held) await new Promise<void>((go) => (release = go));
    }
    if (got.result) {
      const { msg, transfer } = pack(got.result());
      postMessage({ id, done: msg }, { transfer });
    } else {
      postMessage({ id, done: null });
    }
  } finally {
    got.free();
  }
}

onmessage = (e: MessageEvent<{ id: number; fn: string; args: string } | { cancel: number } | { hold: boolean }>) => {
  const m = e.data;
  if ('hold' in m) {
    held = m.hold;
    if (!held) release?.();
    return;
  }
  if ('cancel' in m) {
    cancelled.add(m.cancel);
    release?.();
    return;
  }
  handle(m.id, m.fn, m.args)
    .catch((err: unknown) => {
      postMessage({ id: m.id, error: typeof err === 'string' ? err : JSON.stringify({ code: 'crash', detail: String(err) }) });
    })
    .finally(() => cancelled.delete(m.id));
};
