"""python hold.py path\\to\\aqualite.exe [word]   Between a click on a link and the first picture of its page no empty tab may show.
Films the page area with a server that takes its time. On a desktop of its own. `word`: only this part, such as plain-0-light."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

only = sys.argv[2] if len(sys.argv) > 2 else ''
out = os.path.join(tempfile.gettempdir(), 'aqualite-hold-' + (only or 'all'))
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
import window as w

OLD, NEW = {'light': '#ffe0a0', 'dark': '#402060'}, {'light': '#a0ffc0', 'dark': '#104030'}
asked = []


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
        kind, look, late = (self.path[1:].split('-') + ['', '0'])[:3]
        time.sleep(float(late or 0))
        paint = (NEW if kind == 'new' else OLD).get(look, '#fff')
        body = f'''<!doctype html><title>{kind}</title><meta name=color-scheme content="{look}"><style>html{{background:{paint}}}
#c{{position:fixed;inset:0;width:100%;height:100%}}#l{{position:relative}}</style><canvas id=c width=1 height=1></canvas>
<script>window.got=[];for(const e of ['mousedown','keydown'])addEventListener(e,()=>got.push(e));const x=c.getContext('2d');x.fillStyle='{paint}';x.fillRect(0,0,1,1)</script><a id=l target=_blank href={there}/new-light>link</a>'''.encode()  # dark mode leaves a canvas alone
        if kind == 'hop':
            body = b"<!doctype html><script>location='/new-dark-1'</script>"
        if kind == 'bare':
            body = f'<!doctype html><style>html{{background:{NEW[look]}}}</style>'.encode()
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
    """What the middle of the page looks like from `do` on, as [colour, since when, how long], until `last` has been there for a while."""
    f, seen, start = w.Film(w.win(), page=True), [], time.time()
    t = threading.Timer(.1, do)
    t.start()
    while (now := time.time() - start) < secs:
        c = f.at(f.w // 2, f.t // 2)
        if not seen or seen[-1][0] != c:
            seen.append([c, now, 0])
        seen[-1][2] = now - seen[-1][1]
        if c == last and seen[-1][2] > .5:
            break
    t.join()
    f.end()
    return seen


def close(page):
    w.js(page, 'window.close()')
    until(lambda: w.js(page, '1').startswith('"no page') or w.js(page, '1').startswith('no page'), 5)


def tell(name, seen, *colours):
    """Good when these are all that showed."""
    ok = [c for c, *_ in seen] == list(colours)
    print('ok   ' if ok else 'WRONG', name + ':', ', '.join(f'{c} {long:.2f} s' for c, _, long in seen), flush=True)
    return ok


def start(darken, first):
    open(os.path.join(out, 'settings.txt'), 'w').write(f'update\t0\nrestore\t1\ntheme\t0\ndarken\t{darken}\n')
    open(os.path.join(out, 'tabs.txt'), 'w').write(f'{here}{first}\tt\t1\t\n')
    p = w.start()
    assert until(lambda: w.js(here + first, 'document.readyState') == '"complete"'), 'the first page never came'
    time.sleep(1.5)
    return p


def plain(darken, old):
    """A click on a link, on pages that take their time."""
    first, good = '/old-' + old, []
    p = start(darken, first)
    try:
        for look in ('light', 'dark'):
            for late in ('0', '0.3', '1', '3'):
                to = f'{there}/new-{look}-{late}'
                seen = film(lambda: w.js(here + first, f"l.href='{to}';l.click()"), NEW[look], float(late) + 3)
                good.append(tell(f'{"darkened" if darken else "as it is"}, {old} to {look}, {late} s', seen, OLD[old], NEW[look]))
                close(to)
                time.sleep(.3)
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and all(good)


def says(name, ok, more=''):
    print('ok   ' if ok else 'WRONG', name + (f': {more}' if more != '' else ''), flush=True)
    return bool(ok)


def poke():
    """A click and a key for whatever page is in the middle of the window."""
    r = w.W.RECT()
    w.u.GetWindowRect(w.C.c_void_p(w.win()), w.C.byref(r))
    x, y = (r.left + r.right) // 2, (r.top + r.bottom) // 2
    for h in w.children():
        a = w.W.RECT()
        w.u.GetWindowRect(w.C.c_void_p(h), w.C.byref(a))
        if w.class_of(h) == 'Chrome_WidgetWin_1' and w.u.IsWindowVisible(w.C.c_void_p(h)) and a.left <= x < a.right and a.top <= y < a.bottom:
            at = (y - a.top) << 16 | (x - a.left)
            for msg, wp, lp in ((0x200, 0, at), (0x201, 1, at), (0x202, 0, at), (0x100, 0x41, 1), (0x101, 0x41, 1)):
                w.u.PostMessageW(h, msg, wp, lp)
    time.sleep(.4)


def odd(darken, what):
    """Links that don't lead to a page at once, or at all."""
    first, good = '/old-light', []
    page = here + first
    p = start(darken, first)
    link = lambda to: lambda: w.js(page, f"l.href='{to}';l.click()")
    got = lambda: w.js(page, 'got.join()+(got.length=0,"")')
    colours = lambda seen: [c for c, *_ in seen]
    try:
        what(page, link, got, good, colours)
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and all(good)


