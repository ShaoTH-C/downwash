import { readFileSync } from 'node:fs';

const all = JSON.parse(readFileSync(new URL('../../public/foils/all.json', import.meta.url), 'utf8'));
const flat = all.find((f) => f.id === 'e387').points;
const points = Array.from({ length: flat.length / 2 }, (_, i) => [flat[2 * i] / 1e5, flat[2 * i + 1] / 1e5]);
const nose = points.findIndex((p, i) => i > 0 && i + 1 < points.length && points[i + 1][0] > p[0]);
const rows = (list, k = 1) => list.map(([x, y]) => `  ${(x * k).toFixed(5)}  ${(y * k).toFixed(5)}`);
const selig = ['E387 Selig', ...rows(points)].join('\n');
const upper = points.slice(0, nose + 1).reverse();
const lower = points.slice(nose);
const lednicer = ['E387 Lednicer', `  ${upper.length}.  ${lower.length}.`, '', ...rows(upper, 100), '', ...rows(lower, 100)].join('\r\n');

const state = `JSON.stringify([document.querySelector('[data-outline]')?.getAttribute('d'), document.querySelectorAll('[data-row^="foil:"]').length])`;
const status = `document.querySelector('.status .grow').textContent`;

export async function walk(page, theme, lang) {
  const out = {};
  await page.open({ theme, lang, w: 1530, h: 943, clear: true });
  await page.select('foil:root');
  const start = await page.eval(state);
  const step = async (name, act, undos = 1) => {
    await act();
    await page.wait(700);
    await page.shot(name);
    for (let i = 0; i < undos; i++) await page.key('z', { ctrl: true });
    await page.click('[data-row="foil:root"]');
    await page.wait(200);
    out[`${name} undone`] = (await page.eval(state)) === start;
  };

  await step('library-added', async () => {
    await page.click('[data-row="sections"] .add');
    await page.click('.menu-item:nth-child(3)');
    await page.until(`document.querySelectorAll('.lib-list tbody tr').length > 0`);
    await page.type('e387');
    await page.until(`!!document.querySelector('.lib-view path')`);
    await page.shot('library');
    await page.click('.dialog footer .primary');
  });
  await step('selig', async () => {
    await page.drop('e387.dat', selig);
    await page.wait(400);
    out.selig = await page.eval(status);
  });
  await step('lednicer', async () => {
    await page.drop('e387-lednicer.dat', lednicer);
    await page.wait(400);
    out.lednicer = await page.eval(status);
  });
  await step('paste', () => page.eval(`(() => { const d = new DataTransfer(); d.setData('text/plain', ${JSON.stringify(selig)}); document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })); })()`));
  await step('spline', async () => {
    await page.click('.group > header > .btn');
    await page.until(`!!document.querySelector('[data-handle="upper3"]')`);
    await page.drag('[data-handle="upper3"]', 20, -30);
  }, 2);
  await step('flap', async () => {
    await page.click('[data-add] .btn');
    await page.click('.menu-item:nth-child(7)');
    await page.until(`!!document.querySelector('[data-handle="flap"]')`);
    await page.drag('[data-handle="flap"]', 0, 40);
  }, 2);
  await page.click('[data-compare] .btn');
  await page.click('.menu-item:nth-child(1)');
  await page.click('[data-compare] .btn');
  await page.click('.menu-item:nth-child(2)');
  await page.wait(900);
  await page.shot('compare');
  await page.click('[data-compare] .btn');
  await page.click('.menu-item:nth-child(1)');
  await page.click('[data-compare] .btn');
  await page.click('.menu-item:nth-child(2)');
  await page.click('[data-row="study:s1"]');
  await page.wait(700);
  await page.shot('study');
  return out;
}

export default async (page) => ({ zh: await walk(page, 'light', 'zh'), en: await walk(page, 'dark', 'en') });
