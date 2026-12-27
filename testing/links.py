"""python links.py path\\to\\aqualite.exe   A link that opens a new tab, while another page of that site is busy: the tab must not wait for it.
Once with that page in a tab of its own, once in a frame of the page that has the link.
And in the dark theme it isn't white while the page waits for its styles."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

out = os.path.join(tempfile.gettempdir(), 'aqualite-links')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
import window as w
from PIL import Image

BUSY = 3  # seconds
LATE = 7  # longer than the page before stays in view
asked = []


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        asked.append(self.path)
        if self.path == '/styles':
            time.sleep(LATE)
        frame = f'<iframe src={there}/busy></iframe>' if self.path == '/frame' else ''
        frame += '<link rel=stylesheet href=/styles>' if self.path == '/late' else ''
        body = f'<title>{self.path[1:]}</title>{frame}<a id=l target=_blank href={there}/new>link</a>'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/css' if self.path == '/styles' else 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('0.0.0.0', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here, there = (f'http://127.0.0.{n}:{server.server_port}' for n in (1, 2))  # two sites


def until(what, secs=15):
    end = time.time() + secs
    while not (got := what()) and time.time() < end:
        time.sleep(.05)
    return got


def pages(part):
    """Of the engine's list, also frames of other sites."""
    return [p for p in json.load(urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json')) if p['url'].startswith(part)]


def one(name, first, tabs):
    open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\nrestore\t1\n')
    open(os.path.join(out, 'tabs.txt'), 'w').write(''.join(f'{u}\tt\t{int(i == 0)}\t\n' for i, u in enumerate(tabs)))
    asked.clear()
    p = w.start()
    try:
        assert until(lambda: '/' + first in asked), 'the first page never came'
        if len(tabs) > 1:  # it starts when it is looked at
            until(lambda: w.js(tabs[0], 'document.readyState') == '"complete"')
            w.click(300, 20)
            until(lambda: '/busy' in asked)
            w.click(60, 20)
            until(lambda: w.js(tabs[0], 'document.visibilityState') == '"visible"')
        assert until(lambda: '/busy' in asked and pages(there + '/busy')), 'no busy page'
        time.sleep(1)
        # not through `js`, which only knows whole pages and waits for the answer
        block(pages(there + '/busy')[0]['webSocketDebuggerUrl'])
        start = time.time()
        w.js(tabs[0], 'l.click()')
        shown = until(lambda: w.js(there + '/new', 'document.readyState+document.visibilityState') == '"completevisible"')
        took = time.time() - start
        ok = shown and took < BUSY - 1 and asked.count('/new') == 1
        print('ok   ' if ok else 'WRONG', f'{name}: there after {took:.1f} s, the other page is busy for {BUSY}; asked for {asked.count("/new")} time(s)', flush=True)
        time.sleep(max(0, BUSY - took))
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and ok


def block(address):
    code = f"const s=new WebSocket('{address}');s.onopen=()=>{{s.send(JSON.stringify({{id:1,method:'Runtime.evaluate',params:{{expression:'const t=Date.now();while(Date.now()-t<{BUSY * 1000});'}}}}));setTimeout(()=>process.exit(),100)}}"
    subprocess.run(['node', '-e', code], check=True)


def colour():
    """Of a page that sets none: the theme's until it is there, then white."""
    open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\nrestore\t1\ntheme\t0\ndarken\t0\n')
    open(os.path.join(out, 'tabs.txt'), 'w').write(f'{here}/links\tt\t1\t\n')
    asked.clear()
    p = w.start()

    def corner():
        w.shot(file := os.path.join(out, 'page.png'))
        with Image.open(file) as im:
            return '%02x%02x%02x' % im.getpixel((im.width - 60, im.height - 60))
    try:
        assert until(lambda: w.js(here + '/links', 'document.readyState') == '"complete"'), 'the first page never came'
        w.js(here + '/links', f"l.href='{there}/late';l.click()")
        assert until(lambda: '/styles' in asked), 'no new page'
        time.sleep(LATE - 1)
        seen = [corner()]
        time.sleep(2)
        seen.append(corner())
    except BaseException:
        p.kill()
        raise
    ok = seen == ['181a1b', 'ffffff']
    print('ok   ' if ok else 'WRONG', f'the colour of a page without one: {seen[0]} before its styles, {seen[1]} after', flush=True)
    return w.stop(p) == 0 and ok


good = [colour(), one('a tab of that site', 'links', [here + '/links', there + '/busy']), one('a frame of that site', 'frame', [here + '/frame'])]
sys.exit(0 if all(good) else 1)
