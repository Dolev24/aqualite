"""python flash.py path\\to\\aqualite.exe [first | cards | lists | menus | window | opening | picker | switching]   Whether anything flashes while it changes, one
part at a time or all. Its windows are real ones: run it on a desktop of its own. Parts can run at once, each with its own AQUALITE_PORT."""
import http.server, os, shutil, sys, tempfile, threading, time
part = sys.argv[2] if len(sys.argv) > 2 else ''
out = os.path.join(tempfile.gettempdir(), 'aqualite-flash' + part)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
os.environ.setdefault('AQUALITE_PORT', '39471')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
from window import *
from PIL import ImageChops

g.CreateDIBSection.restype = u.GetWindowDC.restype = C.c_void_p
bad = []


class Pages(http.server.BaseHTTPRequestHandler):
    """White pages that take a moment, the second half of each a moment longer."""
    def do_GET(self):
        time.sleep(.15)
        self.send_response(200)
        self.send_header('content-type', 'text/html')
        self.end_headers()
        n = self.path[1:]
        try:
            self.wfile.write(f'<title>{n}</title><style>body{{background:#fff;color:#000}}</style><body><h1>page {n}</h1>'.encode() + b' ' * 4096)
            self.wfile.flush()
            time.sleep(.2)
            self.wfile.write(b'<p>the rest</p>')
        except OSError:
            pass

    def log_message(self, *_):
        pass


class Film:
    """Looks at a window again and again while something happens."""
    def __init__(self, h, page=False):
        r = W.RECT()
        u.GetWindowRect(C.c_void_p(h), C.byref(r))
        self.h, self.page, self.w, self.t = C.c_void_p(h), page, r.right - r.left, r.bottom - r.top
        self.dc = C.c_void_p(g.CreateCompatibleDC(None))
        head, bits = (C.c_int32 * 10)(40, self.w, -self.t, 1 | 32 << 16), C.c_void_p()
        bmp = g.CreateDIBSection(self.dc, C.byref(head), 0, C.byref(bits), None, 0)
        g.SelectObject(self.dc, C.c_void_p(bmp))
        self.bits = bits

    def frame(self):
        if self.page:
            u.PrintWindow(self.h, self.dc, 2)
        else:
            dc = C.c_void_p(u.GetWindowDC(self.h))
            g.BitBlt(self.dc, 0, 0, self.w, self.t, dc, 0, 0, 0xCC0020)
            u.ReleaseDC(self.h, dc)
            g.GdiFlush()
        return C.string_at(self.bits, self.w * self.t * 4)

    def take(self, do, secs):
        """Every different picture, in order."""
        seen, n, end = [self.frame()], 0, time.time() + secs
        t = threading.Timer(.05, do)
        t.start()
        while time.time() < end:
            f = self.frame()
            n += 1
            if f != seen[-1]:
                seen.append(f)
        t.join()
        return [Image.frombuffer('RGB', (self.w, self.t), f, 'raw', 'BGRX', 0, 1) for f in seen], n


def flashes(name, film, do, secs=.5, most=20):
    """How much changed for a moment only: the same before and after, and something else in between."""
    worst, count = 0, 0
    for turn in range(6):
        # what the turn before set off has to be over, also on a busy PC
        still = None
        while still != (still := film.frame()):
            time.sleep(.1)
        pics, n = film.take(lambda: do(turn), secs)
        first, last = pics[0], pics[-1]
        same = ImageChops.difference(first, last).convert('L').point(lambda v: 255 if v == 0 else 0)
        for i, p in enumerate(pics[1:-1]):
            off = ImageChops.multiply(ImageChops.difference(p, last).convert('L').point(lambda v: 255 if v > 6 else 0), same)
            size = off.histogram()[255]
            if size > most:
                count += 1
                if size > worst:
                    worst = size
                    p.save(os.path.join(out, name.replace(' ', '-') + '.png'))
        last.save(os.path.join(out, name.replace(' ', '-') + '-after.png'))
    print('ok  ' if not count else 'BAD ', f'{name}: {count} half-drawn pictures in 6 turns, the worst {worst} pixels; {n} looks, {len(pics)} different', flush=True)
    if count:
        bad.append(name)


