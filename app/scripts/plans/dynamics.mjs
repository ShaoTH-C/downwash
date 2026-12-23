// modes and flight with data: docks, the swinging aircraft, the replay
export default async function (page) {
  const [theme, lang] = (process.env.LOOK ?? 'light-zh').split('-');
  await page.open({ theme, lang, w: 1530, h: 943, clear: true });
  await page.until(`document.querySelector('canvas')?.dataset.rev > 0`, 15000);
  await page.idle(25000);
  const out = { marks: await page.eval(`[...document.querySelectorAll('.tree-row')].map((r) => r.textContent).join(' | ')`) };

  await page.select('study:s3');
  await page.wait(600);
  await page.shot('modes');
  const rows = await page.eval(`document.querySelectorAll('.dock tbody tr').length`);
  out.modes = rows;
  for (let i = 0; i < Math.min(rows, 5); i++) {
    await page.click(`.dock tbody tr:nth-child(${i + 1})`);
    await page.wait(900);
    await page.shot(`mode-${i + 1}`);
  }

  await page.select('study:s4');
  await page.wait(600);
  await page.shot('flight');
  out.flight = await page.eval(`document.querySelectorAll('.dock .plot').length`);
  if (out.flight) {
    await page.click('.dock .tabs-end .btn');
    await page.wait(2500);
    await page.shot('flight-playing');
  }
  await page.select('study:s5');
  await page.wait(400);
  await page.shot('motion');
  return out;
}
