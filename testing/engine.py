"""python engine.py path\\to\\aqualite.exe   A newer page engine (a pretended one): the notice, the restart and what it asks first.
Run it where nobody works: the menus are real ones."""
import http.server, json, os, shutil, sys, tempfile, threading, time, urllib.request
out = tempfile.mkdtemp(prefix='aqualite-engine-')
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
import window
from window import *

FILES = os.path.join(out, 'files')
os.makedirs(FILES)
bad = []


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        if self.path == '/file.bin':  # slow enough to be stopped halfway
            self.send_header('Content-Type', 'application/octet-stream')
            self.send_header('Content-Length', '90000000')
            self.end_headers()
            try:
                while True:
                    self.wfile.write(b'x' * 1000)
                    time.sleep(.1)
            except OSError:
                return
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(f'<title>{self.path}</title><input id=i autofocus>'.encode())

    def log_message(self, *a):
        pass


site = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
AT = f'http://127.0.0.1:{site.server_port}/'


def check(what, ok, seen=''):
    print('ok  ' if ok else 'BAD ', what, '' if ok else seen, flush=True)
    if not ok:
        bad.append(what)


def until(f, secs=15):
    end = time.time() + secs
    while time.time() < end:
        if f():
            return True
        time.sleep(.1)
    return False


def ask(what):
    try:
        return json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json{what}', timeout=2))
    except OSError:
        return {} if what else []


engine = lambda: ask('/version').get('webSocketDebuggerUrl')  # another one for each time the engine starts
pages = lambda: sorted(p['url'][len(AT):] for p in ask('') if p['type'] == 'page' and p['url'].startswith(AT))
notice = lambda: next((c for c in children() if 'newer page engine' in text(c) and u.IsWindowVisible(C.c_void_p(c))), None)
value = lambda page: js(AT + page, 'document.querySelector("#i").value')


def restarted(old, *want):
    ok = until(lambda: engine() not in (None, old) and pages() == sorted(want), 20)
    return ok, pages()


def from_menu():
    """The first row of the main menu is there for as long as a newer engine waits."""
    for msg in (0x201, 0x202):
        click(-22, 58, msg)
    time.sleep(1)
    key(0x28)
    time.sleep(.1)
    key(13)


def command(words):
    edit = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(edit, msg, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, edit)


def close(p):
    for h in windows():
        u.PostMessageW(h, 0x10, 0, 0)
        time.sleep(.5)
        if dialogs():
            answer()  # a download still runs
    return p.wait(20)


def login(page):
    # the page is a blank one for a moment, which keeps no cookies
    assert until(lambda: js(AT + page, 'document.cookie="who=me";document.cookie') == '"who=me"'), 'no cookie'


def fresh(page, *args):
    if os.path.exists(os.path.join(out, 'tabs.txt')):
        os.remove(os.path.join(out, 'tabs.txt'))
    p = start(AT + page) if not args else launch(*args, AT + page)
    assert until(lambda: win() and page in pages()), 'the test copy did not start'
    return p


with open(os.path.join(out, 'settings.txt'), 'w') as f:
    f.write(f'update\t0\nrestore\t1\ndownloads\t{FILES}\n')
