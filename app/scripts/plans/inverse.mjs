const row = (page, id) => page.click(`[data-row="${id}"] .name`);
const path = `document.querySelector('.sec-pressure path[stroke-dasharray="5 3"]').getAttribute('d')`;
const undo = `[...document.querySelectorAll('button')].find((b) => /撤销|Undo/.test(b.textContent)).disabled`;

export default async function (page) {
  await page.open({ theme: 'light', lang: 'zh', w: 1530, h: 943, clear: true });
  await row(page, 'foil:root');
  await page.click('.dock .tab:nth-child(2)');
  await page.wait(300);
  await page.click('[data-inverse] .btn');
  await page.idle();
  await page.shot('inverse-before');
  const before = await page.eval(path);
  const [x, y] = await page.eval(`(() => {
    const box = document.querySelector('.sec-pressure svg').getBoundingClientRect();
    const all = ${path}.slice(1).split(/[ML]/).map((p) => p.split(' ').map(Number));
    const p = all[Math.round(all.length * 0.22)];
    return [box.left + p[0], box.top + p[1]];
  })()`);
  await page.mouse('mouseMoved', x, y, { buttons: 0 });
  await page.mouse('mousePressed', x, y);
  for (let i = 1; i <= 15; i++) {
    await page.mouse('mouseMoved', x, y - 2 * i);
    await page.wait(40);
  }
  await page.wait(500);
  await page.shot('inverse-held');
  await page.mouse('mouseReleased', x, y - 30);
  await page.wait(500);
  await page.idle();
  await page.shot('inverse-after');
  const out = { moved: (await page.eval(path)) !== before };
  await page.key('z', { ctrl: true });
  await page.wait(500);
  await page.idle();
  out.back = (await page.eval(path)) === before;
  out.oneStep = await page.eval(undo);
  return out;
}
