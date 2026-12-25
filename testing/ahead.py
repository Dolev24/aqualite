"""python ahead.py path\\to\\aqualite.exe   The head start of the address bar: the engine starts with the first letter, waits on
an empty page, and goes again when nobody comes. Run it on a desktop of its own."""
import http.server, json, os, shutil, sys, tempfile, threading, time, urllib.request

out = tempfile.mkdtemp(prefix='aqualite-ahead-')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
import window as w

asked, bad = [], []


class Pages(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        asked.append(self.path)
        self.send_response(200)
        self.send_header('content-type', 'text/html')
        self.end_headers()
        self.wfile.write(f'<title>Page {self.path[1:]}</title><body>hi'.encode())

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
URL = f'http://127.0.0.1:{server.server_port}/'


def check(name, ok, more=''):
    print('ok  ' if ok else 'BAD ', name, more if not ok else '', flush=True)
    if not ok:
        bad.append(name)


def pages():
    """The addresses of the pages that run, or None without an engine."""
    try:
        with urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json/list', timeout=1) as f:
            return [t['url'] for t in json.load(f) if t['type'] == 'page']
    except OSError:
        return None


def until(f, secs=10):
    end = time.time() + secs
    while time.time() < end:
        if f():
            return True
        time.sleep(.05)
    return bool(f())


def edit():
    return w.children(name='Edit')[0]


def letters(text):
    for c in text:
        w.u.PostMessageW(edit(), 0x102, ord(c), 0)
        time.sleep(.03)


def empty_bar():
    w.u.PostMessageW(edit(), 0xB1, 0, -1)
    w.u.PostMessageW(edit(), 0x102, 8, 0)
    time.sleep(.2)


with open(os.path.join(w.D, 'settings.txt'), 'w') as f:
    f.write('update\t0\nrestore\t0\nhttps\t0\naskclose\t0\nblock\t0\n')
p = w.start()
for m in (0x201, 0x202):
    w.u.PostMessageW(edit(), m, 0, 5 << 16 | 5)
time.sleep(3)
check('nothing runs before a letter', pages() is None, pages())
letters('>mu')
time.sleep(1.5)
check('nor for a command', pages() is None, pages())
empty_bar()
letters('q')
check('one letter starts it, on an empty page', until(lambda: pages() == ['about:blank']), pages())
title = w.text(w.win())
check('nothing of it shows', 'blank' not in title, title)
check('it goes when nobody comes', until(lambda: not pages(), 25), pages())
letters('w')
check('and comes with the next letter', until(lambda: pages() == ['about:blank']), pages())
empty_bar()
check('it goes when the bar is emptied', until(lambda: not pages(), 5), pages())
letters(URL + 'one')
until(lambda: pages() == ['about:blank'])
w.key(13, edit())
check('Enter opens the address on that page', until(lambda: pages() == [URL + 'one'] and asked.count('/one') == 1), (pages(), asked))
check('the title is there', until(lambda: 'Page one' in w.text(w.win())), w.text(w.win()))
length = w.js(URL, 'history.length')
check('there is no way back to the empty page', length == '1', length)
with open(os.path.join(w.D, 'history.txt'), encoding='utf8') as f:
    rows = f.read()
check('only the page is in the history', rows.count('\n') == 1 and URL + 'one' in rows, rows)
check('it closes', w.stop(p) == 0)

# at once, before the engine is there
p = w.start()
for m in (0x201, 0x202):
    w.u.PostMessageW(edit(), m, 0, 5 << 16 | 5)
time.sleep(1)
letters(URL + 'two')
w.key(13, edit())
check('Enter before the engine is up', until(lambda: pages() == [URL + 'two'] and asked.count('/two') == 1), (pages(), asked))
check('it closes', w.stop(p) == 0)
shutil.rmtree(out, True)
print('OK' if not bad else 'WRONG: ' + ', '.join(bad))
sys.exit(bool(bad))
