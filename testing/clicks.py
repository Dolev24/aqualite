"""python clicks.py path\\to\\aqualite.exe   Which clicks on a link leave the user where they are: with the middle button or Ctrl, and all
of them with the setting "Always open links in background tabs". Real clicks on a page of our own, also when that page is busy and
right after a middle click. Needs a debug build: the file AQUALITE_MIDDLE stands for Windows remembering a middle click
from before, anywhere. Everything at once, on a desktop of its own, about 40 s."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

only = sys.argv[2] if len(sys.argv) > 2 else ''
out = os.path.join(tempfile.gettempdir(), 'aqualite-clicks-' + only)
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
middle = os.path.join(out, 'middle')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MIDDLE=middle)
import window as w

BUSY = 'const z=Date.now();while(Date.now()-z<400);'
HOW = {'link': '<a target=_blank href=/new>', 'noopener': '<a target=_blank rel="noopener noreferrer" href=/new>',
       'window.open': '<a onclick="window.open(\'/new\')">', 'window.open that is late': '<a onclick="setTimeout(()=>window.open(\'/new\'),300)">',
       'window.open on press': '<a onmousedown="window.open(\'/new\')">', 'busy page': f'<a target=_blank href=/new onmousedown="{BUSY}" onclick="{BUSY}">',
       'busy window.open': f'<a onclick="{BUSY}window.open(\'/new\')">'}
FRAME = '<style>body{margin:0}a{display:block;width:100px;height:30px;background:#acf}</style><a target=_blank href=/new>f</a>'
CLICKS = {'left': ('left', 0), 'middle': ('middle', 0), 'Ctrl': ('left', 2), 'Ctrl+Shift': ('left', 10)}


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        body = '<title>new</title>new'
        if self.path == '/frame':
            body = FRAME
        elif self.path == '/links':
            body = '<!doctype html><title>links</title><style>body{margin:0}a,iframe{position:absolute;left:0;width:200px;height:30px;border:0;background:#fca}</style>'
            body += ''.join(a.replace('<a ', f'<a style="top:{i * 40}px" ') + 'x</a>' for i, a in enumerate(HOW.values()))
            body += f'<iframe src=http://127.0.0.2:{self.server.server_port}/frame style="top:{len(HOW) * 40}px"></iframe>'
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body.encode())


server = http.server.ThreadingHTTPServer(('0.0.0.0', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here = f'http://127.0.0.1:{server.server_port}'
page, good = here + '/links', []


def new():
    return [t for t in json.load(urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json')) if t['type'] == 'page' and t['url'].endswith('/new')]


def until(what, secs=6):
    end = time.time() + secs
    while not (got := what()) and time.time() < end:
        time.sleep(.05)
    return got


def opens(name, row, click, front, after=''):
    """Whether the tab that it opens is the one in front."""
    button, keys = CLICKS[click]
    w.js(page, f'click:50,{row * 40 + 15},{button},{keys}')
    came = until(new)
    time.sleep(.3)
    windows = len(w.windows())
    seen = w.js(page, 'document.visibilityState')
    ok = bool(came) and windows == 1 and seen == ('"hidden"' if front else '"visible"')
    print('ok   ' if ok else 'WRONG', f'{only}: {click} on {name}{after}: in {"front" if front else "the background"}', '' if ok else (len(came), windows, seen), flush=True)
    good.append(ok)
    for t in new():
        urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json/close/{t["id"]}').read()
    until(lambda: not new() and w.js(page, 'document.visibilityState') == '"visible"')


def run(behind, private=False, jump=0):
    open(os.path.join(out, 'settings.txt'), 'w').write(f'update\t0\nbehind\t{behind}\njump\t{jump}\n')
    if private:
        w.kind = 'private '
        p = w.launch('--private', page)
    else:
        p = w.start(page)
    try:
        assert until(lambda: w.js(page, 'document.readyState') == '"complete"', 30), 'the page never came'
        time.sleep(1)
        names = [*HOW, 'a link in a frame of another site']
        for row, name in enumerate(names):
            for click in CLICKS:
                if click == 'middle' and 'window.open' in name and 'press' not in name:
                    continue  # that is no "click" for a page
                front = {'left': not behind, 'Ctrl+Shift': bool(behind) or bool(jump)}.get(click, bool(jump) and not behind)
                opens(name, row, click, front)
        w.js(page, f'click:600,500,middle,0')  # on nothing
        opens('link', 0, 'left', not behind, ' after a middle click on nothing')
        open(middle, 'w').close()
        opens('link', 0, 'left', not behind, ' while Windows remembers a middle click')
        opens('window.open', 2, 'left', not behind, ' while Windows remembers a middle click')
        # a small window that asks for its size stays one
        w.js(page, "window.s=open('/new','s','width=400,height=300')")
        until(lambda: len(w.windows()) > 1)
        ok = len(w.windows()) == 2
        print('ok   ' if ok else 'WRONG', f'{only}: a window with a size of its own', flush=True)
        good.append(ok)
        w.js(page, 's.close()')
        time.sleep(.5)
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and all(good)


parts = {'off': lambda: run(0), 'on': lambda: run(1), 'on, private': lambda: run(1, True), 'both settings': lambda: run(1, jump=1), 'jump': lambda: run(0, jump=1)}
if only:
    sys.exit(0 if parts[only]() else 1)
runs = [subprocess.Popen([sys.executable, '-X', 'utf8', *sys.argv[:2], name], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf8') for name in parts]
print(''.join(r.communicate()[0] for r in runs) + ('WRONG' if any(r.returncode for r in runs) else 'ok'))
sys.exit(any(r.returncode for r in runs))
