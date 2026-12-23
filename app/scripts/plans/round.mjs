// a quick look at every workspace on the real card
export default async function (page) {
  await page.open({ theme: 'light', lang: 'zh', w: 1530, h: 943, clear: true });
  await page.wait(1500);
  await page.shot('open');
  await page.select('surface:wing');
  await page.shot('wing');
  await page.select('foil:root');
  await page.shot('foil');
  await page.select('study:s2');
  await page.shot('polar');
  await page.open({ theme: 'dark', lang: 'en' });
  await page.wait(1200);
  await page.shot('open');
  await page.select('surface:tail');
  await page.shot('tail');
  await page.select('masses:glider');
  await page.shot('masses');
  await page.select('study:s6');
  await page.shot('tunnel');
  return { adapter: await page.eval(`document.querySelector('.status span:last-child').textContent`) };
}
