import { expect, test } from 'vitest';
import { EngineError } from '../engine/decode';
import { hash, hold, latestOf, peek, start, stop, type Task } from './results';

const tick = () => new Promise((r) => setTimeout(r, 0));

test('the same inputs give the same key, any change another one', () => {
  const a = { foil: { code: '2412' }, reynolds: [1e5, 2e5], ncrit: 9 };
  expect(hash(a)).toBe(hash(structuredClone(a)));
  expect(hash(a)).toHaveLength(16);
  expect(hash({ ...a, ncrit: 9.5 })).not.toBe(hash(a));
  expect(hash({ ...a, reynolds: [2e5, 1e5] })).not.toBe(hash(a));
});

test('a task runs once, its parts arrive in order', async () => {
  let runs = 0;
  const task: Task<number, number> = {
    key: 'once',
    slot: 'slot-a',
    async run(io) {
      runs++;
      io.part(1);
      io.part(2);
      return 3;
    },
  };
  start(task);
  start(task);
  expect(peek('once').state).toBe('running');
  await tick();
  expect(runs).toBe(1);
  expect(peek<number, number>('once')).toMatchObject({ state: 'done', value: 3, parts: [1, 2] });
  expect(latestOf('slot-a')?.key).toBe('once');
});

test('a failure keeps the code of the engine', async () => {
  start({ key: 'bad', run: () => Promise.reject(new EngineError('noTrim')) });
  await tick();
  expect(peek('bad').state).toBe('failed');
  expect(peek('bad').error?.code).toBe('noTrim');
});

test('a stopped task leaves no result behind', async () => {
  const task: Task<number> = {
    key: 'long',
    run: (io) => new Promise((_, reject) => io.signal.addEventListener('abort', () => reject(new EngineError('aborted')))),
  };
  start(task);
  stop('long');
  await tick();
  expect(peek('long').state).toBe('idle');
});

test('a running task that nobody holds is stopped', async () => {
  let aborted = false;
  start<number, never>({
    key: 'held',
    run: (io) => new Promise((_, reject) => io.signal.addEventListener('abort', () => {
      aborted = true;
      reject(new EngineError('aborted'));
    })),
  });
  hold('held')();
  await new Promise((r) => setTimeout(r, 320));
  expect(aborted).toBe(true);
});

test('finished results of a family are dropped beyond what it keeps', async () => {
  for (let i = 0; i < 5; i++) start({ key: `fam${i}`, family: 'fam', keep: 2, run: () => Promise.resolve(i) });
  await tick();
  start({ key: 'fam5', family: 'fam', keep: 2, run: () => Promise.resolve(5) });
  await tick();
  expect(peek('fam0').state).toBe('idle');
  expect(peek('fam5').state).toBe('done');
});
