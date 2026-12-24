"""python cards.py path\\to\\aqualite.exe   Questions are cards in Aqualite's own look. Run it where nobody works."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-cards')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
from window import *

YES, NO, EDIT, RULE = 1, 2, 10, 11
ENTER, ESC, TAB = 13, 27, 9
u.GetDlgItem.restype = C.c_void_p
u.GetDlgItem.argtypes = [C.c_void_p, C.c_int]


def command(words):
    edit = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(edit, msg, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    key(ENTER, edit)


def card(picture=None):
    for _ in range(50):
        if dialogs():
            break
        time.sleep(.1)
    time.sleep(.4)
    assert len(dialogs()) == 1, f'{len(dialogs())} cards'
    d = dialogs()[0]
    if picture:
        shot(os.path.join(out, picture + theme + '.png'), d)
    return d


def item(d, id):
    return u.GetDlgItem(d, id)


def default(d):
    return u.SendMessageW(d, 0x400, 0, 0) & 0xffff


def gone():
    time.sleep(.6)
    assert not dialogs(), 'the card is still there'


for theme in ('0', '7'):
    for f in ('tabs.txt', 'store.txt'):
        if os.path.exists(os.path.join(D, f)):
            os.remove(os.path.join(D, f))
    open(os.path.join(D, 'settings.txt'), 'w').write(f'update\t0\ntheme\t{theme}\naskclose\t1\n')
    p = start('https://example.com/')
    time.sleep(4)

    # typing: Enter saves, Esc doesn't, and what doesn't fit can't be saved
    command('Name this window')
    d = card('name')
    e = item(d, EDIT)
    for c in 'Work':
        u.PostMessageW(e, 0x102, ord(c), 0)
    time.sleep(.3)
    key(ENTER, e)
    gone()
    assert 'Work' in text(win()), text(win())
    command('Name this window')
    d = card()
    assert text(item(d, EDIT)) == 'Work', 'the old name is not there'
    key(TAB, item(d, EDIT))
    time.sleep(.2)
    assert default(d) == YES
    key(ESC, item(d, EDIT))
    gone()
    command('Bookmark all tabs')
    d = card()
    b = C.create_unicode_buffer(' ')
    u.SendMessageW(item(d, EDIT), 0xC, 0, C.addressof(b))
    time.sleep(.3)
    assert text(item(d, RULE)) and not u.IsWindowEnabled(C.c_void_p(item(d, YES))), 'an empty name can be saved'
    shot(os.path.join(out, f'rule{theme}.png'), d)
    key(ESC, item(d, EDIT))
    gone()

    # two buttons: the safe one has Enter
    command('About this page')
    d = card('info')
    assert default(d) == NO
    key(ENTER, item(d, NO))
    gone()
    key(0x74)  # nothing is stuck
    command('New tab')
    time.sleep(1)
    u.PostMessageW(win(), 0x10, 0, 0)
    d = card()
    key(ENTER, item(d, NO))
    gone()
    assert win(), 'Enter closed the window'
    u.PostMessageW(win(), 0x10, 0, 0)
    d = card()
    u.PostMessageW(item(d, YES), 0x200, 0, 0x50005)  # the mouse on the first button
    time.sleep(.4)
    assert default(d) == YES
    shot(os.path.join(out, f'close{theme}.png'), d)
    shot(os.path.join(out, f'window{theme}.png'))
    r, w = W.RECT(), W.RECT()
    u.GetWindowRect(C.c_void_p(d), C.byref(r)); u.GetWindowRect(C.c_void_p(win()), C.byref(w))
    assert w.left < r.left and r.right < w.right and w.top < r.top < r.bottom < w.bottom, 'the card is outside the window'
    key(ENTER, item(d, YES))
    assert p.wait(20) == 0
    time.sleep(1)
print('ok, pictures in', out)