def input_(page, link, got, good, colours):
    got(), poke()
    good.append(says('the page takes a click and a key', (g := got()) == '"mousedown,keydown"', g))
    link(f'{there}/new-dark-3')()
    time.sleep(.5)
    poke()
    good.append(says('but none while a new tab is coming', (g := got()) == '""', g))
    w.click(60, 20)  # its own tab again
    time.sleep(.5)
    poke()
    good.append(says('and again once its tab is chosen', (g := got()) == '"mousedown,keydown"', g))
    time.sleep(3)
    f = w.Film(w.win(), page=True)
    good.append(says('it stays there when the other one is ready', (c := f.at(f.w // 2, f.t // 2)) == OLD['light'], c))
    close(f'{there}/new-dark-3')
    # the size changes in between
    seen = film(lambda: (link(f'{there}/new-dark-1')(), w.u.SetWindowPos(w.C.c_void_p(w.win()), None, 0, 0, 1000, 700, 0x16)), NEW['dark'], 5)
    good.append(says('another size meanwhile', colours(seen)[-1] == NEW['dark'] and '#ffffff' not in colours(seen), colours(seen)))
    good.append(says('the new page has that size', (n := w.js(f'{there}/new-dark-1', 'innerWidth')) not in ('', 'null') and 900 < int(n) < 1001, n))
    poke()
    good.append(says('and takes the input', (g := w.js(f'{there}/new-dark-1', 'got.join()')) == '"mousedown,keydown"', g))


def bar(page, link, got, good, colours):
    """No address stands above a page that isn't its own."""
    says_now = lambda: w.text(w.children(name='Edit')[0])
    for name, do in (('a link', link(f'{there}/new-dark-1')), ('a link from another program', lambda: w.launch(f'{there}/new-dark-1'))):
        seen, f = {}, w.Film(w.win(), page=True)
        do()
        end = time.time() + 3
        while time.time() < end:
            before, c, after = says_now(), f.at(f.w // 2, f.t // 2), says_now()
            if before == after:
                seen.setdefault(c, set()).add(before.replace(there, ''))
        ok = seen.get(NEW['dark']) and '/new-dark-1' in seen[NEW['dark']] and not any('new-dark' in a for a in seen.get(OLD['light'], ()))
        good.append(says('the address with ' + name, ok, seen))
        close(f'{there}/new-dark-1')
        time.sleep(.3)


def fails(page, link, got, good, colours):
    """No answer at all: the engine's own page says so."""
    to = f'http://127.0.0.2:{w.free_port()}/'
    seen = film(link(to), None, 5)
    w.shot(os.path.join(out, 'fails.png'))
    text = w.js('chrome-error', 'document.body.innerText.length') if any(p.startswith('chrome-error') for p in pages()) else w.js(to, 'document.body.innerText.length')
    good.append(says('a site that is not there: the page that says so', len(seen) > 1 and colours(seen)[-1] not in (OLD['light'], '#1d1e22', '#ffffff') or text.isdigit() and int(text) > 20 and colours(seen)[-1] not in (OLD['light'], '#1d1e22'), [colours(seen), text]))
    w.js(page, f"window.o=document.createElement('a');o.href='{to}';o.dispatchEvent(new MouseEvent('click',{{ctrlKey:true}}));1")
    time.sleep(3)
    w.click(500, 20)
    time.sleep(1)
    w.shot(os.path.join(out, 'fails-behind.png'))
    f = w.Film(w.win(), page=True)
    good.append(says('the same in a tab behind, once it is chosen', f.at(f.w // 2, f.t // 2) == colours(seen)[-1], f.at(f.w // 2, f.t // 2)))
    f.end()
    link(f'{there}/new-dark-3')()
    time.sleep(1)
    w.key(0x7A)  # F11
    time.sleep(1)
    f = w.Film(w.win(), page=True)
    during = f.at(f.w // 2, f.t // 2)
    time.sleep(2.5)
    good.append(says('the whole screen meanwhile', f.w > 1300 and [during, f.at(f.w // 2, f.t // 2)] == [colours(seen)[-1], NEW['dark']], [f.w, during, f.at(f.w // 2, f.t // 2)]))


def private():
    w.kind = 'private '
    open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\ntheme\t0\n')
    p = w.launch('--private', here + '/old-light')
    try:
        assert until(lambda: w.win() and w.js(here + '/old-light', 'document.readyState') == '"complete"'), 'no private window'
        w.u.SetWindowPos(w.C.c_void_p(w.win()), None, -5000, 100, 1280, 860, 0x14)
        time.sleep(1.5)
        seen = film(lambda: w.js(here + '/old-light', f"l.href='{there}/new-dark-1';l.click()"), NEW['dark'], 4)
        good = tell('a private window', seen, OLD['light'], NEW['dark'])
    except BaseException:
        p.kill()
        raise
    return w.stop(p) == 0 and good


def ends(page, link, got, good, colours):
    good.append(tell('a page that goes on to another one', film(link(f'{there}/hop-dark'), NEW['dark'], 5), OLD['light'], NEW['dark']))
    close(f'{there}/new-dark-1')
    seen = film(link(f'{there}/bare-dark'), NEW['dark'], 4)
    good.append(tell('a page with only a colour, which is loaded before it draws a word', seen, OLD['light'], NEW['dark']))
    close(f'{there}/bare-dark')
    seen = film(link(f'{there}/new-dark-7'), NEW['dark'], 10)
    good.append(says('a site that takes 7 s: the colour of the window after 5', colours(seen)[1] == '#1d1e22' and '#ffffff' not in colours(seen) and colours(seen)[-1] == NEW['dark'] and 4.5 < seen[1][1] < 7, [(c, round(t, 1)) for c, t, _ in seen]))
    close(f'{there}/new-dark-7')
    seen = film(link(f'{there}/nothing'), None, 1.5)
    good.append(says('an answer without a page: the colour of the window', colours(seen) == [OLD['light'], '#1d1e22'] and not_deaf(page, got), colours(seen)))


def switch(page, link, got, good, colours):
    link(f'{there}/new-dark-2')()
    time.sleep(.5)
    w.click(60, 20)
    time.sleep(.5)
    seen = film(lambda: w.click(300, 20), NEW['dark'], 4)
    good.append(says('a tab that is chosen before it is there is never white', '#ffffff' not in colours(seen) and colours(seen)[-1] == NEW['dark'], colours(seen)))
    close(f'{there}/new-dark-2')
    seen = film(lambda: w.launch(f'{there}/new-dark-1'), NEW['dark'], 6)
    good.append(tell('a link from another program', seen, OLD['light'], NEW['dark']))
    close(f'{there}/new-dark-1')
    seen = film(lambda: (link(f'{there}/new-light-2')(), time.sleep(.3), w.js(page, 'window.close()')), NEW['light'], 5)
    good.append(says('the page with the link closes meanwhile', '#ffffff' not in colours(seen) and colours(seen)[-1] == NEW['light'], colours(seen)))


def beside(page, link, got, good, colours):
    """Both pages stay when one of two that are side by side opens a link; the camera looks at the left one."""
    link(f'{there}/old-dark')()
    until(lambda: w.js(f'{there}/old-dark', 'document.readyState') == '"complete"')
    time.sleep(.5)
    edit = w.children(name='Edit')[0]
    for m in (0x201, 0x202):
        w.u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.2)
    w.u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> show two tabs':
        w.u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.6)
    w.key(13, edit)
    time.sleep(1)
    f = w.Film(w.win(), page=True)
    two = lambda: [f.at(f.w // 4, f.t // 2), f.at(f.w * 3 // 4, f.t // 2)]
    before = two()
    link(f'{there}/new-light-2')()
    time.sleep(1)
    during = two()
    time.sleep(2)
    good.append(says('side by side', len(set(before)) == 2 and before == during and two() == [NEW['light']] * 2, [before, during, two()]))


def window(page, link, got, good, colours):
    """A small window of its own has no page before it."""
    w.js(page, f"n=open('about:blank','x','width=500,height=400');setTimeout(()=>n.location='{there}/new-dark-1',500);1")
    until(lambda: len(w.windows()) > 1, 5)
    f = w.Film([h for h in w.windows() if 'old' not in w.text(h)][0], page=True)
    seen, end = [], time.time() + 3
    while time.time() < end:
        c = f.at(f.w // 2, f.t // 2)
        if c not in seen[-1:]:
            seen.append(c)
    good.append(says('a small window is never white', '#ffffff' not in seen and seen[-1] == NEW['dark'], seen))
    w.js(page, 'n.close()')


def not_deaf(page, got):
    w.click(60, 20)
    time.sleep(.5)
    got(), poke()
    return got() == '"mousedown,keydown"'


def asks(page, link, got, good, colours):
    seen = film(link(f'{there}/file'), None, 1)
    good.append(says('a file: the page with the link is back', colours(seen) == [OLD['light']] and not_deaf(page, got), colours(seen)))
    time.sleep(2)
    good.append(says('its tab is gone when it is there', not [x for x in pages() if '/file' in x or x in ('', 'about:blank')], pages()))
    seen = film(link(f'{there}/login'), None, 3.5)
    w.shot(os.path.join(out, 'login.png'))
    good.append(says('a sign-in box can be seen', len(seen) > 1, colours(seen)))


def empty(page, link, got, good, colours):
    seen = film(lambda: w.js(page, "setTimeout(()=>{n.document.write('<style>html{background:#123456}</style><h1>hi')},700);n=open('about:blank');1"), '#123456', 4)
    good.append(tell('an empty tab that the page writes into', seen, OLD['light'], '#123456'))
    w.js(page, 'n.close()')
    time.sleep(.5)
    seen = film(lambda: w.js(page, "setTimeout(()=>{n.document.body.textContent='hi'},700);n=open('about:blank');1"), '#ffffff', 4)
    good.append(tell('and one without a colour: white, so that it can be read', seen, OLD['light'], '#ffffff'))
    w.js(page, 'n.close()')
    time.sleep(.5)
    seen = film(lambda: w.js(page, "setTimeout(()=>{n.document.write('<body style=margin:0><iframe style=\\'width:100vw;height:100vh;border:0;\\' srcdoc=\\'<body bgcolor=#123456>\\'>')},700);n=open('about:blank');1"), '#123456', 4)
    good.append(says('one that only gets a frame shows it at once', colours(seen)[-1] == '#123456' and seen[-1][1] < 4, seen))
    w.js(page, 'n.close()')
    time.sleep(.5)
    seen = film(lambda: w.js(page, f"setTimeout(()=>{{n.location='{there}/new-dark-1'}},300);n=open('about:blank');1"), NEW['dark'], 5)
    good.append(tell('an empty tab that goes to a site', seen, OLD['light'], NEW['dark']))
    w.js(page, 'n.close()')


def pages():
    return [p['url'] for p in json.load(urllib.request.urlopen(f'http://127.0.0.1:{w.PORT}/json')) if p['type'] == 'page']


parts = {f'plain-{d}-{o}': (lambda d=d, o=o: plain(d, o)) for d in (0, 1) for o in ('light', 'dark')}
parts |= {f.__name__: (lambda f=f: odd(0, f)) for f in (input_, bar, fails, ends, asks, empty, switch, beside, window)} | {'private': private}
if only:
    sys.exit(0 if parts[only]() else 1)
# at once: most of the time is waiting
runs = [subprocess.Popen([sys.executable, '-X', 'utf8', *sys.argv[:2], name], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf8') for name in parts]
print(''.join(r.communicate()[0] for r in runs) + ('WRONG' if any(r.returncode for r in runs) else 'ok'))
sys.exit(any(r.returncode for r in runs))
