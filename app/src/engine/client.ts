import { createStore } from '../ui/store';
import { LONG, type Args, type Fn, type Part, type Result } from './calls';
import { decode, EngineError, parseError } from './decode';

export { EngineError };

export interface RunOptions<F extends Fn> {
  onPart?: (p: Part[F]) => void;
  signal?: AbortSignal;
  urgent?: boolean;
  // an urgent call replaces a waiting urgent call of the same slot; the slot is the call's name unless given
  slot?: string;
}

interface Job {
  id: number;
  fn: Fn;
  args: string;
  long: boolean;
  urgent: boolean;
  slot: string;
  onPart?: (p: unknown) => void;
  resolve(v: unknown): void;
  reject(e: EngineError): void;
}

interface Seat {
  worker: Worker;
  job: Job | null;
  quick: boolean;
}

interface Packed {
  json: string;
  arrays: ArrayBufferView[];
}

type Out = { id: number } & ({ part: Packed } | { done: Packed | null } | { error: string });

const limit = Math.max(2, Math.min(6, (navigator.hardwareConcurrency || 4) - 2));
const pool: Seat[] = [];
const queue: Job[] = [];
let nextId = 1;
let holding = 0;
let started = false;

// Long calls wait until the page has shown its first picture: five workers at full load starve the start of the 3D view.
export function startLong() {
  if (started) return;
  started = true;
  pump();
}

// while a handle moves, long calls wait between their steps: the cores belong to what follows the hand
function hush() {
  const long = pool.filter((s) => s.job?.long);
  if (!holding) for (const s of long) s.worker.postMessage({ hold: true });
  clearTimeout(holding);
  holding = window.setTimeout(() => {
    holding = 0;
    for (const s of pool) s.worker.postMessage({ hold: false });
  }, 180);
}

export const engineLoad = createStore({ busy: 0, queued: 0 });

function retire(seat: Seat) {
  seat.worker.terminate();
  pool.splice(pool.indexOf(seat), 1);
  if (seat.quick && pool[0]) pool[0].quick = true;
}

function seatWorker(quick: boolean): Seat {
  const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
  const seat: Seat = { worker, job: null, quick };
  worker.onmessage = (e: MessageEvent<Out>) => {
    const m = e.data;
    const job = seat.job;
    if (!job || job.id !== m.id) return;
    if ('part' in m) {
      job.onPart?.(decode(m.part.json, m.part.arrays));
      return;
    }
    seat.job = null;
    if ('error' in m) {
      const err = parseError(m.error);
      if (err.code === 'crash') retire(seat);
      job.reject(err);
    } else {
      job.resolve(m.done ? decode(m.done.json, m.done.arrays) : undefined);
    }
    pump();
  };
  worker.onerror = (e) => {
    const job = seat.job;
    seat.job = null;
    retire(seat);
    job?.reject(new EngineError('crash', { detail: e.message }));
    pump();
  };
  return seat;
}

// the first worker only takes short calls, so a moving handle never waits behind a polar
function seatFor(job: Job): Seat | undefined {
  if (job.long && !started) return undefined;
  const free = pool.find((s) => !s.job && !(job.long && s.quick));
  if (free) return free;
  while (pool.length < limit) {
    const seat = seatWorker(pool.length === 0);
    pool.push(seat);
    if (!(job.long && seat.quick)) return seat;
  }
  return undefined;
}

function pump() {
  for (let i = 0; i < queue.length;) {
    const job = queue[i];
    const seat = seatFor(job);
    if (!seat) {
      i++;
      continue;
    }
    queue.splice(i, 1);
    seat.job = job;
    seat.worker.postMessage({ id: job.id, fn: job.fn, args: job.args });
    if (holding && job.long) seat.worker.postMessage({ hold: true });
  }
  engineLoad.set({ busy: pool.filter((s) => s.job).length, queued: queue.length });
}

function cancel(job: Job) {
  const i = queue.indexOf(job);
  if (i >= 0) {
    queue.splice(i, 1);
    job.reject(new EngineError('aborted'));
    pump();
    return;
  }
  pool.find((s) => s.job === job)?.worker.postMessage({ cancel: job.id });
}

export function run<F extends Fn>(fn: F, args: Args[F], opts: RunOptions<F> = {}): Promise<Result[F]> {
  return new Promise<Result[F]>((resolve, reject) => {
    if (opts.signal?.aborted) {
      reject(new EngineError('aborted'));
      return;
    }
    const job: Job = {
      id: nextId++, fn, args: JSON.stringify(args), long: LONG.has(fn), urgent: !!opts.urgent, slot: opts.slot ?? fn,
      onPart: opts.onPart as ((p: unknown) => void) | undefined,
      resolve: resolve as (v: unknown) => void,
      reject,
    };
    if (job.urgent) {
      hush();
      const old = queue.findIndex((j) => j.urgent && j.slot === job.slot);
      if (old >= 0) queue.splice(old, 1)[0].reject(new EngineError('aborted'));
      const after = queue.findLastIndex((j) => j.urgent);
      queue.splice(after + 1, 0, job);
    } else {
      queue.push(job);
    }
    opts.signal?.addEventListener('abort', () => cancel(job), { once: true });
    pump();
  });
}