p = fresh('one')  # the first start has news of its own to tell
time.sleep(2)
close(p)
os.environ['AQUALITE_NEW_ENGINE'] = '1'
p = None
try:
    # nothing to lose: the button of the notice does it at once
    p = fresh('one')
    check('the notice comes', until(notice), [text(c) for c in children()])
    launch(AT + 'two')
    until(lambda: 'two' in pages())
    launch('--window', AT + 'three')
    until(lambda: len(windows()) == 2 and 'three' in pages())
    old, both = engine(), windows()
    here = next(h for h in both if '/two' in text(h))
    n = next(c for h in both for c in children(h) if 'newer page engine' in text(c))
    t0 = time.time()
    u.SendMessageW(n, 0xF5, 0, 0)
    # a tab in the background loads when it is clicked
    check('a new engine, with the page of each window', *restarted(old, 'two', 'three'))
    print(f'     {time.time() - t0:.1f} s')
    check('without a question', not dialogs())
    check('the same windows', sorted(windows()) == sorted(both) and '/two' in text(here), [text(h) for h in windows()])
    window.at = here
    time.sleep(1)
    check('it is not said again', not notice())
    window.at = None
    # a window that is closed on its own takes its tabs along, so the one with two goes last
    u.PostMessageW(next(h for h in both if h != here), 0x10, 0, 0)
    until(lambda: len(windows()) == 1)
    check('it closes by itself', close(p) == 0)
    with open(os.path.join(out, 'tabs.txt'), encoding='utf8') as f:
        said = f.read()
    check('the tab in the background is kept too', AT + 'one' in said and AT + 'two' in said, said)

    # typed words, a download and a login that lasts as long as its tab
    p = fresh('typed')
    assert until(notice), 'no notice'
    check('the notice goes away', until(lambda: not notice(), 14))
    js(AT + 'typed', 'document.querySelector("#i").focus()')
    js(AT + 'typed', 'type:hello')
    time.sleep(1)
    old = engine()
    from_menu()
    said = answer(False, 6)
    check('typed words: it asks', said and 'typed in 1 tab ' in said and 'download' not in said and 'sign-ins' not in said, said)
    command('New tab with a temporary login')
    time.sleep(1.5)
    go(AT + 'brief')
    login('brief')
    js(AT + 'typed', f'location.href="{AT}file.bin"')
    check('a download runs', until(lambda: os.listdir(FILES)))
    time.sleep(.5)
    from_menu()
    said = answer(False, 6)
    check('it names all three', said and all(w in said for w in ('This stops 1 download.', 'typed in 1 tab ', 'temporary tabs forget their sign-ins')), said)
    time.sleep(1)
    check('"Later" keeps the engine', engine() == old and pages() == ['brief', 'typed'], pages())
    check('"Later" keeps the words', value('typed') == '"hello"', value('typed'))
    check('"Later" keeps the login', js(AT + 'brief', 'document.cookie') == '"who=me"')
    size = lambda: sum(os.stat(e.path).st_size for e in os.scandir(FILES))  # what `e` knows itself is late
    was = size()
    check('"Later" keeps the download', until(lambda: size() > was, 10))

    # a private window is another program on the same engine
    window.kind = 'private '
    hidden = launch('--private', AT + 'hidden')
    assert until(lambda: win() and 'hidden' in pages()), 'no private window'
    window.kind = ''
    from_menu()
    said = answer(True, 6)
    check('it refuses next to a private window', said and 'Close the private windows first' in said, said)
    time.sleep(1)
    check('and nothing was closed', engine() == old and pages() == ['brief', 'hidden', 'typed'], pages())
    window.kind = 'private '
    from_menu()
    said = answer(True, 6)
    check('and the other way round', said and 'Close the normal windows first' in said and engine() == old, said)
    check('the private window closes', close(hidden) == 0)
    window.kind = ''
    time.sleep(1)
    from_menu()
    said = answer(True, 6)
    check('it asks again', said and 'This stops 1 download.' in said, said)
    check('"Restart pages" does it', *restarted(old, 'brief'))
    check('the temporary login is forgotten', js(AT + 'brief', 'document.cookie') == '""', js(AT + 'brief', 'document.cookie'))
    check('it closes by itself', close(p) == 0)

    # private windows alone
    window.kind = 'private '
    p = fresh('secret', '--private')
    login('secret')
    old = engine()
    from_menu()
    said = answer(False, 6)
    check('private: it asks', said and 'Private and temporary tabs forget their sign-ins.' in said, said)
    time.sleep(1)
    check('private: "Later" keeps the login', engine() == old and js(AT + 'secret', 'document.cookie') == '"who=me"')
    from_menu()
    answer(True, 6)
    check('private: "Restart pages" does it', *restarted(old, 'secret'))
    check('private: the login is forgotten', js(AT + 'secret', 'document.cookie') == '""')
    check('private: it closes by itself', close(p) == 0)
finally:
    for k in ('', 'private '):
        window.kind, window.at = k, None
        for h in windows():
            shot(os.path.join(out, f'left {k}.png'), h)
            u.PostMessageW(h, 0x10, 0, 0)
    if p and p.poll() is None:
        try:
            p.wait(8)
        except subprocess.TimeoutExpired:
            p.kill()
if bad:
    sys.exit(f'{len(bad)} went wrong, pictures in {out}')
time.sleep(1)
shutil.rmtree(out, True)
print('all fine')
