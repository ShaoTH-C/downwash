const outline = `document.querySelector('[data-outline]')?.getAttribute('d')`;

export default async function (page) {
  const out = {};
  for (const [theme, lang, w, h] of [['light', 'zh', 1530, 943], ['dark', 'en', 1280, 720]]) {
    await page.open({ theme, lang, w, h, clear: true });
    await page.click('[data-row="foil:root"] .name');
    await page.until(`!!${outline}`);
    await page.wait(900);
    await page.shot('section');
    const plain = await page.eval(outline);
    await page.click('.sec-switch:nth-child(1)');
    await page.wait(400);
    await page.shot('ghosts');
    for (let i = 0; i < 6; i++) await page.wheel('.sec-view > svg', -240, { fx: 0.1, fy: 0.5 });
    await page.wait(300);
    out.zoomed = (await page.eval(outline)) !== plain;
    await page.shot('zoom');
    const zoomed = await page.eval(outline);
    await page.drag('.sec-view > svg', 120, 60, { fx: 0.5, fy: 0.85 });
    await page.wait(200);
    out.panned = (await page.eval(outline)) !== zoomed;
    await page.shot('pan');
    await page.click('.sec-switch:nth-child(1)');
    await page.open({ clear: true });
    await page.click('[data-row="foil:root"] .name');
    await page.until(`!!${outline}`);
    await page.eval(`(() => { const s = document.querySelector('.inspector select'); s.value = 'blend'; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await page.wait(500);
    const half = await page.eval(outline);
    await page.drag('.inspector .group .field', 80, 0, { hold: true });
    await page.wait(200);
    await page.shot('blend-dragged');
    await page.mouse('mouseReleased', 1300, 300);
    out.blended = (await page.eval(outline)) !== half;
  }
  return out;
}
