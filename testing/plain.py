"""python plain.py path\\to\\aqualite.exe [word]   A tab that opens for an address is in front at once, as in Brave: with its address and a plain area in
the colour of the window until the website draws. Never white in a dark theme, never the page before, never a piece of the home page.
Films the lower half of the page area with a server that takes its time. On a desktop of its own. `word`: only this part, such as links-0-light."""
import http.server, json, os, re, shutil, subprocess, sys, tempfile, threading, time, urllib.request

only = sys.argv[2] if len(sys.argv) > 2 else ''
out = os.path.join(tempfile.gettempdir(), 'aqualite-plain-' + (only or 'all') + os.environ.get('TAG', ''))
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none', AQUALITE_MIDDLE=os.path.join(out, 'middle'))
import window as w
from PIL import Image

BAR = {0: '#1d1e22', 7: '#ffffff'}  # the toolbar, by theme
name = w.C.create_unicode_buffer(40)
w.u.GetUserObjectInformationW(w.C.c_void_p(w.u.GetThreadDesktop(w.C.windll.kernel32.GetCurrentThreadId())), 2, name, 80, None)
# off the screen a film shows white now and then that nobody would see
LEFT = -5000 if name.value == 'Default' else 100
SOON = 100  # milliseconds from the click to the new tab. Brave takes 30 to 55
OLD, NEW = {'light': '#ffe0a0', 'dark': '#402060'}, {'light': '#a0ffc0', 'dark': '#104030'}
asked = []
# so that it doesn't tell that it is new
VERSION = os.environ.get('VERSION') or re.search(r'^version = "(.+)"', open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'Cargo.toml')).read(), re.M)[1]


class Pages(http.server.BaseHTTPRequestHandler):
    """/old-light, and /new-dark-3: there after 3 seconds."""
    def log_message(self, *_):
        pass

    def do_GET(self):
        asked.append(self.path)
        if self.path in ('/nothing', '/login', '/file'):
            self.send_response({'/nothing': 204, '/login': 401, '/file': 200}[self.path])
            for name, value in {'/login': {'WWW-Authenticate': 'Basic realm=test'}, '/file': {'Content-Disposition': 'attachment; filename=a.bin'}}.get(self.path, {}).items():
                self.send_header(name, value)
            self.send_header('Content-Length', '3' if self.path == '/file' else '0')
            self.end_headers()
            if self.path == '/file':
                time.sleep(1.5)
                self.wfile.write(b'abc')
            return
        if self.path == '/none':
            self.path = '/none-none'
        kind, look, late = (self.path[1:].split('-') + ['', '0'])[:3]
        time.sleep(float(late or 0))
        paint = (NEW if kind == 'new' else OLD).get(look, '#fff')
        body = f'''<!doctype html><title>{kind}</title><meta name=color-scheme content="{look}"><style>html{{background:{paint}}}
#c{{position:fixed;inset:0;width:100%;height:100%}}#l{{position:relative;opacity:.01}}</style><canvas id=c width=1 height=1></canvas>
<script>window.got=[];for(const e of ['mousedown','keydown'])addEventListener(e,()=>got.push(e));const x=c.getContext('2d');x.fillStyle='{paint}';x.fillRect(0,0,1,1)</script><a id=l target=_blank href={there}/new-light>.</a>'''.encode()  # dark mode leaves a canvas alone
        if kind == 'hop':
            body = b"<!doctype html><script>location='/new-dark-1'</script>"
        if kind == 'bare':
            body = f'<!doctype html><style>html{{background:{NEW[look]}}}</style>'.encode()
        if kind == 'none':
            body = b'<!doctype html><title>none</title>.'
        try:
            self.send_response(200)
            self.send_header('Content-Type', 'text/html')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except OSError:
            pass