def press(x):
    for msg in (0x201, 0x202):
        click(x, 58, msg)
        time.sleep(.05)
    time.sleep(1)


def first():
    press(-221)  # bookmarks it
    press(-221)
    card = [c for c in children(name='ListBox') if text(c) == 'Remove this bookmark?'][0]
    flashes('star card', Film(card), lambda n: u.PostMessageW(card, 0x200, 0, int(80 * s) << 16 | int((200 if n % 2 else 70) * s)))
    key(27, card)
    time.sleep(.5)

    press(-132)
    menu = dialogs('Aqualite dark mode')[0]
    find = lambda name: [c for c in children(menu, 'Button') if text(c).startswith(name)][0]
    # its background and its controls are drawn one after the other, so one look can catch a strip of the page before
    flashes('dark menu pages', Film(menu), lambda n: u.PostMessageW(find(('Site list', 'More', 'Filter')[n % 3]), 0xF5, 0, 0), most=3000)
    u.PostMessageW(menu, 0x10, 0, 0)
    time.sleep(.5)

    press(-93)
    box = [c for c in children(name='ListBox') if text(c) == 'Sound'][0]
    flashes('volume box', Film(box), lambda n: key(0x27 if n % 2 else 0x25, box))
    key(27, box)

    # a letter more, a letter less: the list under the address bar stays the same but for its last row
    edit = children(name='Edit')[0]
    for m in (0x201, 0x202):
        u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.3)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in 'aqualite wo':
        u.PostMessageW(edit, 0x102, ord(c), 0)
        time.sleep(.06)
    time.sleep(.8)
    drop = [c for c in children(name='ListBox') if u.IsWindowVisible(C.c_void_p(c))][-1]
    shot(os.path.join(out, 'typing.png'))
    letter = lambda n: u.PostMessageW(edit, 0x102, 8 if n % 2 else ord('r'), 0)
    flashes('suggestions', Film(drop), letter)
    flashes('address bar', Film(edit), letter)
    # and a word whose end is filled in, which is typed over and over
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in 'site0':
        u.PostMessageW(edit, 0x102, ord(c), 0)
        time.sleep(.06)
    time.sleep(.5)
    shot(os.path.join(out, 'filled.png'))
    flashes('filled in address', Film(edit), lambda n: u.PostMessageW(edit, 0x102, 8 if n % 2 else ord('.'), 0))
    key(27, edit)
    key(27, edit)
    time.sleep(.5)

    film = Film(win(), page=True)
    white = 0
    for n in range(2, 6):
        pics, looks = film.take(lambda: go((HOME, OTHER)[n % 2] + str(n)), 1.6)
        share = [sum(q.crop((40, 300, film.w - 40, film.t - 40)).convert('L').histogram()[200:]) / ((film.w - 80) * (film.t - 340)) for q in pics]
        if max(share) > .1:
            white += 1
            pics[share.index(max(share))].save(os.path.join(out, 'pages.png'))
        print('     page', n, looks, 'looks', [round(x, 2) for x in share], flush=True)
    print('BAD ' if white else 'ok  ', f'between pages: white in {white} of 4', flush=True)
    if white:
        bad.append('between pages')


def command(words):
    edit = children(name='Edit')[0]
    for m in (0x201, 0x202):
        u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, edit)
    time.sleep(.8)


def seen(name):
    return [c for c in children(name=name) if u.IsWindowVisible(C.c_void_p(c))]


def cards():
    middle = lambda n: [click(-132, 58, m) for m in (0x207, 0x208)]
    middle(0)
    time.sleep(1)
    # the message before can still be there for a moment, whole: other words, no wiped box
    flashes('message', Film(seen('Button')[0]), middle, most=1500)
    command('Name this window')
    d = dialogs()[0]
    name, yes, no = [u.GetDlgItem(C.c_void_p(d), i) for i in (10, 1, 2)]
    flashes('typing in a question', Film(name), lambda n: u.PostMessageW(name, 0x102, 8 if n % 2 else ord('w'), 0))
    for what, b in (('first button', yes), ('second button', no)):
        flashes('question, ' + what, Film(b), lambda n: u.PostMessageW(d, 0x28, 0, 0))
    key(27, name)
    time.sleep(.5)


