import { useEffect, useRef, useSyncExternalStore } from 'react';
import type { Args, Fn, Part, Result } from '../engine/calls';
import { EngineError, run } from '../engine/client';
import { createStore } from '../ui/store';
import * as idb from './idb';

// cyrb53 (bryc, public domain), as 16 hex digits
export function hash(v: unknown): string {
  const s = typeof v === 'string' ? v : JSON.stringify(v);
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 2654435761);
    h2 = Math.imul(h2 ^ c, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (h2 >>> 0).toString(16).padStart(8, '0') + (h1 >>> 0).toString(16).padStart(8, '0');
}

export interface Io<P> {
  part(p: P): void;
  progress(done: number, total: number): void;
  signal: AbortSignal;
}

export interface Task<R, P = never> {
  key: string;
  // results of one slot follow each other: the last finished one stays on screen, marked stale, until the next is there
  slot?: string;
  label?: string;
  persist?: boolean;
  family?: string;
  keep?: number;
  run(io: Io<P>): Promise<R>;
}

export type RunState = 'idle' | 'running' | 'done' | 'failed';

export interface Snapshot<R, P> {
  state: RunState;
  value?: R;
  parts: P[];
  error?: EngineError;
  done: number;
  total: number;
}

export interface Outcome<R, P> extends Snapshot<R, P> {
  stale: boolean;
  run(): void;
  stop(): void;
}

interface Entry {
  snap: Snapshot<unknown, unknown>;
  abort: AbortController;
  label?: string;
}

const IDLE: Snapshot<never, never> = { state: 'idle', parts: [], done: 0, total: 0 };
const entries = new Map<string, Entry>();
const watchers = new Map<string, Set<() => void>>();
const holds = new Map<string, number>();
const latest = new Map<string, { key: string; snap: Snapshot<unknown, unknown> }>();
const families = new Map<string, string[]>();

export interface Activity {
  key: string;
  label: string;
  done: number;
  total: number;
}

export const activity = createStore<Activity[]>([]);

function publish(key: string) {
  for (const fn of [...(watchers.get(key) ?? [])]) fn();
  const list: Activity[] = [];
  for (const [k, e] of entries) {
    if (e.snap.state === 'running' && e.label) list.push({ key: k, label: e.label, done: e.snap.done, total: e.snap.total });
  }
  const now = activity.get();
  if (list.length !== now.length || list.some((a, i) => a.key !== now[i].key || a.done !== now[i].done || a.total !== now[i].total)) activity.set(list);
}

function remember(task: Task<unknown, unknown>) {
  const family = task.family ?? task.slot;
  if (!family) return;
  const keep = task.keep ?? 6;
  const keys = families.get(family) ?? [];
  families.set(family, keys);
  keys.push(task.key);
  while (keys.length > keep) {
    const old = keys.findIndex((k) => !holds.get(k) && entries.get(k)?.snap.state !== 'running');
    if (old < 0) break;
    entries.delete(keys.splice(old, 1)[0]);
  }
}

export function start<R, P>(task: Task<R, P>) {
  if (entries.has(task.key)) return;
  const entry: Entry = { snap: { state: 'running', parts: [], done: 0, total: 0 }, abort: new AbortController(), label: task.label };
  entries.set(task.key, entry);
  remember(task as Task<unknown, unknown>);
  const io: Io<P> = {
    signal: entry.abort.signal,
    part(p) {
      entry.snap = { ...entry.snap, parts: [...entry.snap.parts, p] };
      publish(task.key);
    },
    progress(done, total) {
      entry.snap = { ...entry.snap, done, total };
      publish(task.key);
    },
  };
  const work = async () => {
    if (task.persist) {
      const hit = await idb.get(task.key);
      if (hit !== undefined) return hit as R;
    }
    const value = await task.run(io);
    if (task.persist) void idb.put(task.key, value);
    return value;
  };
  work().then(
    (value) => {
      entry.snap = { ...entry.snap, state: 'done', value };
      if (task.slot) latest.set(task.slot, { key: task.key, snap: entry.snap });
      publish(task.key);
    },
    (err: unknown) => {
      if (err instanceof EngineError && err.code === 'aborted') {
        entries.delete(task.key);
      } else {
        const error = err instanceof EngineError ? err : new EngineError('crash', { detail: String(err) });
        entry.snap = { ...entry.snap, state: 'failed', error };
      }
      publish(task.key);
    },
  );
  publish(task.key);
}

