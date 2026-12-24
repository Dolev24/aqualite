"""python suggest.py path\\to\\aqualite.exe   Types in the address bar while a stand-in for the search engine answers slowly.
Run it on a hidden desktop. Nothing typed here leaves this PC."""
import http.server, json, os, shutil, sys, tempfile, threading, time, urllib.parse
out = os.path.join(tempfile.gettempdir(), 'aqualite-suggest')
shutil.rmtree(out, ignore_errors=True)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
os.environ.setdefault('AQUALITE_PORT', '39471')
asked, wait = [], .2
KNOWN = ['blue whale'] + ['blue whale ' + w for w in ('size', 'facts', 'song', 'weight', 'for sale', 'pictures')]


class Engine(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        words = urllib.parse.parse_qs(self.path.partition('?')[2]).get('q', [''])[0]
        asked.append(words)
        time.sleep(wait)
        said = [w for w in KNOWN if w.startswith(words.lower())]
        body = json.dumps([words, said]).encode()
        self.send_response(200)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Engine)
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ['AQUALITE_SUGGEST'] = f'http://127.0.0.1:{server.server_port}/ac?q='
import window
from window import *

open(os.path.join(D, 'settings.txt'), 'w').write('update\t0\ncopied\t0\nask\t0\n')
failed = []


def check(name, ok, *more):
    print('ok  ' if ok else 'FAIL', name, *more, flush=True)
    failed.extend([] if ok else [name])


def edit():
    return children(name='Edit')[0]


def focus():
    for m in (0x201, 0x202):
        u.PostMessageW(edit(), m, 0, 0x50005)
    time.sleep(.3)


def clear():
    b = C.create_unicode_buffer('')
    u.SendMessageW(edit(), 0xC, 0, C.addressof(b))


def rows():
    """What the list under the address bar says, or nothing while it is hidden."""
    drop = [c for c in children(name='ListBox') if u.GetWindowLongW(C.c_void_p(c), -16) & 0x800000][0]
    if not u.IsWindowVisible(C.c_void_p(drop)):
        return []
    found = []
    for i in range(u.SendMessageW(drop, 0x18B, 0, 0)):
        b = C.create_unicode_buffer(600)
        u.SendMessageW(drop, 0x189, i, C.addressof(b))
        found.append(b.value)
    return found


def engine_rows():
    # the last row is what was typed; the others with these words are the engine's
    return [r for r in rows()[:-1] if 'Search with' in r]


def typing(words, pause=.12):
    """Types like a person. Gives the seconds until the first suggestion, and the share of the time after it without any."""
    clear()
    began, first, seen, empty = time.time(), None, 0, 0
    for c in words:
        u.PostMessageW(edit(), 0x102, ord(c), 0)
        end = time.time() + pause
        while time.time() < end:
            n = len(engine_rows())
            if n and first is None:
                first = time.time() - began
            if first is not None:
                seen, empty = seen + 1, empty + (not n)
            time.sleep(.01)
    return first, empty / seen if seen else 1


def typed(words, pause=.03):
    """Types, and gives what the search engine was asked meanwhile."""
    clear()
    asked.clear()
    for c in words:
        u.PostMessageW(edit(), 0x102, ord(c), 0)
        time.sleep(pause)
    time.sleep(1)
    return list(asked)


p = start()  # its settings are those that 0.5.1 kept for everybody, with the suggestions off
try:
    time.sleep(3)
    focus()
    first, gone = typing('blue whale')
    check('suggestions show while the typing goes on', first is not None, f'first after {first and round(first, 2)} s of 1.2')
    check('they stay from letter to letter', gone < .05, f'gone {gone:.0%} of the time')
    time.sleep(.8)
    check('several of them when the typing stops', len(engine_rows()) >= 4, rows())
    for _ in range(3):  # the first pictures off screen can miss parts
        u.RedrawWindow(C.c_void_p(win()), None, None, 0x185)
        time.sleep(.3)
        shot(os.path.join(out, 'suggest.png'))
    said = typed('blue whale')
    check('fewer questions than letters when typing fast, the last one for all of it', len(said) < 10 and said[-1:] == ['blue whale'], said)
    for words in ('> blue', '@tabs blue', ':w blue', '192.168.1.1/a'):
        said = typed(words)
        check(f'nothing of "{words}" is sent once it is no search', not any(set(':/@.>') & set(w) for w in said), said)

    wait = 1.2  # an answer that comes late
    typed('blue')
    time.sleep(1.5)
    clear()
    for c in 'blue w':
        u.PostMessageW(edit(), 0x102, ord(c), 0)
    time.sleep(.3)
    key(0x28, edit())
    time.sleep(.2)
    before = rows()
    time.sleep(3)
    check('a late answer leaves the list alone once a row is picked', before and rows() == before, before, rows())
    clear()
    for c in 'blue wh':
        u.PostMessageW(edit(), 0x102, ord(c), 0)
    time.sleep(.3)
    key(27, edit())
    time.sleep(.2)
    check('Escape closes the list', not rows())
    time.sleep(3)
    check('a late answer does not open it again', not rows(), rows())
    clear()
    for c in 'localhost':  # words so far, so it is asked, but Enter stays on this PC
        u.PostMessageW(edit(), 0x102, ord(c), 0)
    key(13, edit())
    time.sleep(3)
    check('nor after Enter', not rows(), rows())
finally:
    wait = 0
    stop(p)

open(os.path.join(D, 'settings.txt'), 'a').write('livesearch\t0\n')
p = start()
try:
    time.sleep(3)
    focus()
    said = typed('blue')
    check('nothing is sent when it is turned off', not said and rows(), said, rows())
finally:
    stop(p)
open(os.path.join(D, 'settings.txt'), 'w').write('update\t0\ncopied\t0\n')
window.kind = 'private '
p = start('--private')
try:
    time.sleep(4)
    focus()
    said = typed('blue')
    check('nothing is sent from a private window', not said and rows(), said, rows())
finally:
    stop(p)
print('FAILED: ' + ', '.join(failed) if failed else 'all fine, picture in ' + out)
sys.exit(bool(failed))