server = http.server.ThreadingHTTPServer(('0.0.0.0', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here, there = (f'http://127.0.0.{n}:{server.server_port}' for n in (1, 2))  # two sites


def until(what, secs=15):
    end = time.time() + secs
    while not (got := what()) and time.time() < end:
        time.sleep(.05)
    return got


def film(do, last, secs):
    """What the page area looks like from `do` on, as [colour or 'mixed', since when, how long, address bar, whether that has the keyboard], until `last`
    has been there for a while. In milliseconds from the click, which `do` may give the time of. With 'mixed' there is a picture."""
    f, seen, start, clicked = w.Film(w.win(), page=True), [], time.time(), []
    edit, info = w.children(name='Edit')[0], (w.C.c_uint64 * 9)(72)
    t = threading.Timer(.1, lambda: clicked.append((time.time(), do())))
    t.start()
    while (now := time.time() - start) < secs:
        every = f.frame()
        spots = [every[(y * f.w + x) * 4:(y * f.w + x) * 4 + 3] for y in range(f.t // 2, f.t - 20, 14) for x in range(20, f.w - 20, 25)]
        most = max(set(spots), key=spots.count)
        c = '#' + most[::-1].hex() if spots.count(most) > len(spots) * .995 else 'mixed'
        w.u.GetGUIThreadInfo(w.u.GetWindowThreadProcessId(w.C.c_void_p(w.win()), None), w.C.byref(info))
        # the box of the address bar: white in a dark theme is wrong as well
        row = [every[(58 * f.w + x) * 4:(58 * f.w + x) * 4 + 3] for x in range(500, 800, 7)]
        white = row.count(b'\xff\xff\xff') > 25 and every[(35 * f.w + 640) * 4:(35 * f.w + 640) * 4 + 3] != b'\xff\xff\xff'
        what = [c, w.text(edit).replace(there, '') + white * ' WHITE BOX', info[2] == edit]
        if not seen or [seen[-1][0], *seen[-1][3:]] != what:
            seen.append([c, now, 0, *what[1:]])
            if c == 'mixed':
                Image.frombuffer('RGB', (f.w, f.t), every, 'raw', 'BGRX', 0, 1).save(os.path.join(out, f'mixed-{len(os.listdir(out))}.png'))
        seen[-1][2] = time.time() - start - seen[-1][1]
        if c == last and seen[-1][2] > .4:
            break
    t.join()
    f.end()
    at, said = clicked[0]
    at = (float(said) / 1000 if said and str(said).replace('.', '').isdigit() else at) - start
    return [[c, round((a - at) * 1000), round(long * 1000), *more] for c, a, long, *more in seen]


def close(page):
    w.js(page, 'window.close()')
    until(lambda: w.js(page, '1').startswith('"no page') or w.js(page, '1').startswith('no page'), 5)


def says(name, ok, more=''):
    print('ok   ' if ok else 'WRONG', name + (f': {more}' if more != '' else ''), flush=True)
    return bool(ok)


def tell(name, seen, last, theme=0, soon=True, address=None):
    """Good when what was there before goes at once and for good, and only the plain area comes before the website."""
    first = seen[0][0]
    after = [x for x in seen if x[1] > -10 and x[0] != first] if first != last else seen[1:]
    colours = {x[0] for x in seen[seen.index(after[0]):]} if after else {None}
    # what the engine gives a page that says it is dark, and dark mode one that it darkens
    ok = colours <= {BAR[theme], last, '#181a1b' if 'darkened' in name else last, '#121212' if last == NEW['dark'] else last} and seen[-1][0] == last
    ok = ok and not (theme == 0 and any('WHITE BOX' in x[3] for x in after))
    ok = ok and (not soon or after[0][1] <= SOON)
    if address:  # above the plain area, and nobody is asked to type one
        ok = ok and all(x[3] == address and not x[4] for x in after if x[0] == BAR[theme] and x[2] > 60)
    return says(name, ok, ', '.join(f'{c} at {at} ms for {long}' + (f' "{bar}"' if address else '') + (' (typing)' if typing else '') for c, at, long, bar, typing in seen))


def start(darken, first, theme=0, more='', arg=None):
    """`first`: the tab that is there, or None for a new one."""
    open(os.path.join(out, 'settings.txt'), 'w').write(f'update\t0\nrestore\t1\ntheme\t{theme}\ndarken\t{darken}\nseen\t{VERSION}\n{more}')
    open(os.path.join(out, 'tabs.txt'), 'w').write(f'{here}{first}\tt\t1\t\n' if first else '')
    p = w.start(arg)
    w.u.SetWindowPos(w.C.c_void_p(w.win()), None, LEFT, 100, 1280, 860, 0x14)
    if first:
        assert until(lambda: w.js(here + first, 'document.readyState') == '"complete"'), 'the first page never came'
    time.sleep(1.5)
    return p


NOW = '(()=>{const z=Date.now();%s;return z})()'


def link(page, to, how='l.click()'):
    return lambda: w.js(page, NOW % f"l.href='{to}';{how}")


def after_home(first, theme=0, darken=0, more=''):
    """A page in a window that had the home page before: what is left of that below the page must not come up."""
    p = start(darken, None, theme, more)
    w.go(here + first)
    assert until(lambda: w.js(here + first, 'document.readyState') == '"complete"'), 'the first page never came'
    time.sleep(1)
    return p


def odd(what, darken=0):
    def run():
        p = after_home('/old-light', 0, darken)
        good = []
        try:
            what(here + '/old-light', good)
        except BaseException:
            p.kill()
            raise
        return w.stop(p) == 0 and all(good)
    return run


def links(theme, darken, old):
    """Links that take their time."""
    p, good, page = after_home('/old-' + old, theme, darken), [], f'{here}/old-{old}'
    try:
        for look in ('light', 'dark'):
            for late in ('0', '0.3', '3'):
                to = f'/new-{look}-{late}'
                good.append(tell(f'theme {theme}, {"darkened" if darken else "as it is"}, {old} to {look}, {late} s', film(link(page, there + to), NEW[look], float(late) + 3), NEW[look], theme, address=to))
                close(there + to)
                time.sleep(.3)
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and all(good)


def private():
    w.kind = 'private '
    open(os.path.join(out, 'settings.txt'), 'w').write(f'update\t0\ntheme\t0\nseen\t{VERSION}\n')
    p = w.launch('--private', here + '/old-light')
    try:
        assert until(lambda: w.win() and w.js(here + '/old-light', 'document.readyState') == '"complete"'), 'no private window'
        w.u.SetWindowPos(w.C.c_void_p(w.win()), None, LEFT, 100, 1280, 860, 0x14)
        time.sleep(1.5)
        good = tell('a private window', film(link(here + '/old-light', there + '/new-dark-1'), NEW['dark'], 4), NEW['dark'], address='/new-dark-1')
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and good


def mouse(x, y, down=0x201, held=1):
    for m, b in ((0x200, 0), (down, held), (down + 1, 0)):
        w.u.PostMessageW(w.win(), m, b, y << 16 | x)


def command(words):
    """Choose it in the address bar."""
    edit = w.children(name='Edit')[0]
    for m in (0x201, 0x202):
        w.u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.2)
    w.u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + words:
        w.u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.6)
    return lambda: w.key(13, edit)


def opened(page, good):
    """All that a page can do to open a tab."""
    to, dark = there + '/new-dark-1', NEW['dark']
    for name, how in (('window.open', f"open('{to}')"), ('window.open that keeps a hand on it', f"window.o=open('{to}');o.document.title='x'"),
                      ('window.open, then an address', f"window.o=open('');setTimeout(()=>o.location='{to}',300)"), ('a new window without an opener', f"open('{to}','','noopener')")):
        good.append(tell(name, film(lambda: w.js(page, NOW % how), dark, 5), dark, address=None if 'then' in name else '/new-dark-1'))
        close(to)
        time.sleep(.3)
    good.append(tell('a page that goes on to another one', film(link(page, there + '/hop-dark'), dark, 5), dark))
    close(to)
    # chosen while it loads
    open(os.environ['AQUALITE_MIDDLE'], 'w').close()  # only a debug build looks at it
    link(page, there + '/new-dark-2')()
    time.sleep(.4)
    good.append(tell('a tab behind, chosen while it loads', film(lambda: mouse(330, 20), dark, 5), dark))
    close(there + '/new-dark-2')


def marks():
    """Tabs that the user opens, with the setting that goes to them at once."""
    open(os.path.join(out, 'bookmarks.txt'), 'w').write(f'{there}/new-dark-1\tmark\t0\t\n')
    p, good, page, to, dark = after_home('/old-light', more='jump\t1\nbar\t1\n'), [], here + '/old-light', there + '/new-dark-1', NEW['dark']
    old = lambda: until(lambda: 'visible' in w.js(page, 'document.visibilityState'), 5)
    try:
        ctrl = f"l.href='{to}';l.dispatchEvent(new MouseEvent('click',{{ctrlKey:true,bubbles:true,cancelable:true}}))"
        for name, do in (('Ctrl+click', lambda: w.js(page, NOW % ctrl)), ('a bookmark with the middle button', lambda: mouse(30, 96, 0x207, 16)), ('a link from another program', lambda: w.launch(to) and None)):
            good.append(tell(name, film(do, dark, 5), dark, soon='program' not in name, address='/new-dark-1'))
            if name != 'a link from another program':
                close(to)
            time.sleep(.5)
        close(to)
        time.sleep(.5)
        do = command('reopen closed tab')
        good.append(tell('a closed tab that comes back', film(do, dark, 5), dark, soon=False, address='/new-dark-1'))
        w.js(page, '1')
        mouse(60, 20)
        time.sleep(.5)
        # from the home page itself
        for name, do in (('a bookmark on a new tab', lambda: mouse(30, 96)), ('an address typed on a new tab', lambda: w.go(to)), ('a bookmark with the middle button on a new tab', lambda: mouse(30, 96, 0x207, 16)), ('a link from another program on a new tab', lambda: w.launch(to) and None)):
            command('new tab')()
            time.sleep(1.2)
            good.append(tell(name, film(do, dark, 5), dark, soon='program' not in name, address='/new-dark-1'))
            time.sleep(.3)
        # the reload button with the middle button
        n = pages().count(to)
        good.append(tell('a duplicated tab', film(lambda: mouse(103, 58, 0x207, 16), dark, 5), dark, address='/new-dark-1'))
        good.append(says('there is one more of it', pages().count(to) == n + 1))
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and all(good)


def saved():
    """Tabs from the last time, and the program started with a link."""
    good, dark = [], NEW['dark']
    open(os.path.join(out, 'settings.txt'), 'w').write(f'update\t0\nrestore\t1\ntheme\t0\nseen\t{VERSION}\n')
    for name, tabs, arg in (('the first tab from the last time', ['/new-dark-2', '/new-dark-1'], None), ('started with a link', [], there + '/new-dark-2')):
        open(os.path.join(out, 'tabs.txt'), 'w').write(''.join(f'{there}{u}\tt\t{int(not i)}\t\n' for i, u in enumerate(tabs)))
        p = w.launch(*[arg] if arg else [])
        try:
            until(w.win)
            w.u.SetWindowPos(w.C.c_void_p(w.win()), None, LEFT, 100, 1280, 860, 0x14)
            seen = film(lambda: None, dark, 8)
            good.append(says(name, {BAR[0], dark} <= {x[0] for x in seen} <= {BAR[0], dark, '#121212'}, seen))
            if tabs:
                command('new tab')()
                time.sleep(1.2)
                good.append(tell('one that sleeps, chosen from a new tab', film(lambda: mouse(330, 20), dark, 5), dark, address='/new-dark-1'))
        except BaseException:
            p.kill()
            raise
        good.append(w.stop(p) == 0)
    return all(good)


def beside(page, good):
    """A page next to one that isn't there yet stays as it is, also when that one comes."""
    link(page, there + '/new-dark-3')()
    time.sleep(.3)
    command('show two tabs')()
    time.sleep(.7)
    f, seen, end = w.Film(w.win(), page=True), [], time.time() + 3
    while time.time() < end:
        every = f.frame()
        now = tuple('#' + every[(y * f.w + x) * 4:(y * f.w + x) * 4 + 3][::-1].hex() for x in (f.w // 4, f.w * 3 // 4) for y in (f.t // 3, f.t * 2 // 3))
        if now not in seen[-1:]:
            seen.append(now)
    old, new = [OLD['light']] * 2, [NEW['dark']] * 2
    halves = [set(x[:2]) for x in seen], [set(x[2:]) for x in seen]
    good.append(says('side by side', any(all(x == set(old) for x in h) for h in halves) and seen[-1] in ((*old, *new), (*new, *old)) and '#ffffff' not in sum(seen, ()), seen))
    f.end()


def pages():
    return [p['url'] for p in json.load(urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json')) if p['type'] == 'page']


def answers(page, good):
    """Links that lead to something else than a page."""
    plain = lambda seen: {x[0] for x in seen if x[1] + x[2] > SOON}
    seen = film(link(page, there + '/nothing'), None, 1.5)
    good.append(says('an answer without a page stays plain', plain(seen) == {BAR[0]}, seen))
    mouse(60, 20)
    time.sleep(.5)
    seen = film(link(page, there + '/file'), None, 3)
    good.append(says('a file: the page with the link is back', seen[-1][0] == OLD['light'] and {x[0] for x in seen} <= {BAR[0], OLD['light']}, seen))
    time.sleep(2)
    good.append(says('its tab is gone when it is there', not [x for x in pages() if '/file' in x], pages()))
    seen = film(link(page, there + '/login'), None, 3)
    good.append(says('a sign-in box can be seen (the engine has white below it)', plain(seen) - {BAR[0]}, seen))
    mouse(60, 20)
    time.sleep(.5)
    seen = film(link(page, f'http://127.0.0.2:{w.free_port()}/'), None, 4)
    good.append(says('a site that is not there: the page that says so', seen[-1][0] not in (OLD['light'], BAR[0]), seen))


def empty(page, good):
    """The opener can write into an empty tab. No other address may stand above that."""
    write = lambda js, to='about:blank': lambda: w.js(page, NOW % f"window.n=open('{to}');setTimeout(()=>{{{js}}},700)")
    seen = film(write("n.document.write('<style>html{background:#123456}</style><h1>hi')"), '#123456', 4)
    good.append(tell('an empty tab that the page writes into', seen, '#123456'))
    w.js(page, 'n.close()')
    time.sleep(.5)
    seen = film(write("n.document.body.textContent='hi'"), '#ffffff', 4)
    good.append(tell('and one without a colour: white, so that it can be read', seen, '#ffffff'))
    w.js(page, 'n.close()')
    time.sleep(.5)
    seen = film(write("n.document.write('<style>html{background:#123456}</style><h1>hi')", there + '/new-dark-3'), '#123456', 5)
    good.append(says('one that is on its way somewhere has no address once something was written into it', not seen[-1][3], seen))
    w.js(page, 'n.close()')


def bare(page, good):
    """Without a colour of its own a page is white, also when nothing tells that it has drawn."""
    for name, more in (('', ''), (', scripts off', '127.0.0.2\tnoscripts\n')):
        if more:
            open(os.path.join(out, 'sites.txt'), 'w').write(more)
        seen = film(link(page, there + '/none'), '#ffffff', 4)
        good.append(tell('a page without a colour' + name, seen, '#ffffff'))
        close(there + '/none')
        time.sleep(.3)
    good.append(tell('a page with only a colour', film(link(page, there + '/bare-dark'), NEW['dark'], 4), NEW['dark']))


def window(page, good):
    """A small window of its own."""
    w.js(page, f"window.n=open('about:blank','x','width=500,height=400');setTimeout(()=>n.location='{there}/new-dark-1',500);1")
    until(lambda: len(w.windows()) > 1, 5)
    f = w.Film([h for h in w.windows() if 'old' not in w.text(h)][0], page=True)
    seen, end = [], time.time() + 3
    hidden = w.C.c_int()  # Windows keeps it off the screen until it has been drawn, a picture can be had all the same
    while time.time() < end:
        w.C.windll.dwmapi.DwmGetWindowAttribute(f.h, 14, w.C.byref(hidden), 4)
        c = f.at(f.w // 2, f.t // 2)
        if not hidden.value and c not in seen[-1:]:
            seen.append(c)
    good.append(says('a small window is never white', '#ffffff' not in seen and seen[-1] == NEW['dark'], seen))
    w.js(page, 'n.close()')


parts = {f'links-{t}-{d}-{o}': (lambda t=t, d=d, o=o: links(t, d, o)) for t, d in ((0, 0), (0, 1), (7, 0)) for o in ('light', 'dark')}
parts |= {f.__name__: odd(f) for f in (opened, answers, empty, bare, window, beside)} | {f.__name__: f for f in (marks, saved, private)}
if only:
    sys.exit(0 if parts[only]() else 1)
# at once: most of the time is waiting
runs = [subprocess.Popen([sys.executable, '-X', 'utf8', *sys.argv[:2], name], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf8') for name in parts]
print(''.join(r.communicate()[0] for r in runs) + ('WRONG' if any(r.returncode for r in runs) else 'ok'))
sys.exit(any(r.returncode for r in runs))
