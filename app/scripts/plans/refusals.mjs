const row = (page, id) => page.click(`[data-row="${id}"] .name`);

async function put(page, i, value) {
  await page.eval(`document.querySelectorAll('.inspector .field')[${i}].dataset.put = 'x${i}'`);
  await page.click(`[data-put="x${i}"]`, { fx: 0.3 });
  await page.type(String(value));
  await page.key('Enter');
  await page.wait(500);
  await page.idle();
}

const words = `[document.querySelector('.dock').innerText.slice(0, 160), ...[...document.querySelectorAll('[data-row^="study:"]')].map((e) => e.textContent)]`;

async function start(page) {
  await page.open({ theme: 'light', lang: 'zh', w: 1530, h: 943, clear: true });
  return async (name) => {
    await page.shot(name);
    console.log(name, JSON.stringify(await page.eval(words)));
  };
}

export default async function (page) {
  const take = await start(page);
  await row(page, 'study:s3');
  await put(page, 0, 4);
  await take('refused-slow');
  await page.key('z', { ctrl: true });
  await row(page, 'study:s4');
  await put(page, 4, 40);
  await take('refused-doublet');
}

export async function tailless(page) {
  const take = await start(page);
  await row(page, 'surface:tail');
  await page.key('Delete');
  await page.wait(300);
  await row(page, 'study:s3');
  await page.wait(500);
  await page.idle();
  await take('refused-tailless');
  await row(page, 'study:s4');
  await page.idle();
  await take('flight-tailless');
}
