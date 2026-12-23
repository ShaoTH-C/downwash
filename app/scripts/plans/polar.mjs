const row = (id) => `[data-row="${id}"] .name`;
const drawn = `document.querySelectorAll('.dock .plot path').length > 5`;

export default async function (page) {
  for (const [theme, lang] of [['light', 'zh'], ['dark', 'en']]) {
    await page.open({ theme, lang, w: 1530, h: 943, clear: true });
    await page.click(row('study:s2'));
    await page.until(drawn);
    await page.idle();
    await page.shot('polar');
    await page.click('.dock .tab:nth-child(2)');
    await page.wait(200);
    await page.shot('polar-table');
    if (lang === 'en') break;
    await page.click('.dock .tab:nth-child(1)');
    await page.eval(`document.querySelectorAll('.inspector .field')[5].dataset.put = 'air'`);
    await page.drag('[data-put="air"]', 60, 0, { hold: true });
    await page.shot('polar-air-dragged');
    await page.mouse('mouseReleased', 1400, 420);
    await page.click(row('surface:wing'));
    await page.wait(300);
    await page.drag('.inspector .field', 60, 0);
    await page.click(row('study:s2'));
    await page.shot('polar-stale');
    await page.idle();
    await page.shot('polar-after');
  }
  await page.open({ theme: 'light', lang: 'en', w: 1920, h: 1080, clear: true });
  await page.click(row('study:s2'));
  await page.until(drawn);
  await page.idle();
  await page.shot('polar');
}
