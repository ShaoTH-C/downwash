import { put } from './aircraft.mjs';

// intervals between frames while the wheel moves the camera in every one of them
const turning = `new Promise((done) => {
  const canvas = document.querySelector('.scene canvas');
  const r = canvas.getBoundingClientRect();
  const v = [];
  let last = 0;
  const f = (t) => {
    if (last) v.push(t - last);
    last = t;
    canvas.dispatchEvent(new WheelEvent('wheel', { deltaY: v.length % 2 ? 40 : -40, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, bubbles: true, cancelable: true }));
    if (v.length < 120) requestAnimationFrame(f);
    else { v.sort((a, b) => a - b); done({ median: +v[60].toFixed(1), p95: +v[114].toFixed(1), worst: +v[119].toFixed(1) }); }
  };
  requestAnimationFrame(f);
})`;

const press = (i) => `document.querySelectorAll('.switch')[${i}].click()`;

// --case paint and sizes take pictures, again changes the angle after a run and runs once more; full, yaw or aileron runs that one and shows its end
const cases = {
  async full(page) {
    await page.click('.inspector input[type=checkbox]');
  },
  async yaw(page) {
    await put(page, 'Sideslip', 8);
  },
  async aileron(page) {
    await page.click('[data-row="surface:wing"] .name');
    await page.wait(200);
    await put(page, 'Deflection', 15);
    await page.click('[data-row="study:s6"] .name');
    await page.wait(200);
    await page.click('.inspector input[type=checkbox]');
  },
};

