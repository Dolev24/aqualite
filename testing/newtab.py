"""python newtab.py path\\to\\aqualite.exe   A bookmark to a page like Gmail, which its service worker has at hand and which wants a
process of its own: it gets our scripts, so it is dark, in a new tab and in one that shows a site that dark mode leaves alone."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

out = tempfile.mkdtemp(prefix='aqualite-newtab-')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none')
import window as w

PAGE = b'<!doctype html><title>Inbox</title><body style="background:#fff">mail<script>navigator.serviceWorker.register("/sw.js",{scope:"/mail/"})</script>'
WORKER = b'''oninstall=e=>e.waitUntil(caches.open('a').then(c=>c.add('/mail/')).then(()=>skipWaiting()));onactivate=e=>e.waitUntil(clients.claim());
onfetch=e=>{if(e.request.mode=='navigate')e.respondWith(caches.match('/mail/'))}'''


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        mail = self.path == '/mail/'
        self.send_response(200)
        self.send_header('Content-Type', 'text/javascript' if self.path == '/sw.js' else 'text/html')
        if mail:
            self.send_header('Cross-Origin-Opener-Policy', 'same-origin')
        self.end_headers()
        self.wfile.write(WORKER if self.path == '/sw.js' else PAGE if mail else b'<title>plain</title>plain')


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
MAIL, PLAIN = f'http://127.0.0.1:{server.server_port}/mail/', f'http://localhost:{server.server_port}/'


def write(name, text):
    with open(os.path.join(out, name), 'w', encoding='utf8') as f:
        f.write(text)


def click(middle=False, x=40, y=92):
    for m, b in ((0x200, 0), (0x207, 16), (0x208, 0)) if middle else ((0x200, 0), (0x201, 1), (0x202, 0)):
        w.u.PostMessageW(w.win(), m, b, y << 16 | x)
        time.sleep(.05)


def mails():
    """How many of the mail pages are dark, and how many there are."""
    with urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json') as f:
        ids = [t['webSocketDebuggerUrl'] for t in json.load(f) if t['type'] == 'page' and t['url'] == MAIL]
    js = '''for (const u of process.argv.slice(1)) { const s = new WebSocket(u); await new Promise(r => s.onopen = r);
        s.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: 'getComputedStyle(document.body).backgroundColor' } }));
        console.log(await new Promise(r => s.onmessage = e => r(JSON.parse(e.data).result.result.value))); s.close() } process.exit()'''
    seen = subprocess.run(['node', '--input-type=module', '-e', js, *ids], capture_output=True, text=True).stdout.split('\n')[:-1]
    return sum('255' not in c for c in seen), len(seen)


bad = 0
for ahead in '01':
    write('settings.txt', f'update\t0\nrestore\t0\nbar\t1\nhttps\t0\ndarken\t1\nahead\t{ahead}\n')
    write('bookmarks.txt', f'{MAIL}\tmail\t0\t\n')
    write('dark.json', json.dumps({'disabledFor': ['localhost']}))
    p = w.start(MAIL)
    time.sleep(3.5)
    for what, first in (('new tabs', None), ('tabs with a site that stays light', PLAIN)):
        for _ in range(6):
            if first:
                w.launch(first)
                time.sleep(1)
            click(middle=not first)
            time.sleep(1)
        dark, all_ = mails()
        want = 7 if first is None else 13
        ok = (dark, all_) == (want, want)
        bad += not ok
        print('ok   ' if ok else 'WRONG', f'bookmark in {what}, loading ahead {"on" if ahead == "1" else "off"}: {dark} of {all_} dark, expected {want}', flush=True)
    p.kill()
    p.wait()
    time.sleep(.5)
server.shutdown()
shutil.rmtree(out, True)
sys.exit(bool(bad))
