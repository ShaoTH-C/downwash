// node scripts/shots.mjs scripts/plans/NAME.mjs [--dist DIR] [--out DIR] [--only TEXT] [--no-gpu]
// A plan exports `default async function (page)`. Runs headless Chrome on the built page in dist/ and ends with the page errors.
import { spawn } from 'node:child_process';
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..');
const argv = process.argv.slice(2);
const flag = (name) => {
  const i = argv.indexOf(name);
  return i < 0 ? null : argv[i + 1];
};
const planFile = argv.find((a) => a.endsWith('.mjs'));
if (!planFile) {
  console.error('usage: node scripts/shots.mjs PLAN.mjs [--dist DIR] [--out DIR] [--only TEXT] [--no-gpu]');
  process.exit(2);
}
const out = resolve(flag('--out') ?? join(app, '..', '_scratch', 'shots'));
const only = flag('--only');
const scratch = join(app, '..', '_scratch');
mkdirSync(out, { recursive: true });
mkdirSync(scratch, { recursive: true });

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.json': 'application/json', '.svg': 'image/svg+xml', '.txt': 'text/plain' };
const dist = resolve(flag('--dist') ?? join(app, 'dist'));
const server = http.createServer((req, res) => {
  const path = join(dist, decodeURIComponent(req.url.split('?')[0]).replace(/\/$/, '/index.html'));
  if (!path.startsWith(dist) || !existsSync(path) || !statSync(path).isFile()) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream', 'cache-control': 'no-store' });
  createReadStream(path).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/`;

for (const old of readdirSync(scratch).filter((n) => n.startsWith('chrome-'))) {
  const dir = join(scratch, old);
  try {
    if (Date.now() - statSync(dir).mtimeMs > 180000) rmSync(dir, { recursive: true, force: true });
  } catch {
    // still held by a browser that is being ended
  }
}
const profile = mkdtempSync(join(scratch, 'chrome-'));
const chrome = spawn(process.env.CHROME ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe', [
  '--headless=new', '--disable-extensions', '--no-first-run', '--hide-scrollbars', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  ...(argv.includes('--no-gpu') ? ['--disable-gpu'] : ['--enable-unsafe-webgpu', '--disable-gpu-sandbox']),
  'about:blank',
], { stdio: 'ignore' });

let closed = false;
// Chrome is ended by a process of its own and its profile is left for the next run to remove: waiting for either here has hung the job
function close() {
  if (closed) return;
  closed = true;
  spawn('taskkill', ['/pid', String(chrome.pid), '/t', '/f'], { stdio: 'ignore', detached: true, windowsHide: true }).unref();
}
process.on('exit', close);
process.on('SIGINT', () => process.exit(130));
process.on('uncaughtException', (e) => {
  console.error(e);
  process.exit(1);
});

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function debugPort() {
  for (let i = 0; i < 120; i++) {
    const file = join(profile, 'DevToolsActivePort');
    if (existsSync(file)) {
      const line = readFileSync(file, 'utf8').split('\n')[0].trim();
      if (line) return Number(line);
    }
    await sleep(250);
  }
  throw new Error('chrome opened no debugging port');
}

const port = await debugPort();
const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((ok, bad) => {
  ws.onopen = ok;
  ws.onerror = bad;
});

let nextId = 1;
const pending = new Map();
const waiting = new Map();
const errors = [];
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id) {
    pending.get(m.id)?.(m);
    pending.delete(m.id);
    return;
  }
  if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
  if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') errors.push(m.params.args.map((a) => a.value ?? a.description).join(' '));
  if (m.method === 'Log.entryAdded' && m.params.entry.level === 'error') errors.push(`${m.params.entry.text} ${m.params.entry.url ?? ''}`);
  waiting.get(m.method)?.(m.params);
  waiting.delete(m.method);
};
const send = (method, params = {}) => new Promise((done) => {
  const id = nextId++;
  pending.set(id, (m) => done(m.result ?? m));
  ws.send(JSON.stringify({ id, method, params }));
});
const once = (method) => new Promise((done) => waiting.set(method, done));

await send('Runtime.enable');
await send('Page.enable');
await send('Log.enable');

let look = { theme: 'light', lang: 'en', w: 1530, h: 943 };
let prefsScript = null;
const shots = [];

const page = {
  out,
  base,
  async eval(expression) {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result?.value;
  },
  // opens the page fresh with a theme, a language and a window size; storage is kept unless `clear`
  async open({ theme = look.theme, lang = look.lang, w = look.w, h = look.h, clear = false, query = '', inject = '' } = {}) {
    look = { theme, lang, w, h };
    await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
    if (prefsScript) await send('Page.removeScriptToEvaluateOnNewDocument', { identifier: prefsScript });
    const source = `${clear ? 'localStorage.clear();' : ''}localStorage.setItem('downwash.prefs', JSON.stringify({ ...JSON.parse(localStorage.getItem('downwash.prefs') ?? '{}'), theme: '${theme}', lang: '${lang}' }));${inject}`;
    prefsScript = (await send('Page.addScriptToEvaluateOnNewDocument', { source })).identifier;
    const loaded = once('Page.loadEventFired');
    await send('Page.navigate', { url: base + query });
    await loaded;
    await this.until(`!!document.querySelector('.app')`);
    await this.idle();
  },
  async until(expression, ms = 20000) {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      if (await this.eval(expression)) return true;
      await sleep(100);
    }
    throw new Error(`timed out: ${expression}`);
  },
  // nothing queued or running in the engine, twice in a row
  async idle(ms = 30000) {
    const quiet = `(() => { const s = document.querySelector('.status .grow'); return !!s && (s.textContent === 'Ready' || s.textContent === '\u5c31\u7eea'); })()`;
    const end = Date.now() + ms;
    let calm = 0;
    while (Date.now() < end && calm < 2) {
      calm = (await this.eval(quiet)) ? calm + 1 : 0;
      await sleep(120);
    }
    await this.eval('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))');
  },
  wait: sleep,
  async box(selector) {
    const r = await this.eval(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()`);
    if (!r) throw new Error(`nothing matches ${selector}`);
    return r;
  },
  async mouse(type, x, y, more = {}) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...more });
  },
  async click(selector, { fx = 0.5, fy = 0.5, button = 'left' } = {}) {
    const [x, y, w, h] = await this.box(selector);
    await this.mouse('mouseMoved', x + w * fx, y + h * fy, { buttons: 0 });
    await this.mouse('mousePressed', x + w * fx, y + h * fy, { button, buttons: button === 'right' ? 2 : 1 });
    await this.mouse('mouseReleased', x + w * fx, y + h * fy, { button });
  },
  // an outline row by its id: foil:root, aircraft:glider, surface:wing, body:fuselage, masses:glider, study:s2
  async select(row) {
    await this.click(`[data-row="${row}"] .name`);
    await this.idle();
  },
  // press at a point of the element, move by (dx, dy) in `steps`, release; the mouse stays down if `hold`
  async drag(selector, dx, dy, { fx = 0.5, fy = 0.5, steps = 12, hold = false, pause = 16 } = {}) {
    const [x, y, w, h] = await this.box(selector);
    const x0 = x + w * fx;
    const y0 = y + h * fy;
    await this.mouse('mouseMoved', x0, y0, { buttons: 0 });
    await this.mouse('mousePressed', x0, y0);
    for (let i = 1; i <= steps; i++) {
      await this.mouse('mouseMoved', x0 + (dx * i) / steps, y0 + (dy * i) / steps);
      await sleep(pause);
    }
    if (!hold) await this.mouse('mouseReleased', x0 + dx, y0 + dy);
  },
  async wheel(selector, deltaY, { fx = 0.5, fy = 0.5 } = {}) {
    const [x, y, w, h] = await this.box(selector);
    await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: x + w * fx, y: y + h * fy, deltaX: 0, deltaY });
  },
  async key(key, { ctrl = false, shift = false } = {}) {
    const modifiers = (ctrl ? 2 : 0) | (shift ? 8 : 0);
    const code = key.length === 1 ? `Key${key.toUpperCase()}` : key;
    const vk = key.length === 1 ? key.toUpperCase().charCodeAt(0) : { Enter: 13, Escape: 27, Delete: 46, F2: 113, ArrowUp: 38, ArrowDown: 40, Tab: 9 }[key];
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode: vk, modifiers, text: key === 'Enter' ? '\r' : undefined });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: vk, modifiers });
  },
  async type(text) {
    await send('Input.insertText', { text });
  },
  // a file dropped on the window
  async drop(name, text) {
    await this.eval(`(() => { const dt = new DataTransfer(); dt.items.add(new File([${JSON.stringify(text)}], ${JSON.stringify(name)})); document.querySelector('.app').dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })); })()`);
  },
  async shot(name) {
    const file = `${name}-${look.w}x${look.h}-${look.theme}-${look.lang}.png`;
    if (only && !file.includes(only)) return;
    // on a loaded machine a capture can come back empty
    let png = await send('Page.captureScreenshot', { format: 'png' });
    for (let i = 0; i < 3 && !png.data; i++) {
      await sleep(700);
      png = await send('Page.captureScreenshot', { format: 'png' });
    }
    if (!png.data) throw new Error(`no picture for ${file}`);
    writeFileSync(join(out, file), Buffer.from(png.data, 'base64'));
    shots.push(file);
  },
  errors,
};

const plan = (await import(pathToFileURL(resolve(planFile)).href)).default;
let failed = false;
try {
  const result = await plan(page);
  if (result !== undefined) console.log(JSON.stringify(result, null, 1));
} catch (e) {
  failed = true;
  console.error(e);
}
console.log(`${shots.length} pictures in ${out}`);
if (errors.length) console.log(`page errors:\n${[...new Set(errors)].join('\n')}`);
close();
process.exit(failed || errors.length ? 1 : 0);
