// node js.mjs port address-start code   (code "type:words" types them as if with the keyboard, "right:x,y" is a right click, "move:x,y" puts the mouse there)
const [port, part, code] = process.argv.slice(2);
const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = list.find(p => p.type == 'page' && p.url.startsWith(part));
if (!page) { console.log('no page ' + part); process.exit(1); }
const s = new WebSocket(page.webSocketDebuggerUrl);
await new Promise(r => s.onopen = r);
s.onmessage = m => { const d = JSON.parse(m.data); if (d.id == 1) { console.log(JSON.stringify(d.result?.result?.value ?? d.result)); process.exit(); } };
const typed = code.startsWith('type:') && code.slice(5);
const [x, y] = /^(right|move):/.test(code) ? code.split(':')[1].split(',').map(Number) : [];
if (y && code[0] == 'm') s.send(JSON.stringify({ id: 1, method: 'Input.dispatchMouseEvent', params: { type: 'mouseMoved', x, y } }));
else if (y) for (const type of ['mousePressed', 'mouseReleased']) s.send(JSON.stringify({ id: type == 'mousePressed' ? 0 : 1, method: 'Input.dispatchMouseEvent', params: { type, x, y, button: 'right', clickCount: 1 } }));
else s.send(JSON.stringify(typed ? { id: 1, method: 'Input.insertText', params: { text: typed } }
  : { id: 1, method: 'Runtime.evaluate', params: { expression: code, userGesture: true, awaitPromise: true, returnByValue: true } }));