export function stop(key: string) {
  entries.get(key)?.abort.abort();
}

export function forget(key: string) {
  const e = entries.get(key);
  if (!e || e.snap.state === 'running') return;
  entries.delete(key);
  publish(key);
}

function watch(key: string, fn: () => void) {
  const set = watchers.get(key) ?? new Set();
  watchers.set(key, set);
  set.add(fn);
  return () => {
    set.delete(fn);
    if (!set.size) watchers.delete(key);
  };
}

export function hold(key: string) {
  holds.set(key, (holds.get(key) ?? 0) + 1);
  return () => {
    const n = (holds.get(key) ?? 1) - 1;
    if (n > 0) {
      holds.set(key, n);
      return;
    }
    holds.delete(key);
    setTimeout(() => {
      if (!holds.get(key) && entries.get(key)?.snap.state === 'running') stop(key);
    }, 250);
  };
}

export function peek<R, P = never>(key: string): Snapshot<R, P> {
  return (entries.get(key)?.snap ?? IDLE) as Snapshot<R, P>;
}

export function latestOf(slot: string) {
  return latest.get(slot);
}

export function useSnapshot<R, P = never>(key: string): Snapshot<R, P> {
  return useSyncExternalStore((fn) => watch(key, fn), () => peek<R, P>(key));
}

export function useTask<R, P = never>(task: Task<R, P> | null, auto = true): Outcome<R, P> {
  const key = task?.key ?? '';
  const now = useRef(task);
  now.current = task;
  useEffect(() => {
    if (!key) return;
    if (auto && now.current) start(now.current);
    return hold(key);
  }, [key, auto]);
  const snap = useSnapshot<R, P>(key);
  const last = useRef<{ key: string; snap: Snapshot<R, P> } | null>(null);
  if (snap.state === 'done') last.current = { key, snap };
  const before = (task?.slot ? (latest.get(task.slot) as { key: string; snap: Snapshot<R, P> } | undefined) : undefined) ?? last.current;
  const stale = snap.state !== 'done' && !!before && before.key !== key;
  return {
    ...snap,
    value: snap.state === 'done' ? snap.value : before?.snap.value,
    stale,
    run() {
      if (!now.current) return;
      forget(key);
      start(now.current);
    },
    stop: () => stop(key),
  };
}

export function call<F extends Fn>(
  fn: F,
  args: Args[F],
  opts: { urgent?: boolean; slot?: string; label?: string; persist?: boolean } = {},
): Task<Result[F], Part[F]> {
  return {
    key: hash([fn, args]),
    slot: opts.slot,
    label: opts.label,
    persist: opts.persist,
    family: opts.slot ?? fn,
    keep: opts.urgent ? 8 : 64,
    run: (io) => run(fn, args, { urgent: opts.urgent, slot: opts.slot, signal: io.signal, onPart: io.part }),
  };
}

// the value of a task, from the cache or computed now: for tasks that are made of other tasks
export function result<R, P>(task: Task<R, P>, signal?: AbortSignal): Promise<R> {
  start(task);
  const release = hold(task.key);
  return new Promise<R>((resolve, reject) => {
    const end = () => {
      unwatch();
      release();
    };
    const check = () => {
      const s = peek<R, P>(task.key);
      if (s.state === 'running') return;
      end();
      if (s.state === 'done') resolve(s.value as R);
      else reject(s.error ?? new EngineError('aborted'));
    };
    const unwatch = watch(task.key, check);
    signal?.addEventListener('abort', () => {
      end();
      reject(new EngineError('aborted'));
    }, { once: true });
    check();
  });
}
