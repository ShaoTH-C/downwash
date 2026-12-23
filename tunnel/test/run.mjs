// node test/run.mjs [--shot file.png] case[:json] ...
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { stripTypeScriptTypes } from 'node:module';
import path from 'node:path';

process.removeAllListeners('warning');
const root = path.resolve(import.meta.dirname, '..');
const scratch = path.resolve(root, '..', '_scratch');
mkdirSync(scratch, { recursive: true });
const args = process.argv.slice(2);
const shot = args[0] === '--shot' ? args.splice(0, 2)[1] : null;
const cases = args.length ? args : ['vortex', 'mass', 'channel'];
const mime = { '.html': 'text/html', '.ts': 'text/javascript', '.js': 'text/javascript', '.json': 'application/json' };

const server = http.createServer((q, s) => {
  const file = path.join(root, decodeURIComponent(q.url.split('?')[0]));
  try {
    let data = readFileSync(file);
    if (file.endsWith('.ts')) data = stripTypeScriptTypes(data.toString());
    s.writeHead(200, { 'content-type': mime[path.extname(file)] ?? 'application/octet-stream', 'cache-control': 'no-store' });
    s.end(data);
  } catch { s.writeHead(404); s.end(); }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}`;

const profile = mkdtempSync(path.join(scratch, 'chrome-'));
const chrome = spawn(process.env.CHROME ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe', ['--headless=new', '--enable-unsafe-webgpu', '--disable-extensions', '--no-first-run',
  '--disable-background-networking', '--renderer-process-limit=1', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let over = false;
const close = () => {
  if (over) return;
  over = true;
  if (process.platform === 'win32') spawnSync('taskkill', ['/pid', String(chrome.pid), '/t', '/f'], { stdio: 'ignore' });
  else chrome.kill('SIGKILL');
  spawnSync(process.execPath, ['-e', 'setTimeout(() => {}, 700)']);
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }); } catch { console.error(`left behind: ${profile}`); }
};
process.on('exit', close);

async function socket() {
  for (let i = 0; i < 240; i++) {
    try {
      const port = readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0];
      const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
      return target.webSocketDebuggerUrl;
    } catch { await wait(125); }
  }
  throw new Error('chrome did not start');
}
const ws = new WebSocket(await socket());
await new Promise((r) => { ws.onopen = r; });
const open = new Map();
let id = 0, loaded;
const ready = new Promise((r) => { loaded = r; });
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) { open.get(m.id)?.(m); open.delete(m.id); }
  if (m.method === 'Page.loadEventFired') loaded();
  if (m.method === 'Runtime.consoleAPICalled') console.log('  ', ...m.params.args.map((a) => a.value ?? a.description));
};
const send = (method, params = {}) => new Promise((r) => { open.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const evaluate = async (expression) => {
  const { result, error } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (error) throw new Error(error.message);
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  return result.result.value;
};

await send('Runtime.enable'); await send('Page.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1530, height: 943, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: `${base}/test/index.html` });
await ready;
for (let i = 0; i < 80 && !(await evaluate('"run" in globalThis')); i++) await wait(100);
let bad = 0;
for (const c of cases) {
  const cut = c.indexOf(':'), name = cut < 0 ? c : c.slice(0, cut), given = cut < 0 ? '{}' : c.slice(cut + 1), t = performance.now();
  try {
    for (const row of await evaluate(`run(${JSON.stringify(name)}, ${given})`)) {
      if (row.ok === false) bad++;
      console.log(`${row.ok === undefined ? '    ' : row.ok ? 'ok  ' : 'BAD '} ${row.name.padEnd(46)} ${row.value}${row.limit ? `   (${row.limit})` : ''}`);
    }
  } catch (e) { bad++; console.log(`BAD  ${name}: ${e.message}`); }
  if (shot) writeFileSync(shot.replace('.png', `-${cases.indexOf(c)}.png`), Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64'));
  console.log(`     ${name} took ${((performance.now() - t) / 1000).toFixed(1)} s`);
}
await Promise.race([send('Browser.close'), wait(1000)]);
ws.close(); server.close(); close();
process.exit(bad ? 1 : 0);
