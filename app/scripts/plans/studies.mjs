export default async function (page) {
  for (const [theme, lang] of [['light', 'zh'], ['dark', 'en']]) {
    await page.open({ theme, lang, w: 1530, h: 943, clear: true });
    await page.wait(1200);
    for (const [row, name] of [['s2', 'polar'], ['s3', 'modes'], ['s4', 'flight']]) {
      await page.select(`study:${row}`);
      await page.shot(name);
      if (name === 'flight' || !(await page.eval(`!!document.querySelector('.dock .plot')`))) continue;
      await page.click('.dock .tab:nth-child(2)');
      await page.shot(`${name}-2`);
    }
  }
}
