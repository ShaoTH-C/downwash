// 30 moves of the span field; for each the time until the frame with new vertices, and until the lift distribution has a new path
const drag = `(async () => {
  const field = document.querySelector('.inspector .field');
  const canvas = document.querySelector('.scene canvas');
  const path = () => document.querySelector('.dock .plot svg g[clip-path] path')?.getAttribute('d') ?? '';
  const r = field.getBoundingClientRect();
  const fire = (type, x) => field.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, button: 0, buttons: 1, clientX: x, clientY: r.top + 10 }));
  field.setPointerCapture = () => {};
  const frame = () => new Promise((ok) => requestAnimationFrame(ok));
  const mesh = [];
  const lift = [];
  let x = r.left + 20;
  fire('pointerdown', x);
  fire('pointermove', x += 5);
  await new Promise((ok) => setTimeout(ok, 400));
  for (let i = 0; i < 30; i++) {
    const rev = canvas.dataset.rev;
    const old = path();
    const t0 = performance.now();
    fire('pointermove', x += i < 15 ? 4 : -3);
    let a = 0;
    let b = 0;
    while ((!a || (old && !b)) && performance.now() - t0 < 400) {
      await frame();
      const now = performance.now() - t0;
      if (!a && canvas.dataset.rev !== rev) a = now;
      if (!b && path() !== old) b = now;
    }
    mesh.push(a || 400);
    if (old) lift.push(b || 400);
  }
  fire('pointerup', x);
  const sum = (v) => { v.sort((p, q) => p - q); return v.length ? { median: +v[v.length >> 1].toFixed(1), worst: +v[v.length - 1].toFixed(1) } : null; };
  return { mesh: sum(mesh), lift: sum(lift), span: document.querySelector('.inspector .field input').value };
})()`;

const look = () => (process.argv.includes('--dark') ? { theme: 'dark', lang: 'en' } : { theme: 'light', lang: 'zh' });

async function drawn(page) {
  await page.until(`document.querySelector('.scene canvas')?.dataset.rev > 0 && !document.querySelector('.viewport .blank')`);
}

// turns of the wheel at a point of the viewport
async function near(page, fx, fy) {
  for (let i = 0; i < 9; i++) {
    await page.wheel('.scene canvas', -240, { fx, fy });
    await page.wait(20);
  }
  await page.wait(200);
}

// types a value into the first field after a label of the inspector
export async function put(page, label, value) {
  await page.eval(`(() => {
    const all = [...document.querySelectorAll('.inspector *')];
    const from = all.findIndex((e) => !e.children.length && e.textContent.trim() === ${JSON.stringify(label)});
    const field = all.slice(from + 1).find((e) => e.matches('.field'));
    if (from < 0 || !field) throw new Error('no field ' + ${JSON.stringify(label)});
    document.querySelectorAll('[data-put]').forEach((e) => e.removeAttribute('data-put'));
    field.dataset.put = '1';
    field.scrollIntoView({ block: 'center' });
  })()`);
  await page.wait(50);
  await page.click('[data-put]', { fx: 0.3 });
  await page.type(String(value));
  await page.key('Enter');
}

// round trips of the engine calls, queue included
const clock = `(() => {
  window.trips = {};
  window.last = {};
  const f = Worker.prototype.postMessage;
  Worker.prototype.postMessage = function (m, ...r) {
    if (m && m.fn) {
      const from = performance.now();
      const name = m.fn + (m.fn === 'plane.solve' ? (JSON.parse(m.args).condition.viscous === false ? ' lattice' : ' viscous') : '');
      const end = (e) => {
        if (e.data.id !== m.id || !('done' in e.data)) return;
        this.removeEventListener('message', end);
        (window.trips[name] ??= []).push(performance.now() - from);
      };
      if (m.fn !== 'section.polar') window.last[name] = [this, m];
      this.addEventListener('message', end);
    }
    return f.call(this, m, ...r);
  };
})()`;

const listen = `(() => { window.asked = []; const f = Worker.prototype.postMessage; Worker.prototype.postMessage = function (m, ...r) { if (m && m.fn) window.asked.push(m.fn); return f.call(this, m, ...r); }; })()`;

async function asked(page) {
  return page.eval(`window.asked.splice(0).reduce((n, f) => ({ ...n, [f]: (n[f] ?? 0) + 1 }), {})`);
}

