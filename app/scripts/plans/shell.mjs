const ROWS = ['foil:root', 'aircraft:glider', 'surface:wing', 'body:fuselage', 'masses:glider', 'study:s1', 'study:s2', 'study:s3', 'study:s4', 'study:s5', 'study:s6'];

export default async function (page) {
  for (const [w, h] of [[1530, 943], [1920, 1080]]) {
    for (const theme of ['light', 'dark']) {
      for (const lang of ['zh', 'en']) {
        await page.open({ theme, lang, w, h, clear: true });
        await page.shot('open');
        if (w !== 1530) continue;
        for (const row of ROWS) {
          await page.select(row);
          await page.shot(row.replace(':', '-'));
        }
      }
    }
  }
}
