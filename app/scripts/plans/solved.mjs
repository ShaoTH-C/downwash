const row = (page, id) => page.click(`[data-row="${id}"] .name`);
const tab = (page, i) => page.click(`.dock .tab:nth-child(${i})`);
const marks = `document.querySelectorAll('.dock .plot circle').length`;

// waits, but goes on: a picture of what is there tells more than a stopped plan
async function soon(page, expression, ms) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await page.eval(expression)) return true;
    await page.wait(60);
  }
  return false;
}

export async function solved(page, look) {
  const out = {};
  const t0 = Date.now();
  await page.open({ ...look, clear: true });
  await row(page, 'foil:root');
  out.first = await soon(page, `${marks} > 12`, 8000);
  await page.shot('polar-arriving');
  await page.idle();
  out.polars = Date.now() - t0;
  await page.shot('polar-solved');
  await tab(page, 2);
  await page.wait(200);
  await page.idle();
  await page.shot('pressure');
  await tab(page, 3);
  await page.wait(300);
  await page.shot('layer');
  await tab(page, 1);
  await row(page, 'study:s1');
  await page.wait(300);
  await page.shot('section-study');

  await row(page, 'study:s2');
  await page.idle();
  await page.shot('polar-on-solved');
  out.all = Date.now() - t0;
  out.words = await page.eval(`[...document.querySelectorAll('[data-row^="study:"]')].map((e) => e.textContent)`);
  return out;
}

export default (page) => solved(page, { theme: 'light', lang: 'zh', w: 1530, h: 943 });