// the last call of each kind sent again, one at a time on a quiet page
const alone = `(async () => {
  const out = {};
  const sent = Object.entries(window.last).filter(([name]) => /plane.(solve|shape)/.test(name));
  const [lattice, viscous] = ['lattice', 'viscous'].map((k) => window.last['plane.solve ' + k]);
  if (lattice && viscous) {
    const args = JSON.stringify({ ...JSON.parse(lattice[1].args), polars: JSON.parse(viscous[1].args).polars });
    sent.push(['lattice with polars', [lattice[0], { ...lattice[1], args }]]);
  }
  for (const [name, [worker, m]] of sent) {
    const v = [];
    for (let i = 0; i < 20; i++) {
      const id = 1e9 + i;
      const t0 = performance.now();
      await new Promise((ok) => {
        const end = (e) => e.data.id === id && (worker.removeEventListener('message', end), ok());
        worker.addEventListener('message', end);
        worker.postMessage({ ...m, id });
      });
      v.push(performance.now() - t0);
    }
    v.sort((a, b) => a - b);
    out[name] = [v[0].toFixed(1), v[10].toFixed(1), v[19].toFixed(1), (m.args.length / 1024).toFixed(1) + ' KB'].join(' ');
  }
  return out;
})()`;

async function pull(page) {
  await page.eval(clock);
  const times = await page.eval(drag);
  await page.wait(300);
  times.calls = await page.eval(`Object.fromEntries(Object.entries(window.trips).map(([k, v]) => { v.sort((a, b) => a - b); return [k, [v.length, +v[v.length >> 1].toFixed(1), +v[v.length - 1].toFixed(1)].join(' ')]; }))`);
  return times;
}

// --drag: the span dragged while the section polars of a new browser are being made, then in a page that finds them in the database
async function twice(page) {
  const idle = page.idle;
  const wing = async () => {
    await drawn(page);
    await page.eval(`document.querySelector('[data-row="surface:wing"] .name').click()`);
    await page.wait(500);
  };
  page.idle = async () => {};
  await page.open({ theme: 'light', lang: 'zh', w: 1530, h: 943, clear: true });
  await wing();
  console.log('cold', JSON.stringify(await pull(page)));
  page.idle = idle;
  const t0 = Date.now();
  await page.idle(38000);
  console.log('polars', Date.now() - t0);
  page.idle = async () => {};
  await page.open({ clear: true });
  await wing();
  await page.wait(1500);
  console.log('warm', JSON.stringify(await pull(page)));
  await page.wait(1000);
  console.log('alone', JSON.stringify(await page.eval(alone)));
}

// --span: a much larger wing typed into a view nobody has moved, then into one that was moved
async function grown(page) {
  const idle = page.idle;
  page.idle = async () => {};
  await page.open({ theme: 'light', lang: 'en', w: 1530, h: 943, clear: true });
  await drawn(page);
  page.idle = idle;
  await page.idle(38000);
  await page.click('[data-row="surface:wing"] .name');
  await page.wait(300);
  await page.eval(clock);
  await put(page, 'Span', 2.6);
  await page.wait(2500);
  await page.shot('span-untouched');
  await page.wheel('.scene canvas', 120, { fx: 0.5, fy: 0.5 });
  await put(page, 'Span', 3.4);
  await page.wait(2500);
  await page.shot('span-touched');
  const got = await page.eval(drag);
  await page.wait(1500);
  console.log(JSON.stringify({ got, alone: await page.eval(alone) }));
}

// the battery moved along x: time until the centre of gravity mark and the plot follow
const shift = `(async () => {
  const field = document.querySelectorAll('.inspector tbody tr:first-child .field')[1];
  const dock = () => document.querySelector('.dock .plot svg').innerHTML;
  const mark = () => document.querySelector('.marks').lastElementChild.style.transform;
  const r = field.getBoundingClientRect();
  const fire = (type, x) => field.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, button: 0, buttons: 1, clientX: x, clientY: r.top + 10 }));
  field.setPointerCapture = () => {};
  const from = field.querySelector('input').value;
  const cg = [];
  const plot = [];
  let x = r.left + 10;
  fire('pointerdown', x);
  fire('pointermove', x += 5);
  await new Promise((ok) => setTimeout(ok, 600));
  for (let i = 0; i < 25; i++) {
    const [m, d] = [mark(), dock()];
    const t0 = performance.now();
    fire('pointermove', x += 4);
    let [a, b] = [0, 0];
    while ((!a || !b) && performance.now() - t0 < 600) {
      await new Promise((ok) => requestAnimationFrame(ok));
      const now = performance.now() - t0;
      if (!a && mark() !== m) a = now;
      if (!b && dock() !== d) b = now;
    }
    cg.push(a || 600);
    plot.push(b || 600);
  }
  fire('pointerup', x);
  const sum = (v) => { v.sort((p, q) => p - q); return [+v[0].toFixed(1), +v[12].toFixed(1), +v[24].toFixed(1)].join(' '); };
  return { from, to: field.querySelector('input').value, cg: sum(cg), plot: sum(plot) };
})()`;

// --balance: the values of the aircraft, the marks in the view and the plot of the masses
async function balance(page) {
  page.idle = async () => {};
  await page.open({ ...look(), w: 1530, h: 943, clear: true });
  await drawn(page);
  await page.click('[data-row="aircraft:glider"] .name');
  await page.wait(1500);
  await page.shot('balance');
  await page.click('[data-row="masses:glider"] .name');
  await page.wait(1500);
  await page.shot('balance-masses');
  const out = await page.eval(shift);
  await page.wait(500);
  await page.shot('balance-moved');
  await page.click('[data-row="aircraft:glider"] .name');
  await page.wait(500);
  out.after = await page.eval(`document.querySelector('.inspector').innerText.replace(/\\n/g, ' ').slice(0, 500)`);
  return out;
}

