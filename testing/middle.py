"""python middle.py path\\to\\aqualite.exe   Where a tab goes that was opened with a middle click: always to the far right.
Needs a debug build: links are clicked by a script, and the file AQUALITE_MIDDLE says that it was the middle button.
All parts run at once, each with its own data folder. Name one to run only that."""
import http.server, os, shutil, subprocess, sys, tempfile, threading, time

GROUP = 'group|3|0|7|News'
# name: settings, tabs (the first is in front), what is done, the tabs afterwards ("*" is the one in front)
PARTS = {
    'link': ('', ['a', 'b', 'c'], 'middle', '*a b c new'),
    'two links': ('', ['a', 'b', 'c'], 'middle middle', '*a b c new new'),
    'left click': ('', ['a', 'b', 'c'], 'left', 'a *new b c'),
    'from a group': ('', ['a+', 'b+', 'c'], 'middle', '*a+ b+ c new'),
    'left from a group': ('', ['a+', 'b+', 'c'], 'left', 'a+ *new+ b+ c'),
    'groups by itself': ('autogroup\t1\n', ['a', 'b', 'c'], 'middle', '*a b c new'),
    'goes there': ('jump\t1\n', ['a', 'b', 'c'], 'middle', 'a b c *new'),
    'closed again': ('jump\t1\n', ['a', 'b', 'c'], 'middle close', '*a b c'),
    'bookmark': ('', ['a+', 'b+', 'c'], 'bookmark', '*a+ b+ c mark'),
    'row': ('next\t1\n', ['a', 'b', 'c'], 'row', 'a b c mark'),  # in the list of bookmarks, in a tab next to the first
    'home button': ('next\t1\nhomebutton\t1\nhome\tHERE/home\n', ['a', 'b', 'c'], 'home', 'a b c *home'),
    'reload button': ('', ['a+', 'b+', 'c'], 'reload', 'a+ b+ c *a'),
    'tree': ('side\t1\ntree\t1\n', ['a', 'b', 'c'], 'middle picture', '*a b c new'),
}


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        body = f'<title>{self.path[1:]}</title><a id=l target=_blank rel=opener href=/new>link</a>'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def one(name):
    out = os.path.join(tempfile.gettempdir(), 'aqualite-middle', name.replace(' ', '-'))
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    middle = os.path.join(out, 'middle')
    os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MIDDLE=middle)
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    here = f'http://127.0.0.1:{server.server_port}'
    settings, tabs, todo, want = PARTS[name]
    write = lambda f, s: open(os.path.join(out, f), 'w', encoding='utf8').write(s)
    write('settings.txt', 'update\t0\nrestore\t1\nbar\t1\n' + settings.replace('HERE', here))
    write('bookmarks.txt', f'{here}/mark\tMark\n')
    write('tabs.txt', ''.join(f'{here}/{t[0]}\t{t[0]}\t{int(i == 0)}\t{GROUP if "+" in t else ""}\n' for i, t in enumerate(tabs)))
    import window as w
    p = w.start()
    try:
        for _ in range(60):
            if w.js(here + '/a', 'document.title') == '"a"':
                break
            time.sleep(.25)
        time.sleep(1)
        for step in todo.split():
            if step in ('middle', 'left'):
                if step == 'middle':
                    open(middle, 'w').close()
                w.js(here + '/a', 'l.click()')
            elif step == 'close':
                w.js(here + '/new', 'close()')
            elif step == 'bookmark':
                w.click(40, 96, 0x208)
            elif step == 'reload':
                w.click(94, 58, 0x208)
            elif step == 'home':
                w.click(130, 58, 0x208)
            elif step == 'row':
                row(w)
            elif step == 'picture':
                w.shot(os.path.join(out, 'window.png'))
            time.sleep(1.5)
        w.shot(os.path.join(out, 'end.png'))
    except BaseException:
        p.kill()
        raise
    ended = w.stop(p)
    rows = [r.rstrip('\n').split('\t') for r in open(os.path.join(out, 'tabs.txt'), encoding='utf8')]
    got = ' '.join(('*' if r[2:3] == ['1'] else '') + r[0].rsplit('/', 1)[1] + ('+' if 'group|' in r[-1] else '') for r in rows if r[0].startswith('http'))
    ok = got == want and ended == 0
    print('ok   ' if ok else 'WRONG', name, '' if ok else f'\n      want {want}\n      got  {got}  ended {ended}', flush=True)
    return ok


def row(w):
    """Open the list of all bookmarks and middle-click the one in it."""
    edit = w.children(name='Edit')[0]
    for m in (0x201, 0x202):
        w.u.PostMessageW(edit, m, 0, 0x50005)
    w.u.SendMessageW(edit, 0xB1, 0, -1)
    time.sleep(.3)
    for c in '> Bookmarks':
        w.u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    w.key(13, edit)
    time.sleep(1)
    rows = [c for c in w.children(name='ListBox') if w.u.IsWindowVisible(w.C.c_void_p(c))][0]
    for i in range(w.u.SendMessageW(rows, 0x18B, 0, 0)):
        b, r = w.C.create_unicode_buffer(900), w.W.RECT()
        w.u.SendMessageW(rows, 0x189, i, w.C.addressof(b))
        w.u.SendMessageW(rows, 0x198, i, w.C.addressof(r))
        if b.value.startswith('Mark'):
            w.u.PostMessageW(rows, 0x208, 0, (r.top + r.bottom) // 2 << 16 | (r.left + r.right) // 2)


if len(sys.argv) > 2:
    sys.exit(not one(' '.join(sys.argv[2:])))
all_of_them, wrong = list(PARTS), 0
for n in range(0, len(all_of_them), 5):  # five at a time, not to slow the PC down
    running = [subprocess.Popen([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) for name in all_of_them[n:n + 5]]
    wrong += sum(r.wait() != 0 for r in running)
print('all ok' if not wrong else f'{wrong} wrong')
sys.exit(wrong != 0)