// a second run after a change, then what the tunnel cannot do
async function again(page) {
  const go = `document.querySelector('.tb.go').textContent`;
  const strip = `document.querySelector('.dock .tabs-end').textContent`;
  const look = `[${go}, document.querySelectorAll('.switch').length, !!document.querySelector('.legends.stale'), document.querySelector('.dock').innerText.slice(0, 160)]`;
  await page.click('.tb.go');
  await page.until(`${go} === 'Stop'`);
  await page.until(`${go} === 'Run'`, 25000);
  await put(page, 'Angle of attack', 3);
  await page.wait(700);
  const out = { before: await page.eval(look), during: [] };
  await page.click('.tb.go');
  for (let i = 0; i < 7; i++) {
    await page.wait(700);
    out.during.push(await page.eval(look));
    if (i === 4) await page.shot('tunnel-again');
  }
  await page.eval(`document.querySelectorAll('.inspector input[type=checkbox]')[1].click()`);
  await page.wait(700);
  out.pitch = await page.eval(strip);
  await page.eval(`(() => { const e = document.querySelector('.inspector select'); e.value = [...e.options].find((o) => o.value.startsWith('section')).value; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await page.wait(700);
  out.section = await page.eval(`document.querySelector('.dock').innerText.slice(0, 200)`);
  await page.shot('tunnel-section');
  return out;
}

const flip = (page, i) => page.eval(press(i));
const go = `document.querySelector('.tb.go').textContent`;

// pressure on the skin and streamlines, while it runs, after the end and after a change
async function paint(page) {
  await page.click('.tb.go');
  await page.until(`document.querySelectorAll('.switch').length > 1`, 25000);
  await flip(page, 3);
  await flip(page, 4);
  await page.wait(1500);
  const out = { running: await page.eval(turning) };
  await page.shot('tunnel-paint-running');
  await page.until(`${go} === 'Run'`, 30000);
  await flip(page, 1);
  await page.wait(300);
  await page.shot('tunnel-paint');
  await flip(page, 4);
  await page.wait(300);
  await page.shot('tunnel-streams');
  await flip(page, 3);
  await flip(page, 4);
  await page.wait(300);
  await page.shot('tunnel-skin');
  await flip(page, 2);
  await flip(page, 3);
  await put(page, 'Angle of attack', 3);
  await page.wait(700);
  await page.shot('tunnel-paint-stale');
  return out;
}

// the aircraft, then a section between two walls
async function section(page) {
  const strip = `document.querySelector('.dock .tabs-end').textContent`;
  const out = {};
  const step = (name) => console.log(name, Math.round(performance.now()));
  step('open');
  if (!process.argv.includes('--alone')) {
    await page.click('.tb.go');
    await page.until(`document.querySelectorAll('.switch').length > 1`, 25000);
    step('created');
    await page.until(`${go} === 'Run'`, 24000).catch(() => (out.aircraftEnded = false));
    console.log(await page.eval(strip));
    if (out.aircraftEnded === false) await page.click('.tb.go');
    await page.wait(300);
    await page.shot('tunnel-vortices');
    step('aircraft');
    out.aircraft = await page.eval(strip);
    await flip(page, 1);
    await flip(page, 4);
    await page.wait(300);
    await page.shot('tunnel-skin-lines');
  }
  await page.eval(`(() => { const e = document.querySelector('.inspector select'); e.value = [...e.options].find((o) => o.value.startsWith('section')).value; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await page.wait(900);
  await page.shot('section-before');
  step('section');
  await page.click('.tb.go');
  await page.until(`${go} === 'Stop'`);
  await page.until(`${go} === 'Run'`, 20000).catch(() => (out.ended = false));
  console.log(await page.eval(strip));
  await page.wait(300);
  await page.shot('section-slice');
  step('done');
  out.section = await page.eval(strip);
  await flip(page, 3);
  await flip(page, 4);
  await page.wait(300);
  await page.shot('section-paint');
  await flip(page, 2);
  await page.wait(300);
  await page.shot('section-lines');
  return out;
}

// what sticks out of the viewport or lies over something else
const clash = `(() => {
  const all = [...document.querySelectorAll('.switches, .quick, .legends, .viewport .legend3d')].filter((e) => !e.parentElement.closest('.legends')).map((e) => [e.className, e.getBoundingClientRect()]);
  const v = document.querySelector('.viewport').getBoundingClientRect();
  const out = [];
  all.forEach(([n, a], i) => {
    if (a.left < v.left || a.right > v.right || a.top < v.top || a.bottom > v.bottom) out.push(n + ' clipped');
    for (const [m, b] of all.slice(i + 1)) if (a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom) out.push(n + ' over ' + m);
  });
  return out;
})()`;

async function sizes(page) {
  const out = {};
  for (const [w, h] of [[1920, 1080], [1280, 720]]) {
    await page.open({ theme: 'light', lang: 'zh', w, h, clear: true, query: '?cells=700000' });
    await page.until(`document.querySelector('.scene canvas')?.dataset.rev > 0 && !document.querySelector('.viewport .blank')`);
    await page.click('[data-row="surface:wing"] .name');
    await flip(page, 1);
    await page.wait(900);
    await page.shot('size-wing');
    out[`wing ${w}`] = await page.eval(clash);
    await page.click('[data-row="study:s6"] .name');
    await page.wait(200);
    await page.click('.tb.go');
    await page.until(`document.querySelectorAll('.switch').length > 1`, 25000);
    for (const i of [2, 3, 4]) await flip(page, i);
    await page.eval(`(() => { const e = [...document.querySelectorAll('.quick select')].pop(); e.value = 'pressure'; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await page.wait(1200);
    await page.shot('size-tunnel');
    out[`tunnel ${w}`] = await page.eval(clash);
  }
  return out;
}

async function one(page, name) {
  await cases[name](page);
  await page.wait(500);
  await page.click('.tb.go');
  await page.until(`document.querySelectorAll('.switch').length > 1`, 25000);
  await page.until(`document.querySelector('.tb.go').textContent === 'Run'`, 40000);
  await page.wait(300);
  await page.shot(`tunnel-${name}`);
  await page.eval(press(1));
  await page.eval(press(2));
  await page.wait(300);
  await page.shot(`tunnel-${name}-slice`);
  return page.eval(`document.querySelector('.dock .tabs-end').textContent`);
}

// --cells N on the command line; 700 000 runs to its end within the 75 s of the short lane
export default async function (page) {
  const i = process.argv.indexOf('--cells');
  const cells = i < 0 ? 700000 : Number(process.argv[i + 1]);
  const out = { cells };
  const k = process.argv.indexOf('--case');
  // the section polars take half a minute on a busy machine, the tunnel does not need them
  if (['section', 'sizes'].includes(process.argv[k + 1])) page.idle = async () => {};
  await page.open({ theme: 'dark', lang: 'en', w: 1530, h: 943, clear: true, query: `?cells=${cells}` });
  await page.until(`document.querySelector('.scene canvas')?.dataset.rev > 0`);
  await page.click('[data-row="study:s6"] .name');
  await page.wait(200);
  const other = { again, paint, section, sizes }[process.argv[k + 1]];
  if (k > 0 && other) return other(page);
  if (k > 0) return { cells, strip: await one(page, process.argv[k + 1]) };
  const t0 = Date.now();
  await page.click('.tb.go');
  await page.until(`document.querySelectorAll('.switch').length > 1`, 25000);
  out.created = Date.now() - t0;
  await page.wait(4000);
  out.running = await page.eval(turning);
  await page.eval(press(2));
  await page.wait(200);
  await page.shot('tunnel-slice');
  await page.eval(press(2));
  await page.until(`document.querySelector('.tb.go').textContent === 'Run'`, 26000).catch(() => (out.ended = false));
  await page.wait(500);
  out.ended ??= Date.now() - t0;
  out.still = await page.eval(turning);
  await page.shot('tunnel-end');
  await page.eval(`document.querySelectorAll('.dock .tab')[1].click()`);
  await page.wait(100);
  await page.shot('tunnel-checks');
  out.strip = await page.eval(`document.querySelector('.dock .tabs-end').textContent`);
  await page.eval(`document.querySelectorAll('.dock .tab')[0].click()`);
  await put(page, 'Angle of attack', 3);
  await page.wait(700);
  await page.shot('tunnel-stale');
  out.stale = await page.eval(`document.querySelector('.dock .tabs-end').textContent`);
  return out;
}