def lists():
    command('Settings')
    box = seen('ListBox')[0]
    find = [e for e in seen('Edit') if e != children(name='Edit')[0]][0]
    flashes('settings, choosing', Film(box), lambda n: key(0x26 if n % 2 else 0x28, box))
    flashes('settings, wheel', Film(box), lambda n: u.PostMessageW(box, 0x20A, (120 if n % 2 else 0xff88) << 16, 300 << 16 | 400), most=10**9)
    flashes('settings, typing in the search', Film(find), lambda n: u.PostMessageW(find, 0x102, 8 if n % 2 else ord('a'), 0))
    flashes('settings, what is found', Film(box), lambda n: u.PostMessageW(find, 0x102, 8 if n % 2 else ord('b'), 0))
    bar = seen('ScrollBar')
    if bar:
        flashes('scroll bar', Film(bar[0]), lambda n: key(0x26 if n % 2 else 0x28, box))


def menus():
    click(-55 + 32, 58)
    click(-55 + 32, 58, 0x202)
    time.sleep(1)
    m = dialogs('#32768')
    assert m, 'no menu'
    flashes('menu', Film(m[0]), lambda n: key(0x26 if n % 2 else 0x28))
    key(27)
    time.sleep(.5)


def light(film):
    im = Image.frombuffer('RGB', (film.w, film.t), film.frame(), 'raw', 'BGRX', 0, 1).convert('L')
    return im, sum(im.histogram()[200:]) / (film.w * film.t)


def opening():
    """A new window, from the first moment it is there."""
    worst, old = 0, set(windows())
    command('New window')
    end, film, looks = time.time() + 3, None, 0
    while time.time() < end:
        new = [w for w in windows() if w not in old]
        if new and not film:
            film = Film(new[0], page=True), Film(new[0])
        for f in film or ():
            im, share = light(f)
            looks += 1
            if share > worst:
                worst = share
                im.save(os.path.join(out, 'opening.png'))
    assert film, 'no new window'
    print('ok  ' if worst < .1 else 'BAD ', 'a new window:', looks, 'looks; light:', round(worst, 2), flush=True)
    if worst >= .1:
        bad.append('a new window')
    u.PostMessageW(film[0].h, 0x10, 0, 0)
    time.sleep(1)


def window():
    film = Film(win())
    at = lambda x, y: int(y * s) << 16 | int(x * s)
    flashes('tabs and buttons', film, lambda n: [u.PostMessageW(win(), 0x200, 0, at(*p)) for p in ((60, 20), (100, 58), (60, 92), (190, 92), (900, 58))])
    film = Film(win(), page=True)

    def size(n):
        for i in range(12):
            u.SetWindowPos(C.c_void_p(win()), None, 0, 0, 1000 + 20 * i, 700 + 10 * i, 0x16)
            time.sleep(.03)
    pics, looks = film.take(lambda: size(0), 1)
    light = [sum(q.crop((40, 200, 900, 600)).convert('L').histogram()[200:]) / 344000 for q in pics]
    edge = [sum(q.crop((40, 200, 1220, 800)).convert('L').histogram()[200:]) / 708000 for q in pics]
    print('ok  ' if max(edge) < .1 else 'BAD ', 'resizing', looks, 'looks; light:', round(max(light), 2), round(max(edge), 2), flush=True)
    if max(edge) >= .1:
        pics[edge.index(max(edge))].save(os.path.join(out, 'resizing.png'))
        bad.append('resizing')


