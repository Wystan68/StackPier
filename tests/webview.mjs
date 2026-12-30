// Inspect only the blank-profile WebView2 instance started by windows.ps1 on a CI runner.
import {setTimeout as wait} from 'node:timers/promises';
import {once} from 'node:events';
import assert from 'node:assert/strict';

const port = Number(process.argv[2]);
const timeout = setTimeout(() => { throw Error('WebView2 startup timed out'); }, 24000);
let last = 'No WebView2 page';
for (let i = 0; i < 40; i++) {
  await wait(450);
  const pages = await fetch('http://127.0.0.1:' + port + '/json/list').then(r => r.json()).catch(() => []);
  const page = pages.find(p => p.type === 'page' && p.url === 'https://stackpier.localhost/');
  if (!page) {
    if (pages.length) last = 'Unexpected page ' + pages.map(p => p.url.slice(0, 50)).join(', ');
    continue;
  }
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await once(ws, 'open');
  let sequence = 0;
  async function send(method, params = {}) {
    const id = ++sequence;
    ws.send(JSON.stringify({id, method, params}));
    for (;;) {
      const [event] = await once(ws, 'message');
      const response = JSON.parse(event.data);
      if (response.id !== id) continue;
      if (response.error) throw Error(response.error.message);
      return response.result;
    }
  }
  try {
    const {result, exceptionDetails} = await send('Runtime.evaluate', {expression: `(() => {
      const visible = id => {
        const el = document.getElementById(id);
        return !!el && el.getBoundingClientRect().width > 30 && el.offsetHeight > 10 && el.checkVisibility();
      };
      if (!visible('host') || !visible('connect') || !visible('configure')) return 'Missing connection form';
      // A preference reply from Rust confirms the IPC round trip.
      if (!document.documentElement.style.getPropertyValue('--ui-size')) return 'Waiting for IPC';
      document.getElementById('configure').click();
      return visible('savePrefs') && document.getElementById('settings').open ? 'ready' : 'Settings unavailable';
    })()`});
    if (exceptionDetails) throw Error(exceptionDetails.text);
    last = result.value;
    if (last !== 'ready') continue;
    await wait(350);
    const image = await send('Page.captureScreenshot', {format:'png'});
    assert.ok(Buffer.from(image.data, 'base64').length > 8000, 'WebView2 image appears blank');
    console.log('Connection form, IPC, settings dialog and rendered screenshot verified');
    clearTimeout(timeout);
    break;
  } finally {
    ws.close();
  }
}
assert.equal(last, 'ready');
