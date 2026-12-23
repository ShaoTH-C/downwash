// the shell end to end: scrub, type, undo, redo, rename, add, delete, language, theme, new, autosave
export default async function (page) {
  const bad = [];
  const want = (name, got, expected) => {
    if (got !== expected) bad.push(`${name}: ${JSON.stringify(got)}, expected ${JSON.stringify(expected)}`);
  };
  const button = async (text) => {
    await page.eval(`(() => { for (const b of document.querySelectorAll('[data-hit]')) b.removeAttribute('data-hit');
      const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === ${JSON.stringify(text)}); if (b) b.dataset.hit = '1'; })()`);
    await page.click('[data-hit]');
  };
  const span = () => page.eval(`document.querySelector('.inspector .field input').value`);
  const names = () => page.eval(`[...document.querySelectorAll('.tree-row .name')].map((e) => e.textContent ?? e.value).join('|')`);

  await page.open({ theme: 'light', lang: 'en', w: 1530, h: 943, clear: true });
  await page.select('surface:wing');
  want('span at first', await span(), '2.000');
  await page.drag('.inspector .field', 60, 0);
  want('span after a drag of 60 px', await span(), '2.300');
  await page.key('z', { ctrl: true });
  want('span after undo', await span(), '2.000');
  await page.key('y', { ctrl: true });
  want('span after redo', await span(), '2.300');
  await page.click('.inspector .field');
  await page.type('2.4');
  await page.key('Enter');
  want('span typed', await span(), '2.400');
  await page.wait(500);
  await page.wheel('.inspector .field', -100);
  await page.wait(60);
  want('span after one wheel step', await span(), '2.405');
  await page.wait(500);

  await page.click('[data-row="surface:fin"] .name');
  await page.key('F2');
  await page.type('Vertical tail');
  await page.key('Enter');
  want('renamed', (await names()).includes('Vertical tail'), true);
  await page.key('z', { ctrl: true });
  want('rename undone', (await names()).includes('|Fin|'), true);

  await page.click('[data-row="sections"] .add');
  await button('NACA');
  want('section added', (await names()).includes('NACA 0012'), true);
  await page.click('.tree-row.on .name');
  await page.key('Delete');
  want('section deleted', (await names()).includes('NACA 0012'), false);

  await page.click('[data-row="studies"] .add');
  await button('Polar');
  want('a new study is in the outline and selected', await page.eval(`document.querySelector('.tree-row.on .name')?.textContent`), 'Polar');
  await page.until(`document.querySelectorAll('.dock .plot').length > 2`, 30000);
  want('the new study computed by itself', await page.eval(`document.querySelectorAll('.dock .plot').length > 2`), true);
  await page.key('z', { ctrl: true });
  want('the new study is gone after undo', (await names()).includes('|Polar'), false);

  await button('\u4e2d\u6587');
  want('chinese', await page.eval(`document.querySelector('[data-row="sections"] .name').textContent`), '\u7ffc\u578b');
  await button('\u6df1\u8272');
  want('dark', await page.eval(`document.documentElement.dataset.theme`), 'dark');
  await page.shot('smoke');
  await button('English');
  await button('Light');

  await button('New');
  want('empty after New', await page.eval(`document.querySelectorAll('.tree-row').length`), 3);
  await page.shot('empty');
  await page.key('z', { ctrl: true });
  want('glider back after undo', (await names()).includes('Glider'), true);

  await page.wait(700);
  await page.open({});
  await page.select('surface:wing');
  want('span after reload', await span(), '2.405');

  const other = { format: 'downwash', version: 1, name: 'Dropped', foils: [{ id: 'f', name: 'Flat', base: { kind: 'naca', code: '0006' }, edits: [] }], aircraft: [], studies: [] };
  await page.drop('dropped.dwn', JSON.stringify(other));
  await page.wait(300);
  want('a dropped project opens', await names(), 'Sections|Flat|Aircraft|Studies');
  await page.drop('broken.dwn', '{"format": "xflr5"}');
  await page.wait(300);
  want('a file that is no project says so', await page.eval(`document.querySelector('.status .error')?.textContent`), 'broken.dwn: not a Downwash project');
  await page.key('z', { ctrl: true });
  want('undo brings the project before the drop back', (await names()).includes('Glider'), true);

  await page.open({ lang: 'zh', clear: true });
  const zh = await names();
  want('wing and study named in Chinese', zh.includes('|\u673a\u7ffc|') && zh.includes('\u5e73\u98de\u6781\u66f2\u7ebf'), true);
  await page.shot('start');
  await button('English');
  want('an untouched start document follows the language', (await names()).includes('|Wing|'), true);

  if (bad.length) throw new Error(bad.join('\n'));
  return 'ok';
}
