const row = (page, id) => page.click(`[data-row="${id}"] .name`);
const tab = (page, i) => page.click(`.dock .tab:nth-child(${i})`);

// waits, but goes on: a picture of what is there tells more than a stopped plan
async function soon(page, expression, ms) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await page.eval(expression)) return true;
    await page.wait(60);
  }
  return false;
}

export async function motion(page, look) {
  const out = {};
  await page.open({ ...look, clear: true });
  console.log('opened');
  await row(page, 'study:s3');
  out.modes = await soon(page, `document.querySelectorAll('.st-modes tbody tr').length > 2`, 9000);
  await page.shot('modes');
  await page.idle();
  await page.wait(300);
  await page.shot('modes-locus');
  if (out.modes) {
    await page.click('.st-modes tbody tr:nth-child(3)');
    await page.wait(400);
    await page.shot('modes-row');
    await tab(page, 2);
    await page.wait(150);
    await page.shot('modes-derivatives');
  }
  await row(page, 'study:s4');
  out.flight = await soon(page, `document.querySelectorAll('.dock .plot path').length > 5`, 9000);
  await page.shot('flight-arriving');
  await page.idle();
  await page.shot('flight');
  if (out.flight) {
    await page.click('.dock .tabs-end .btn');
    await page.wait(1600);
    await page.shot('flight-playing');
  }
  return out;
}

export default (page) => motion(page, { theme: 'light', lang: 'zh', w: 1530, h: 943 });
