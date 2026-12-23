// where the time of a dragged handle goes: every stage in ms after the event that caused it
const WATCH = `(() => {
  const w = window.__feel = { starts: [], marks: {}, on: true };
  const mark = (k) => (w.marks[k] ??= []).push(performance.now());
  w.mark = mark;
  addEventListener('pointermove', (e) => w.on && w.starts.push(e.timeStamp), true);
  const jobs = new Map();
  const heard = new WeakSet();
  const post = Worker.prototype.postMessage;
  Worker.prototype.postMessage = function (m, ...rest) {
    if (m.fn) {
      jobs.set(m.id, m.fn);
      mark(m.fn + ' asked');
      if (!heard.has(this)) {
        heard.add(this);
        this.addEventListener('message', (e) => 'done' in e.data && mark(jobs.get(e.data.id) + ' answered'));
      }
    }
    return post.call(this, m, ...rest);
  };
  const seen = {};
  const read = {
    handle: () => document.querySelector('[data-handle="thickness"] .hit')?.getAttribute('y'),
    outline: () => document.querySelector('[data-outline]')?.getAttribute('d'),
    curve: () => [...document.querySelectorAll('.plot path[stroke-dasharray="5 3"]')].slice(0, 3).map((p) => p.getAttribute('d')).join('|'),
  };
  for (const k in read) seen[k] = read[k]();
  const look = (what) => {
    for (const k in read) {
      const d = read[k]();
      if (d !== seen[k]) {
        seen[k] = d;
        mark(k + ' in the page');
        requestAnimationFrame(() => mark(k + ' frame'));
      }
    }
  };
  new MutationObserver(look).observe(document.querySelector('.centre'), { subtree: true, childList: true, attributes: true });
  new PerformanceObserver((l) => w.on && l.getEntries().forEach((e) => (w.long ??= []).push(Math.round(e.duration)))).observe({ type: 'longtask' });
})()`;

function table({ starts, marks, long = [] }) {
  const rows = {};
  for (const [k, times] of Object.entries(marks)) {
    const ms = starts.flatMap((t, i) => {
      const at = times.find((x) => x > t && x < (starts[i + 1] ?? t + 1000));
      return at ? [at - t] : [];
    }).sort((a, b) => a - b);
    if (ms.length) rows[k] = `${ms[ms.length >> 1].toFixed(1)} median, ${ms.at(-1).toFixed(1)} worst, ${ms.length} of ${starts.length}`;
  }
  return { ...rows, 'long tasks': long.length };
}

export default async function (page) {
  await page.open({ theme: 'light', lang: 'zh', w: 1530, h: 943, clear: true });
  await page.wait(1200);
  await page.select('foil:root');
  await page.eval(WATCH);
  await page.drag('[data-handle="thickness"]', 0, -60, { steps: 30, pause: 120 });
  await page.idle();
  await page.shot('dragged');
  const drag = table(await page.eval('window.__feel'));
  // the same without a pointer: a value stepped by the keyboard code of the field
  await page.eval('(window.__feel.starts = [], window.__feel.marks = {}, window.__feel.long = [])');
  await page.eval(`(async () => {
    const input = document.querySelector('.sec-edit input');
    for (let i = 0; i < 10; i++) {
      window.__feel.starts.push(performance.now());
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
      await new Promise((r) => setTimeout(r, 150));
    }
  })()`);
  return { drag, still: table(await page.eval('window.__feel')) };
}
