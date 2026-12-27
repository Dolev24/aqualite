"""python marks.py path\\to\\aqualite.exe [part]   A bookmark dragged from the bar onto the tabs: between them it opens a tab, on the middle of one it
opens there. Needs a debug build (it ignores that the mouse isn't really there) and a desktop of its own. Four parts run at once."""
import concurrent.futures, http.server, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

# name: settings, tabs ("*" the one in front, "+" in a group, "-" in a folded one, "^" pinned, "~" as another login), what is done, the tabs afterwards, more for the program.
# A step is "from>to", or ">" for each place on the way; places are in SPOTS, or x,y.
PARTS = {
    'between': ('', '*a b c', 'mark>228,22', 'a *mark b c'),
    'before the first': ('', '*a b c', 'mark>12,22', '*mark a b c'),
    'empty part': ('', '*a b c', 'mark>900,22', 'a b c *mark'),
    'plus button': ('', '*a b c', 'mark>686,22', 'a b c *mark'),
    'top edge': ('', '*a b c', 'mark>338,1', 'a *mark c'),
    'front tab': ('', '*a b c', 'mark>118,22', '*mark b c'),
    'front tab and back': ('', '*a b c', 'mark>118,22 back:a', '*a b c'),
    'awake tab and back': ('', '*a b c', 'tab:338:b tab:118:a mark>338,22 back:b', 'a *b c'),
    'asleep': ('', '*a b c', 'mark>338,22 never:b', 'a *mark c'),
    'asleep and back': ('', '*a b c', 'mark>338,22 never:b back:b', 'a *b c'),
    'fell asleep and back': ('', '*a b c', 'tab:338:b tab:118:a gone:b mark>338,22 again:b back:b', 'a *b c'),
    'leave page': ('', '*form b c', 'type mark>118,22 stays:form', None),
    'inside a group': ('', '*a+ b+ c', 'mark>282,22', 'a+ *mark+ b+ c'),
    'first in a group': ('', '*a+ b+ c', 'mark>76,22', '*mark+ a+ b+ c'),
    'before the name of a group': ('', '*a+ b+ c', 'mark>16,22', '*mark a+ b+ c'),
    'behind a group': ('', '*a+ b+ c', 'mark>512,22', 'a+ b+ *mark c'),
    'behind a folded group': ('', '*a b- c-', 'mark>700,22', 'a b- c- *mark'),
    'tab of a group': ('', '*a+ b+ c', 'mark>392,22', 'a+ *mark+ c'),
    'between pinned': ('', '*a^ b^ c', 'mark>11,22', 'a^ b^ *mark c'),
    'pinned tab': ('', '*a^ b^ c', 'mark>68,22', 'a^ *mark^ c'),
    'scrolled': ('', ' '.join(f't{i}' for i in range(39)) + ' *t39', 'where mark>12,22', 'scrolled'),
    'at the side': ('side\t1\n', '*a b c', 'mark>100,117', 'a *mark b c'),
    'tab at the side': ('side\t1\n', '*a b c', 'mark>100,135', 'a *mark c'),
    'under the tabs at the side': ('side\t1\n', '*a b c', 'mark>100,600', 'a b c *mark'),
    'only icons at the side': ('side\t1\nsidesmall\t1\n', '*a b c', 'mark>24,135', 'a *mark c'),
    'group at the side': ('side\t1\n', '*a+ b+ c', 'mark>100,153', 'a+ *mark+ b+ c'),
    'another login': ('', '*a b c', 'mark>338,22 never:b', 'a b *mark~ c'),
    'cancelled': ('', '*a b c', 'mark>338,22,esc mark>228,22>600,400 mark>228,22,lost mark>228,22>500,58', '*a b c'),
    'script and folder': ('', '*a b c', 'script>118,22 script>228,22 folder>118,22 folder>228,22', '*a b c'),
    'on the bar': ('', '*a b c', 'mark>script,end', '*a b c'),
    'into a folder': ('', '*a b c', 'mark>folder', '*a b c'),
    'only a click': ('', '*a b c', 'mark>mark', '*mark b c'),
    # links of other programs only go between the tabs
    'a link on a tab': ('', '*a b c', 'link:300,22', 'a *mark b c'),
    'a link in a group': ('', '*a+ b+ c', 'link:76,22', '*mark+ a+ b+ c'),
    'a link on the name of a group': ('', '*a+ b+ c', 'link:16,22', '*mark a+ b+ c'),
    'private': ('', '', 'mark>900,22 mark>900,22 mark>118,22', None),
    'pictures': ('', '*a b c', 'look', '*a b c'),
    'pictures large': ('', '*a b c', 'look', '*a b c', {'AQUALITE_DPI': '144'}),
    'pictures side': ('side\t1\n', '*a+ b+ c', 'look', '*a+ b+ c'),
}
if len(sys.argv) < 3:
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        wrong = sum(pool.map(lambda name: subprocess.call([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) != 0, PARTS))
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
settings, tabs, todo, want, *more = PARTS[name]
more = more[0] if more else {}
out = os.path.join(tempfile.gettempdir(), 'aqualite-marks', name.replace(' ', '-'))
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none', **more)
os.environ.pop('AQUALITE_PORT', None)
import window
from window import *

asked, failed = [], []


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        asked.append(self.path[1:])
        body = f'<title>{self.path[1:]}</title><input id=i><script>if(location.pathname=="/form")onbeforeunload=e=>{{e.preventDefault();return "x"}}</script>'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here = f'http://127.0.0.1:{server.server_port}/'
mark = here.replace('127.0.0.1', 'localhost') if name == 'another login' else here
place = lambda t: 'pin' if '^' in t else f'group|3|{int("-" in t)}|7|News' if '+' in t or '-' in t else ''


def write(f, s):
    with open(os.path.join(out, f), 'w', encoding='utf8') as o:
        o.write(s)


read = lambda f: [l.rstrip('\n').split('\t') for l in open(os.path.join(out, f), encoding='utf8') if l.strip()]
bare = lambda t: t.strip('*+-^~')
write('settings.txt', 'update\t0\nrestore\t1\nbar\t1\n' + settings)
write('bookmarks.txt', f'{mark}mark\tmark\t0\t\njavascript:document.title="ran"\tscript\t0\t\n{here}inside\tinside\t0\tStuff\n')
write('tabs.txt', ''.join(f'{here}{bare(t)}\t{bare(t)}\t{int("*" in t)}\t{place(t)}\n' for t in tabs.split()))
if name == 'another login':
    write('containers.txt', '1\tWork\n')
    write('sites.txt', 'localhost\tin1\n')
S, side = int(more.get('AQUALITE_DPI', 96)) / 96, 'side' in settings
front = lambda: text(win()).split(' - ')[0]


def check(what, ok, *seen):
    print('ok   ' if ok else 'WRONG', f'{name}: {what}', *(seen if not ok else ()), flush=True)
    failed.extend([] if ok else [what])


def until(f, wait=10):
    end = time.time() + wait
    while not f() and time.time() < end:
        time.sleep(.05)
    return f()


def mouse(msg, at, held=1):
    u.SendMessageW(win(), msg, held, int(at[1] * S) << 16 | int(at[0] * S))


# where things are in the bookmarks bar: the widths are those of their words
SPOTS = {'mark': (30, 96), 'script': (110, 96), 'folder': (180, 96)}
if side:
    SPOTS = {k: (x + (48 if 'sidesmall' in settings else 220), 58) for k, (x, _) in SPOTS.items()}


def drag(step, let_go=True):
    start, *way = step.split('>')
    at = SPOTS[start]
    mouse(0x200, at, 0)
    mouse(0x201, at)
    for to in way:
        x, *rest_ = to.split(',')
        goal = SPOTS[x] if x in SPOTS else (int(x), int(rest_.pop(0)))
        if rest_ == ['end']:
            goal = goal[0] + 22, goal[1]  # its second half
        for n in range(1, 6):
            mouse(0x200, tuple(a + (b - a) * n / 5 for a, b in zip(at, goal)))
        at = goal
        rest(3)
        if 'esc' in rest_:
            key(27)
            rest(3)
        if 'lost' in rest_:
            u.SendMessageW(win(), 0x215, 0, 0)
    if let_go:
        mouse(0x202, at, 0)
        rest()


def look():
    """Pictures while a bookmark is held, with its own picture put where it is on the screen."""
    size = W.RECT()
    for what, to in (('between', '100,117') if side else ('between', '228,22'), ('into', '100,135') if side else ('into', '338,22')):
        drag('mark>' + to, False)
        f = os.path.join(out, what + '.png')
        shot(f)
        ghosts = [h for h in dialogs('Static')]
        check(f'{what}: the bookmark hangs on the mouse', len(ghosts) == 1, ghosts)
        u.GetClientRect(C.c_void_p(win()), C.byref(size))
        Image.open(f).crop((0, 0, int(900 * S), int((260 if side else 130) * S))).save(f)
        key(27)
        rest(3)
        mouse(0x202, (600, 400), 0)
        rest(3)


window.kind = 'private ' if name == 'private' else ''
times = 0
p = start('--private' if name == 'private' else None, sleep=1 if 'gone' in todo else None, size=(int(1280 * S), int(860 * S)))
u.SetWindowPos(C.c_void_p(win()), None, 0, 0, int(1280 * S), int(860 * S), 0x414)
try:
    first = next((bare(t) for t in tabs.split() if '*' in t), 'New tab')
    until(lambda: front() == first)
    time.sleep(1)
    rest()
    before = read('bookmarks.txt')
    for step in todo.split():
        what, _, arg = step.partition(':')
        if what == 'look':
            look()
        elif what == 'link':
            spot = W.POINT(*(int(v) for v in arg.split(',')))
            u.ClientToScreen(C.c_void_p(win()), C.byref(spot))
            words = C.create_unicode_buffer(f'{spot.x} {spot.y} 5 drop page\n{here}mark')
            data = (C.c_size_t * 3)(99, C.sizeof(words), C.addressof(words))
            check('it takes the link', u.SendMessageW(win(), 0x4A, 0, C.addressof(data)) > 0)
        elif what == 'type':
            js(here + 'form', 'i.focus();i.value="x"')
        elif what == 'tab':
            x, title = arg.split(':')
            mouse(0x200, (int(x), 22), 0), mouse(0x201, (int(x), 22)), mouse(0x202, (int(x), 22), 0)
            check(f'{title} is in front', until(lambda: front() == title and title in asked), front())
        elif what == 'where':
            mouse(0x200, (25, 22), 0), mouse(0x201, (25, 22)), mouse(0x202, (25, 22), 0)  # the first one that shows
            until(lambda: front() != 't39')
            where = int(front()[1:])
            check('the row is scrolled', where > 0, where)
            want = ' '.join(f't{i}' if i != where else f'*mark t{i}' for i in range(40))
        elif what == 'back':
            until(lambda: front() == 'mark')
            time.sleep(.5)
            rest()
            mouse(0x200, (24, 58), 0), mouse(0x201, (24, 58)), mouse(0x202, (24, 58), 0)
            check(f'Back goes to {arg}', until(lambda: front() == arg), front())
        elif what == 'never':
            until(lambda: front() == 'mark')
            time.sleep(1)
            check(f'{arg} was not loaded', arg not in asked and asked.count('mark') == 1, asked)
        elif what == 'gone':
            pages = lambda: urllib.request.urlopen(f'http://127.0.0.1:{window.PORT}/json').read().decode()
            check(f'{arg} is shut down', until(lambda: here + arg not in pages(), 40) and here + 'a' in pages())
        elif what == 'again':
            until(lambda: front() == 'mark')
            time.sleep(1)
            check(f'{arg} was not loaded again', asked.count(arg) == 1 and asked.count('mark') == 1, asked)
        elif what == 'stays':
            time.sleep(2)
            check('the page can still ask', front() == arg and 'mark' not in asked, front(), asked)
        else:
            drag(step)
            if name == 'private':
                times = times + 1
                check('it opens', until(lambda: front().startswith('mark') and asked.count('mark') == times), front(), asked)
    if want and '*mark' in want:
        check('the page is in front', until(lambda: front() == 'mark' and 'mark' in asked), front(), asked)
    time.sleep(.7)
    rest()
    shot(os.path.join(out, 'end.png'))
    if name == 'on the bar':
        check('the order changed', [r[1] for r in read('bookmarks.txt')] == ['script', 'mark', 'inside'], read('bookmarks.txt'))
    elif name == 'into a folder':
        check('it is in the folder', {r[1]: r[3] for r in read('bookmarks.txt') if len(r) > 3}.get('mark') == 'Stuff', read('bookmarks.txt'))
    else:
        check('the bookmarks are as before', read('bookmarks.txt') == before, read('bookmarks.txt'))
except BaseException:
    p.kill()
    raise
if name == 'leave page':
    p.kill()  # it is still asking
else:
    code = stop(p)
    check('it stops well', code == 0, code)
if want:
    got = ' '.join(('*' if r[2:3] == ['1'] else '') + r[0].rsplit('/', 1)[1] + ('~' if r[-1].startswith('in1|') else '') + ('^' if r[-1].endswith('pin') else '+' if 'group|3|0' in r[-1] else '-' if 'group|3|1' in r[-1] else '')
                   for r in read('tabs.txt') if r[0].startswith('http'))
    check('the tabs', got == want, f'\n      want {want}\n      got  {got}')
sys.exit(bool(failed))
