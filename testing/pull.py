"""python pull.py path\\to\\aqualite.exe   Our own pages: the middle button scrolls them, and what a scroll leaves on the
screen is the same as the page drawn anew. Needs a debug build (AQUALITE_MOUSE) and a desktop of its own."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-pull')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
mouse = os.path.join(out, 'mouse')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE=mouse)
write = lambda f, s: open(os.path.join(out, f), 'w', encoding='utf8').write(s)
write('mouse', '0 0 0')
write('settings.txt', 'update\t0\nrestore\t0\n')
write('bookmarks.txt', ''.join(f'http://127.0.0.1:9/{i}\tMark {i}\t0\t\n' for i in range(60)))
from window import *
from PIL import ImageChops

DOWN, UP, LEFT, WHEEL, KEY = 0x207, 0x208, 0x201, 0x20A, 0x100
wrong = []


def check(what, ok, *more):
    print('ok   ' if ok else 'WRONG', what, *more, flush=True)
    if not ok:
        wrong.append(what)


def page(name):
    edit = children(name='Edit')[0]
    for m in (0x201, 0x202):
        u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + name:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, edit)
    time.sleep(.8)
    return next(c for c in children(name='ListBox') if u.IsWindowVisible(C.c_void_p(c)) and text(c) not in ('Suggestions', 'Sound'))


def row(l, i):
    r = W.RECT()
    u.SendMessageW(l, 0x198, i, C.addressof(r))
    return r


def top(l):
    """How far down the page is."""
    return -row(l, 0).top


def spoken(l):
    out = []
    for i in range(u.SendMessageW(l, 0x18B, 0, 0)):
        b = C.create_unicode_buffer(2000)
        u.SendMessageW(l, 0x189, i, C.addressof(b))
        out.append(b.value)
    return out


def at(l, x, y):
    """Put the pretended mouse here in the list."""
    p = W.POINT(x, y)
    u.ClientToScreen(C.c_void_p(l), C.byref(p))
    write('mouse', f'{p.x} {p.y} 0')
    time.sleep(.05)


def post(l, msg, x, y, wp=0):
    u.PostMessageW(l, msg, wp, y << 16 | x)
    time.sleep(.06)


def screen(l):
    """What is on the screen now, without drawing anything."""
    r = W.RECT()
    u.GetClientRect(C.c_void_p(l), C.byref(r))
    dc = C.c_void_p(u.GetDC(C.c_void_p(l)))
    mem = C.c_void_p(g.CreateCompatibleDC(dc))
    bmp = C.c_void_p(g.CreateCompatibleBitmap(dc, r.right, r.bottom))
    old = C.c_void_p(g.SelectObject(mem, bmp))
    g.BitBlt(mem, 0, 0, r.right, r.bottom, dc, 0, 0, 0xCC0020)
    g.SelectObject(mem, old)
    head, buf = (C.c_int32 * 10)(40, r.right, -r.bottom, 1 | 32 << 16), C.create_string_buffer(r.right * r.bottom * 4)
    g.GetDIBits(mem, bmp, 0, r.bottom, buf, C.byref(head), 0)
    g.DeleteObject(bmp); g.DeleteDC(mem); u.ReleaseDC(C.c_void_p(l), dc)
    return Image.frombuffer('RGB', (r.right, r.bottom), buf, 'raw', 'BGRX', 0, 1).copy()


def same(name, l):
    a = screen(l)
    u.RedrawWindow(C.c_void_p(l), None, None, 0x101)
    time.sleep(.15)
    b = screen(l)
    differs = ImageChops.difference(a, b).getbbox()
    if differs:
        a.save(os.path.join(out, name + '-left.png')); b.save(os.path.join(out, name + '-new.png'))
    check(f'{name}: nothing left behind', not differs and len(a.getcolors(1 << 24)) > 5, differs or '')


def wheel(l, notches):
    r = W.RECT()
    u.GetWindowRect(C.c_void_p(l), C.byref(r))
    for _ in range(abs(notches)):
        u.PostMessageW(l, WHEEL, ((-120 if notches > 0 else 120) & 0xffff) << 16, r.top + 200 << 16 | r.left + 99)
        time.sleep(.04)


p = start()
try:
    time.sleep(1.5)
    u.SetWindowPos(C.c_void_p(win()), None, 40, 20, 0, 0, 0x15)
    for name in ('Settings', 'Help', 'Bookmarks'):
        l = page(name)
        if name == 'Settings':
            section('Appearance')  # the longest one
        for n in (3, 5, -2, 9, -4):
            wheel(l, n)
            post(l, 0x200, 100, 150 + n * 9)  # the highlight moves while it scrolls
            time.sleep(.35)
            same(f'{name} {n}', l)

    l = page('Settings')
    section('Tabs')
    wheel(l, 4)
    time.sleep(.4)
    before, switch = spoken(l), next(i for i in range(200) if row(l, i).top > 100)
    y = row(l, switch).top + 12
    x = row(l, switch).right - 30
    at(l, x, y)
    was = top(l)
    post(l, DOWN, x, y); post(l, UP, x, y)
    time.sleep(.2)
    check('a click alone moves nothing', top(l) == was)
    at(l, x, y + 150)
    time.sleep(.5)
    now = top(l)
    check('the mouse further down scrolls down', now > was + 50, now - was)
    at(l, x, y - 150)
    time.sleep(.3)
    check('and further up scrolls up', top(l) < now + 200, top(l) - now)
    at(l, x, y)
    time.sleep(.1)
    was = top(l)
    time.sleep(.3)
    check('near the start it rests', top(l) == was)
    at(l, x, y + 150)
    time.sleep(.2)
    post(l, LEFT, x, y + 150); post(l, LEFT + 1, x, y + 150)
    was = top(l)
    time.sleep(.3)
    check('a click ends it', top(l) == was)
    check('and no setting has changed', spoken(l) == before)
    same('Settings pulled', l)

    for how in ('letting go', 'Esc', 'the wheel'):
        at(l, 200, 200)
        post(l, DOWN, 200, 200)
        if how != 'letting go':
            post(l, UP, 200, 200)
        at(l, 200, 80)
        time.sleep(.3)
        if how == 'letting go':
            post(l, UP, 200, 80)
        elif how == 'Esc':
            key(27, l)
        else:
            wheel(l, -1)
        time.sleep(.4)
        was = top(l)
        time.sleep(.3)
        check(how + ' ends it', top(l) == was)

    l = page('Bookmarks')
    i = next(i for i, s in enumerate(spoken(l)) if s.startswith('Mark 3'))
    y = row(l, i).top + 20
    at(l, 100, y)
    was = top(l)
    post(l, DOWN, 100, y)
    at(l, 100, y + 150)
    time.sleep(.3)
    check('a link does not scroll', top(l) == was)
    post(l, UP, 100, y)
    time.sleep(1)
finally:
    ended = stop(p) if not p.poll() else p.poll()
tabs = open(os.path.join(out, 'tabs.txt'), encoding='utf8').read()
check('but opens in a tab', 'http://127.0.0.1:9/' in tabs)
check('ended well', ended == 0, ended)
print('all ok' if not wrong else f'{len(wrong)} wrong')
sys.exit(bool(wrong))