def picker():
    """A colour follows the mouse, in the card and in the window behind it with its scroll bar."""
    command('Settings')
    box = seen('ListBox')[0]
    for _ in range(4):  # down to the colours
        u.PostMessageW(box, 0x20A, 0xff88 << 16, 300 << 16 | 400)
        time.sleep(.1)
    time.sleep(.6)
    b, r = C.create_unicode_buffer(500), W.RECT()
    for i in range(u.SendMessageW(box, 0x18B, 0, 0)):
        u.SendMessageW(box, 0x189, i, C.addressof(b))
        if b.value.startswith('Background,'):
            break
    u.SendMessageW(box, 0x198, i, C.addressof(r))
    for m in (0x200, 0x201, 0x202):
        u.PostMessageW(box, m, m == 0x201, (r.top + r.bottom) // 2 << 16 | 60)
        time.sleep(.1)
    time.sleep(1)
    d = dialogs()[0]
    at = lambda x, y: int(y * s) << 16 | int(x * s)
    u.PostMessageW(d, 0x201, 1, at(200, 190))
    time.sleep(.3)
    shot(os.path.join(out, 'picker.png'), d)
    # all that changes with the colour has two states; the marks are where they were a moment ago
    for what, film in (('card', Film(d)), ('toolbar', Film(win())), ('address bar', Film(children(name='Edit')[0])), ('page', Film(box)), ('scroll bar', Film(seen('ScrollBar')[0]))):
        flashes('picking a colour, ' + what, film, lambda n: u.PostMessageW(d, 0x200, 1, at(200, 190 if n % 2 else 196)))
        flashes('a grey that is adjusted, ' + what, film, lambda n: u.PostMessageW(d, 0x200, 1, at(18, 140 if n % 2 else 144)))
    u.PostMessageW(d, 0x202, 0, 0)
    key(27, u.GetDlgItem(C.c_void_p(d), 10))
    time.sleep(.5)
    for i in range(u.SendMessageW(box, 0x18B, 0, 0)):
        u.SendMessageW(box, 0x189, i, C.addressof(b))
        if b.value.startswith('Window opacity'):
            break
    u.SendMessageW(box, 0x198, i, C.addressof(r))
    slide = lambda n: [u.PostMessageW(box, m, 1, (r.top + r.bottom) // 2 << 16 | r.right - (300 if n % 2 else 200)) for m in (0x201, 0x200)]
    flashes('opacity slider', Film(box), slide)
    flashes('window while the slider moves', Film(win()), slide)
    u.PostMessageW(box, 0x202, 0, 0)


def switching():
    """To an empty tab and back: the address bar takes and gives the keyboard, and is never white."""
    command('New tab')
    time.sleep(1)
    shot(os.path.join(out, 'switching-tabs.png'))
    edit = children(name='Edit')[0]
    info = (C.c_uint32 * 18)(72)  # GUITHREADINFO
    u.GetGUIThreadInfo(u.GetWindowThreadProcessId(C.c_void_p(win()), None), C.byref(info))
    caret = C.cast(C.byref(info, 48), C.POINTER(C.c_void_p))[0]
    print('ok  ' if caret == edit and info[1] & 1 else 'BAD ', 'the caret blinks in the address bar', flush=True)
    if caret != edit or not info[1] & 1:
        bad.append('caret')
    film, worst, count, looks = Film(edit), 0, 0, 0
    for turn in range(20):
        pics, n = film.take(lambda: [click(100 if turn % 2 == 0 else 330, 20, m) for m in (0x201, 0x202)], .6)
        looks += n
        # an address has a few light letters, a white box is light all over
        share = [sum(q.convert('L').histogram()[200:]) / (film.w * film.t) for q in pics]
        if max(share) > .3:
            count += 1
        if max(share) > worst:
            worst = max(share)
            pics[share.index(worst)].save(os.path.join(out, 'switching.png'))
    print('BAD ' if count else 'ok  ', f'switching to an empty tab and back: a white address bar in {count} of 20; {looks} looks, light: {worst:.2f}', flush=True)
    if count:
        bad.append('switching')


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
# two sites, so the engine changes the process of the page
HOME, OTHER = f'http://127.0.0.1:{server.server_port}/', f'http://localhost:{server.server_port}/'
open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\ndarken\t1\nlivesearch\t0\n')
with open(os.path.join(out, 'bookmarks.txt'), 'w') as f:
    f.writelines(f'https://site{n}.example/\taqualite word {n}\n' for n in range(5))
p = start(HOME + '1')
try:
    time.sleep(4)
    u.SetWindowPos(C.c_void_p(win()), None, 60, 40, 0, 0, 0x15)
    time.sleep(.5)
    s = u.GetDpiForWindow(C.c_void_p(win())) / 96
    shot(os.path.join(out, 'window.png'))
    for f in (first, cards, lists, menus, window, opening, picker, switching):
        if part in ('', f.__name__):
            f()
    print('exit', stop(p))
finally:
    if p.poll() is None:
        p.kill()
assert not bad, bad
print('ok, pictures in', out)
