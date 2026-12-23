const row = (page, id) => page.click(`[data-row="${id}"] .name`);
const tab = (page, i) => page.click(`.dock .tab:nth-child(${i})`);

export default async function (page) {
  for (const [theme, lang, w, h] of [['dark', 'en', 1280, 720], ['light', 'zh', 1530, 943]]) {
    await page.open({ theme, lang, w, h, clear: true });
    await row(page, 'study:s2');
    await page.idle();
    await tab(page, 2);
    await page.wait(200);
    await page.shot('performance');
    await page.click('[data-row="studies"] .add');
    await page.click('.menu-item:nth-child(2)');
    await page.wait(200);
    await page.click('.inspector input[type=checkbox]');
    await row(page, 'study:s2');
    await page.click('[data-compare] .btn');
    await page.click('.menu-item:nth-child(1)');
    await page.idle();
    await page.shot('performance-compare');
    await tab(page, 1);
    await page.wait(200);
    await page.shot('polar-compare');
    await page.eval(`(() => { const s = document.querySelector('.inspector select'); s.value = 'trim'; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await page.wait(600);
    await page.idle();
    await tab(page, 2);
    await page.wait(200);
    await page.shot('performance-trim');
    await row(page, 'foil:root');
    await tab(page, 3);
    await page.click('[data-compare] .btn');
    await page.click('.menu-item:nth-child(1)');
    await page.idle();
    await page.shot('layer-compare');
  }
}
