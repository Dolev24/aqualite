"""python long.py path\\to\\aqualite.exe   A folder of the bookmarks bar with many pages shows sixteen rows and scrolls with the mouse wheel.
Run it on a desktop of its own: the menus are real ones. `--before`: only say what happens."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-long')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\nbar\t1\n')
open(os.path.join(out, 'bookmarks.txt'), 'w').write(''.join(f'https://site{i}.com/\tSite {i}\t0\tStuff\n' for i in range(120))
    + ''.join(f'https://in{i}.com/\tIn {i}\t0\tStuff / Deep\n' for i in range(80)))
from window import *

COUNT = 123  # the number of the last item: a folder, 120 sites, a line and two more
before, wrong = '--before' in sys.argv, []
u.GetMenuItemRect.argtypes = [C.c_void_p, C.c_void_p, W.UINT, C.c_void_p]
u.MenuItemFromPoint.argtypes = [C.c_void_p, C.c_void_p, W.POINT]


def check(what, ok, *more):
    print('ok   ' if ok else 'WRONG', what, *more)
    if not ok:
        wrong.append(what)


def spoken(menu, i):
    b = C.create_unicode_buffer(200)
    u.GetMenuStringW(C.c_void_p(menu), i, b, 200, 0x400)
    return b.value


def ends(menu):
    """The first and the last item that show."""
    r, p = W.RECT(), W.POINT()
    u.GetClientRect(C.c_void_p(menu), C.byref(r))
    u.ClientToScreen(C.c_void_p(menu), C.byref(p))
    h = u.SendMessageW(menu, 0x1E1, 0, 0)
    first, last = (u.MenuItemFromPoint(None, h, W.POINT(p.x + 90, y)) for y in (p.y, p.y + r.bottom - 1))
    return first, last if last >= 0 else u.GetMenuItemCount(C.c_void_p(h)) - 1  # some room below the last one


def wheel(menu, by, times=1):
    r = W.RECT()
    u.GetWindowRect(C.c_void_p(menu), C.byref(r))
    for _ in range(times):
        u.PostMessageW(menu, 0x20A, (by & 0xffff) << 16, r.top + 300 << 16 | r.left + 60)
    was, since = None, time.time()
    while was != (was := ends(menu)):
        time.sleep(.3)
    if times > 9:
        print('      settled within', round(time.time() - since, 1), 'seconds')


def press(x, y):
    click(x, y)
    time.sleep(.05)
    click(x, y, 0x202)
    time.sleep(.6)


p = start('https://example.com/')
try:
    time.sleep(4)
    u.SetWindowPos(C.c_void_p(win()), None, 60, 40, 0, 0, 0x15)
    time.sleep(.5)
    press(30, 96)
    menu = dialogs('#32768')[0]
    first, last = ends(menu)
    r = W.RECT()
    u.GetWindowRect(C.c_void_p(menu), C.byref(r))
    check('opens at the top, below the bar, at most 16 rows', first == 0 and 12 <= last < 16 and r.top > 96 + 40, first, last, r.top, r.bottom - r.top)
    wheel(menu, -120)
    down = ends(menu)[0]
    check('one notch down', 0 < down < 10, *ends(menu))
    shot(os.path.join(out, 'down.png'), menu)
    wheel(menu, 120)
    check('and back', ends(menu)[0] == 0, *ends(menu))
    wheel(menu, -30, 4)
    check('small bits of a touchpad add up', ends(menu)[0] == down, *ends(menu))
    wheel(menu, -120, 60)
    check('to the last item', ends(menu)[1] == COUNT, *ends(menu))
    shot(os.path.join(out, 'end.png'), menu)
    wheel(menu, 120, 60)
    check('up to the first', ends(menu)[0] == 0, *ends(menu))
    check('still open', len(dialogs('#32768')) == 1)
    u.SendMessageW(menu, 0x1E5, 0, 0)  # choose it and open it; Windows looks at the real mouse for a click
    u.PostMessageW(menu, 0x1E3, 0, 0)
    time.sleep(.8)
    inner = [m for m in dialogs('#32768') if m != menu]
    check('the folder inside opens', len(inner) == 1)
    wheel(inner[0], -120)
    check('and scrolls, not the one around it', ends(inner[0])[0] == down and ends(menu)[0] == 0, *ends(inner[0]))
    wheel(menu, -120)
    check('the one around it scrolls too', ends(menu)[0] == down, *ends(menu))
    for _ in range(3):
        key(27)
        time.sleep(.3)
    press(-22, 58)
    menu = dialogs('#32768')[0]
    was = ends(menu)
    wheel(menu, -120)
    check('a menu that fits stays as it is', ends(menu) == was and len(dialogs('#32768')) == 1, *was)
    ratio = lambda: float(js('https://example.com', 'devicePixelRatio') or 0)
    o, h = W.POINT(), u.SendMessageW(menu, 0x1E1, 0, 0)
    u.ClientToScreen(C.c_void_p(menu), C.byref(o))
    zoom = next(i for i in range(40) if spoken(h, i).startswith('Zoom'))
    at = W.RECT()
    u.GetMenuItemRect(None, h, zoom, C.byref(at))
    was = ratio()
    for what, aside, fits in (('+', 48 + 1 + 18, lambda n: n > was), ('-', 48 + 1 + 36 + 52 + 18, lambda n: n == was)):
        for msg in (0x201, 0x202):
            u.PostMessageW(menu, msg, 1, at.top - o.y + 10 << 16 | at.right - o.x - aside)
        time.sleep(.8)
        now = ratio()
        check(f'zoom {what} in the menu works and keeps it open', fits(now) and len(dialogs('#32768')) == 1, was, now)
    key(27)
    time.sleep(.3)
    print('exit', stop(p))
finally:
    if p.poll() is None:
        p.kill()
assert before or not wrong, wrong
