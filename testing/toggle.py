"""python toggle.py path\\to\\aqualite.exe   A second click on a button with a menu closes the menu. Run it where nobody works:
the menus are real ones. `rows`: the same on our own pages. `shield`: a middle click on the shield.
`--before`: only say what happens, for a build without the fix."""
import os, shutil, sys, tempfile, time
part = next((a for a in sys.argv[2:] if a[0] != '-'), 'buttons')
out = os.path.join(tempfile.gettempdir(), 'aqualite-toggle-' + part)
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\nbar\t1\n')
open(os.path.join(out, 'bookmarks.txt'), 'w').write('https://a.com/\tOne\t0\tStuff\nhttps://b.com/\tTwo\t0\tStuff\n' + ('https://c.com/\tThree\n' if part == 'rows' else ''))
from window import *

before, wrong = '--before' in sys.argv, []


def press(x, y=58, down=0x201, hold=.05):
    click(x, y, down)
    time.sleep(hold)
    click(x, y, 0x202)
    time.sleep(.45)


def menus():
    return dialogs('#32768') + dialogs('Aqualite extensions')


def check(what, want):
    n = len(menus())
    print('ok   ' if n == want else 'WRONG', what, n)
    if n != want:
        wrong.append(what)


def close():
    for _ in range(4):
        if menus():
            key(27, next((children(h, 'ListBox')[0] for h in dialogs('Aqualite extensions')), None))
            time.sleep(.3)


def buttons():
    BUTTONS = {'settings': (-22, 58), 'adblock': (-188, 58), 'extensions': (-58, 58), 'site': (143, 58), 'bookmark folder': (30, 96)}
    for name, at in BUTTONS.items():
        press(*at)
        check(name + ' opens', 1)
        if '--pictures' in sys.argv:
            shot(os.path.join(out, name + '.png'))
        press(*at)
        check(name + ' closes', 0)
        close()
        press(*at)
        check(name + ' opens again', 1)
        press(*at, down=0x203)
        check(name + ' closes on a fast second click', 0)
        close()
        press(*at)
        press(*at, hold=.5)
        check(name + ' closes on a slow click', 0)
        close()
    press(-22)
    press(-188)
    check('from settings to adblock in one click', 1)
    close()
    press(-22)
    close()
    press(-22)
    check('opens after Esc', 1)
    close()


def command(name):
    e = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(e, msg, 0, 0x50005)
    u.SendMessageW(e, 0xB1, 0, -1)
    time.sleep(.3)
    for c in '> ' + name:
        u.PostMessageW(e, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, e)
    time.sleep(1)


def row(word):
    """The list of our own pages, and where the row that starts with this is on it."""
    for h in children(name='ListBox'):
        if not u.IsWindowVisible(C.c_void_p(h)):
            continue
        for i in range(u.SendMessageW(h, 0x18B, 0, 0)):
            b, r = C.create_unicode_buffer(3000), W.RECT()
            u.SendMessageW(h, 0x189, i, C.addressof(b))
            if b.value.startswith(word):
                u.SendMessageW(h, 0x198, i, C.addressof(r))
                return h, r
    raise AssertionError('no row ' + word + ' in ' + text(win()))


def rows():
    for page, word, aside in (('Settings', 'Search engine', 30), ('Bookmarks', 'Three', 15)):
        command(page)
        if page == 'Settings':
            section('Search engine')
        h, r = row(word)
        s = u.GetDpiForWindow(C.c_void_p(win())) / 96

        def tap(down=0x201, hold=.05, y=None):
            at = (y or (r.top + r.bottom) // 2) << 16 | int(r.right - aside * s)
            u.PostMessageW(h, down, 1, at)
            time.sleep(hold)
            u.PostMessageW(h, 0x202, 0, at)
            time.sleep(.45)
        for what, how in (('second click', {}), ('fast second click', {'down': 0x203}), ('slow second click', {'hold': .5})):
            tap()
            check(f'{word} opens', 1)
            tap(**how)
            check(f'{word} closes on a {what}', 0)
            close()


def shield():
    notices = lambda: ' '.join(text(c) for c in children() if u.IsWindowVisible(C.c_void_p(c)))
    for want in ('Ads are allowed on example.com', 'Ads are blocked on example.com'):
        for msg in (0x207, 0x208):
            click(-188, 58, msg)
        time.sleep(1.5)
        said = notices()
        print('ok   ' if want in said else 'WRONG', want)
        if want not in said:
            wrong.append((want, said))
    check('no menu', 0)


p = start('https://example.com/')
try:
    time.sleep(4)
    # on the screen of the desktop it runs on, or Windows moves the menus away from their buttons
    u.SetWindowPos(C.c_void_p(win()), None, 60, 40, 0, 0, 0x15)
    time.sleep(.5)
    {'buttons': buttons, 'rows': rows, 'shield': shield}[part]()
    print('exit', stop(p))
finally:
    if p.poll() is None:
        p.kill()
assert before or not wrong, wrong
