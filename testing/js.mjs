// node js.mjs port address-start code   (code "type:words" types them as if with the keyboard, "right:x,y" is a right click, "move:x,y" puts the mouse there,
// "click:x,y,middle,2" is a click of that button, with 2 for Ctrl and 8 for Shift, "drag:x,y,x,y" holds the left one from the first place to the second)
// node js.mjs port   takes [address-start, code] on each line and keeps the connection to the page open
import { createInterface } from 'node:readline';
const [port, only, once] = process.argv.slice(2);
const open = new Map(); // connections, by the start of the address

async function connect(part) {
  const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  const page = list.find(p => p.type == 'page' && p.url.startsWith(part));
  if (!page) return;
  const s = new WebSocket(page.webSocketDebuggerUrl);
  s.onclose = () => { open.delete(part); s.answer?.(); };
  await new Promise(r => s.onopen = s.onerror = r);
  s.onmessage = m => { const d = JSON.parse(m.data); if (d.id == s.last) s.answer(d.result); };
  open.set(part, s);
  return s;
}

async function run(part, code) {
  const s = open.get(part) ?? await connect(part);
  if (!s) return 'no page ' + part;
  const got = new Promise(r => s.answer = r);
  const send = (method, params) => s.send(JSON.stringify({ id: s.last = (s.last ?? 0) + 1, method, params }));
  const [x, y] = /^(right|move):/.test(code) ? code.split(':')[1].split(',').map(Number) : [];
  if (y && code[0] == 'm') send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  else if (y) for (const type of ['mousePressed', 'mouseReleased']) send('Input.dispatchMouseEvent', { type, x, y, button: 'right', clickCount: 1 });
  else if (code.startsWith('click:')) {
    const [x, y, button, modifiers] = code.slice(6).split(',');
    for (const type of ['mousePressed', 'mouseReleased']) send('Input.dispatchMouseEvent', { type, x: +x, y: +y, button, modifiers: +modifiers, clickCount: 1 });
  }
  else if (code.startsWith('drag:')) {
    const [x, y, toX, toY] = code.slice(5).split(',').map(Number);
    send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: toX, y: toY, button: 'left', buttons: 1 });
    send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: toX, y: toY, button: 'left', clickCount: 1 });
  }
  else if (code.startsWith('type:')) send('Input.insertText', { text: code.slice(5) });
  else send('Runtime.evaluate', { expression: code, userGesture: true, awaitPromise: true, returnByValue: true });
  const result = await got;
  return JSON.stringify(result?.result?.value ?? result);
}

if (only !== undefined) {
  const said = await run(only, once);
  console.log(said);
  process.exit(+!!said?.startsWith('no page '));
}
for await (const line of createInterface({ input: process.stdin })) console.log(await run(...JSON.parse(line)).catch(e => 'no page: ' + e.message));