// the selected mode and the flight as the viewport shows them: the way of the neutral point mark around the centre of gravity in 1.2 s
const track = `new Promise((done) => {
  const marks = document.querySelectorAll('.marks .mark3d');
  const at = (e) => e.style.transform.match(/-?[\\d.]+/g).map(Number);
  const v = [];
  const t0 = performance.now();
  const f = () => {
    const [n, c] = [at(marks[marks.length - 2]), at(marks[marks.length - 1])];
    const t = performance.now() - t0;
    v.push([Math.round(t), ...n, ...c]);
    if (t < 1200) requestAnimationFrame(f);
    else done({ frames: v.length, range: [1, 2, 3, 4].map((k) => { const w = v.map((r) => r[k]); return +(Math.max(...w) - Math.min(...w)).toFixed(1); }), some: v.filter((_, i) => i % Math.ceil(v.length / 12) === 0).map((r) => r.map(Math.round).join(' ')) });
  };
  f();
})`;

// --motion: each mode twice and the flight twice
async function motion(page) {
  await page.open({ ...look(), w: 1530, h: 943, clear: true });
  await drawn(page);
  page.idle = async () => {};
  await page.click('[data-row="study:s3"] .name');
  await page.until(`document.querySelectorAll('.dock tbody tr').length > 3`, 30000);
  for (const i of process.argv.includes('--late') ? [3, 4, 5] : [1, 2, 3, 4, 5]) {
    await page.click(`.dock tbody tr:nth-child(${i})`);
    await page.wait(250);
    await page.shot(`mode-${i}-a`);
    await page.wait(1000);
    await page.shot(`mode-${i}-b`);
    console.log('mode', i, JSON.stringify(await page.eval(track)));
  }
  await page.click('[data-row="study:s4"] .name');
  await page.until(`!!document.querySelector('.dock .tabs-end .btn')`, 20000);
  await page.click('.dock .tabs-end .btn');
  await page.wait(1200);
  await page.shot('flight-a');
  await page.wait(1000);
  await page.shot('flight-b');
  console.log('flight', JSON.stringify(await page.eval(track)));
}

export default async function (page) {
  if (process.argv.includes('--motion')) return motion(page);
  if (process.argv.includes('--balance')) return balance(page);
  if (process.argv.includes('--span')) return grown(page);
  if (process.argv.includes('--drag')) return twice(page);
  await page.open({ theme: 'light', lang: 'zh', w: 1530, h: 943, clear: true });
  await drawn(page);
  await page.shot('open');
  await page.click('[data-row="surface:wing"] .name');
  await page.wait(300);
  await page.shot('wing');
  const times = await pull(page);
  await page.wait(1500);
  await page.shot('wing-rest');
  await near(page, 0.4, 0.5);
  await page.shot('root');
  await page.key('F');
  await page.wait(100);
  await near(page, 0.66, 0.28);
  await page.shot('tail');
  await page.click('[data-row="aircraft:glider"] .name');
  await page.eval(`document.querySelectorAll('.inspector .group')[2].querySelectorAll('input[type=checkbox]').forEach((c) => c.click())`);
  await page.wait(200);
  await page.shot('measured');
  await page.open({ theme: 'dark', lang: 'en', clear: true });
  await drawn(page);
  await page.click('[data-row="body:fuselage"] .name');
  await page.wait(300);
  await page.shot('fuselage');
  await page.click('[data-row="surface:wing"] .name');
  await page.eval(`document.querySelectorAll('.switch')[1].click()`);
  await page.wait(300);
  await page.shot('pressure');
  await page.eval(`document.querySelectorAll('.switch')[1].click()`);
  await put(page, 'Deflection', 15);
  await page.wait(900);
  await page.shot('aileron');
  await page.click('[data-row="surface:wing"] .name');
  await put(page, 'Span', 2.6);
  await page.wait(1200);
  await page.shot('span');
  await page.click('[data-row="surface:fin"] .name');
  await page.wait(300);
  await page.shot('fin');
  await page.eval(listen);
  await page.click('[data-row^="foil:"] .name');
  await page.wait(300);
  await page.eval(`(() => { const e = [...document.querySelectorAll('.inspector input')].find((e) => e.value === '2412'); e.focus(); e.select(); })()`);
  await page.type('4415');
  await page.key('Enter');
  await page.wait(1200);
  const hidden = await asked(page);
  await page.shot('hidden');
  await page.click('[data-row="surface:wing"] .name');
  await page.wait(900);
  const shown = await asked(page);
  await page.shot('shown');
  return { times, hidden, shown };
}
