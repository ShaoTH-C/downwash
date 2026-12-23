// every kind of selection in one look, in two halves so that a job stays under its limit:
// LOOK=dark-en SIZE=1920x1080 PART=2 node scripts/shots.mjs scripts/plans/all.mjs
const PARTS = {
  1: ['aircraft:glider', 'surface:wing', 'surface:fin', 'body:fuselage', 'masses:glider', 'foil:root'],
  2: ['study:s1', 'study:s2', 'study:s3', 'study:s4', 'study:s5', 'study:s6'],
};

export default async function (page) {
  const [theme, lang] = (process.env.LOOK ?? 'light-zh').split('-');
  const [w, h] = (process.env.SIZE ?? '1530x943').split('x').map(Number);
  const t0 = Date.now();
  await page.open({ theme, lang, w, h, clear: true });
  await page.until(`document.querySelector('canvas')?.dataset.rev > 0`, 15000);
  const shown = Date.now() - t0;
  // the studies start with the first frame: give them a moment to show in the status bar
  await page.wait(1200);
  await page.idle(35000);
  const settled = Date.now() - t0;
  for (const row of PARTS[process.env.PART ?? 1]) {
    await page.select(row);
    await page.wait(row.startsWith('study') ? 500 : 200);
    await page.shot(row.replace(':', '-'));
  }
  return { shown, settled, status: await page.eval(`document.querySelector('.status').textContent`) };
}
