"""python star.py path\\to\\aqualite.exe   The star asks before it removes a bookmark. Run it where nobody works."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-star')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
from window import *

URL = 'https://example.com/'


def star():
    click(-221, 58)
    time.sleep(.05)
    click(-221, 58, 0x202)
    time.sleep(1)


def marked():
    f = os.path.join(D, 'bookmarks.txt')
    return os.path.exists(f) and URL in open(f, encoding='utf8').read()


def cards():
    """The card under the star is a list box inside the window."""
    return [c for c in children(name='ListBox') if text(c) == 'Remove this bookmark?' and u.IsWindowVisible(C.c_void_p(c))]


def asks():
    assert len(cards()) == 1 and not dialogs() and not dialogs('#32768'), 'no card, or a Windows box or menu'
    assert marked(), 'removed before the answer'
    return cards()[0]


def keys(*all):
    c = asks()
    for k in all:
        key(k, c)
        time.sleep(.2)
    time.sleep(.5)
    assert not cards(), 'the card is still there'


def button(x):
    """At 100% scaling: 70 is Remove, 200 is Keep."""
    c, s = asks(), u.GetDpiForWindow(C.c_void_p(win())) / 96
    at = int(80 * s) << 16 | int(x * s)
    for msg in (0x200, 0x201, 0x202):
        u.PostMessageW(c, msg, 0, at)
    time.sleep(.7)
    assert not cards(), 'the card is still there'


ENTER, ESC, TAB, LEFT, RIGHT = 13, 27, 9, 0x25, 0x27
for theme in ('0', '7'):
    for f in ('bookmarks.txt', 'tabs.txt'):
        if os.path.exists(os.path.join(D, f)):
            os.remove(os.path.join(D, f))
    open(os.path.join(D, 'settings.txt'), 'w').write(f'update\t0\ntheme\t{theme}\n')
    p = start(URL)
    time.sleep(4)
    star()
    assert marked() and not cards(), 'adding must not ask'
    star()
    shot(os.path.join(out, f'window{theme}.png'))
    r, c, s = W.RECT(), W.RECT(), u.GetDpiForWindow(C.c_void_p(win())) / 96
    u.GetWindowRect(C.c_void_p(asks()), C.byref(r)); u.GetClientRect(C.c_void_p(win()), C.byref(c))
    here = W.POINT(int(c.right - 221 * s), 0)
    u.ClientToScreen(C.c_void_p(win()), C.byref(here))
    assert abs((r.left + r.right) // 2 - here.x) < 6 * s, 'the card is not under the star'
    key(LEFT, asks())
    time.sleep(.4)
    shot(os.path.join(out, f'chosen{theme}.png'))
    keys(ESC)
    assert marked(), 'Esc removed it'
    if theme == '0':
        for what in ([ENTER], [LEFT, RIGHT, ENTER], [TAB, TAB, 32]):
            star()
            keys(*what)
            assert marked(), f'{what} removed it'
        star()
        button(200)
        assert marked(), 'Keep removed it'
        star()
        asks()
        star()
        assert marked() and not cards(), 'a second click on the star closes it'
        star()
        asks()
        click(-600, 58)
        time.sleep(.5)
        assert marked() and not cards(), 'a click elsewhere closes it'
        edit = children(name='Edit')[0]
        for c in '> Bookmark this page':
            u.PostMessageW(edit, 0x102, ord(c), 0)
        time.sleep(.7)
        key(ENTER, edit)
        time.sleep(1)
        keys(LEFT, ENTER)
        assert not marked(), 'Left and Enter did not remove it'
        star()
        assert marked() and not cards(), 'the star works again'
    star()
    button(70)
    assert not marked(), 'Remove did not remove it'
    assert stop(p) == 0
    time.sleep(1)
print('ok, pictures in', out)
