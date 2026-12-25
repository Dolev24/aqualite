"""python realwheel.py path\\to\\aqualite.exe   A real wheel, not posted messages, over an open folder. It takes the mouse and the screen for some
seconds: only with a yes of who works there."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-realwheel')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out, exist_ok=True)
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


def real(flag, by=0):
    u.mouse_event(flag, 0, 0, C.c_ulong(by & 0xffffffff), 0)


home = W.POINT()
u.GetCursorPos(C.byref(home))
p = start('https://example.com/')
try:
    time.sleep(3)
    x, y = (int(n) for n in os.environ.get('AT', '60,40').split(','))  # where the start of the bookmarks bar isn't covered
    u.SetWindowPos(C.c_void_p(win()), None, x, y, 0, 0, 0x15)
    time.sleep(.3)
    at = W.POINT(30, 96)
    u.ClientToScreen(C.c_void_p(win()), C.byref(at))
    # above the others for this moment, so that the click can't land in another program
    u.SetWindowPos(C.c_void_p(win()), C.c_void_p(-1), 0, 0, 0, 0, 0x13)
    u.SetCursorPos(at.x, at.y)
    time.sleep(.2)
    u.WindowFromPoint.restype = u.GetAncestor.restype = C.c_void_p
    u.WindowFromPoint.argtypes, u.GetAncestor.argtypes = [W.POINT], [C.c_void_p, W.UINT]
    there = u.GetAncestor(u.WindowFromPoint(at), 2)
    r = W.RECT()
    u.GetWindowRect(C.c_void_p(win()), C.byref(r))
    assert there == win(), ('something else is there', class_of(there)[:30], (at.x, at.y), (r.left, r.top, r.right, r.bottom))
    real(2)
    real(4)
    time.sleep(.6)
    menu = dialogs('#32768')[0]
    r = W.RECT()
    u.GetWindowRect(C.c_void_p(menu), C.byref(r))
    u.SetCursorPos(r.left + 80, r.top + 200)
    time.sleep(.2)
    was = ends(menu)
    real(0x800, -120)
    time.sleep(.4)
    check('a real notch down scrolls three rows', ends(menu)[0] == was[0] + 3, was, ends(menu))
    real(0x800, 120)
    time.sleep(.4)
    check('and back', ends(menu) == was, ends(menu))
    check('still open', len(dialogs('#32768')) == 1)
    key(27)
    time.sleep(.2)
finally:
    u.SetCursorPos(home.x, home.y)
    try:
        stop(p)
    finally:
        if p.poll() is None:
            p.kill()
assert not wrong, wrong
