"""python colours.py path\\to\\aqualite.exe   Own colours, how solid the window is, and what both leave of the theme. Run it on a desktop of its own."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-colours')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
import window
from window import *

YES, NO, EDIT, RULE = 1, 2, 10, 11
u.GetDlgItem.restype = C.c_void_p
u.GetDlgItem.argtypes = [C.c_void_p, C.c_int]
u.GetWindowLongPtrW.restype = C.c_ssize_t
u.GetWindowLongPtrW.argtypes = [C.c_void_p, C.c_int]


def write(**kw):
    with open(os.path.join(D, 'settings.txt'), 'w') as f:
        f.writelines(f'{k}\t{v}\n' for k, v in dict(update=0, restore=0, askclose=0, **kw).items())


def kept():
    with open(os.path.join(D, 'settings.txt'), encoding='utf8') as f:
        return dict(l.rstrip('\n').split('\t')[:2] for l in f if '\t' in l)


def command(words):
    edit = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(edit, msg, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    rest()
    key(13, edit)
    rest()


def look_for(words):
    e = [c for c in children(name='Edit') if u.IsWindowVisible(C.c_void_p(c))][-1]
    b = C.create_unicode_buffer(words)
    u.SendMessageW(e, 0xC, 0, C.addressof(b))
    rest()
    return [c for c in children(name='ListBox') if u.IsWindowVisible(C.c_void_p(c))][0]


def rows(l):
    out = []
    for i in range(u.SendMessageW(l, 0x18B, 0, 0)):
        b, r = C.create_unicode_buffer(500), W.RECT()
        u.SendMessageW(l, 0x189, i, C.addressof(b))
        u.SendMessageW(l, 0x198, i, C.addressof(r))
        out.append((b.value, r))
    return out


def find(words, title=None):
    """Look for a setting and press the first one that is found, or the one that is called `title`."""
    l = look_for(words)
    all = rows(l)
    r = all[1][1] if title is None else next((r for t, r in all if t.startswith(title)), None)
    assert r and r.bottom > r.top, f'no such setting: {words} {title}, only {[t for t, _ in all]}'
    at = (r.top + r.bottom) // 2 << 16 | (r.left + r.right) // 2
    for msg in (0x200, 0x201, 0x202):
        u.PostMessageW(l, msg, msg == 0x201, at)
        time.sleep(.1)


def choose(arrow):
    """In the menu that comes up."""
    d = card('#32768')
    key(arrow, d); time.sleep(.2); key(13, d)


def card(name='#32770'):
    for _ in range(50):
        if dialogs(name):
            rest()
            return dialogs(name)[0]
        time.sleep(.1)
    raise AssertionError('no ' + name)


def item(d, id):
    return u.GetDlgItem(d, id)


def put(d, words):
    b = C.create_unicode_buffer(words)
    u.SendMessageW(item(d, EDIT), 0xC, 0, C.addressof(b))
    u.PostMessageW(d, 0x111, 0x300 << 16 | EDIT, item(d, EDIT))
    rest()


def colour(x, y):
    """Of the window at this place."""
    p = os.path.join(out, 'now.png')
    shot(p); time.sleep(.2); shot(p)
    return '#%02x%02x%02x' % Image.open(p).getpixel((x, y))


def alpha():
    if not u.GetWindowLongPtrW(win(), -20) & 0x80000:
        return 255
    a, key_, flags = C.c_ubyte(), W.DWORD(), W.DWORD()
    assert u.GetLayeredWindowAttributes(C.c_void_p(win()), C.byref(key_), C.byref(a), C.byref(flags))
    return a.value


# what older versions kept means the same, and costs nothing
write(theme=13, accent=9)
p = start()
rest()
assert alpha() == 255, alpha()
command('Settings')
shot(os.path.join(out, 'before.png'))
assert kept()['theme'] == '13' and kept()['accent'] == '9', kept()

# the mouse and the box pick a colour, and the window shows it before it is kept
BAR = (12, 60)
was = colour(*BAR)
find('background colour')
d = card()
shot(os.path.join(out, 'card.png'), d)
put(d, '#1d2b53')
shot(os.path.join(out, 'card-blue.png'), d)
assert colour(*BAR) == '#1d2b53', colour(*BAR)
assert 'owncolour' not in kept()
u.PostMessageW(d, 0x201, 1, 120 << 16 | 250)
u.PostMessageW(d, 0x200, 1, 130 << 16 | 300)
u.PostMessageW(d, 0x202, 0, 130 << 16 | 300)
rest()
picked = text(item(d, EDIT))
shot(os.path.join(out, 'card-picked.png'), d)
assert picked != '#1d2b53' and len(picked) == 7, picked
put(d, 'blue')
assert text(item(d, RULE)) and not u.IsWindowEnabled(C.c_void_p(item(d, YES))), 'anything can be typed'
put(d, '#808080')
assert 'Adjusted' in text(item(d, RULE)), text(item(d, RULE))
key(27, item(d, EDIT))
time.sleep(.6)
assert colour(*BAR) == was and 'owncolour' not in kept(), (colour(*BAR), was)

find('background colour')
d = card()
put(d, '1D2B53')
key(13, item(d, EDIT))
rest()
assert kept()['owncolour'] == '#1d2b53' and colour(*BAR) == '#1d2b53', kept()
shot(os.path.join(out, 'blue.png'))

# an accent of one's own is one of the accents
find('accent', 'Your own')
d = card()
put(d, '#ffb040')
key(13, item(d, EDIT))
rest()
assert kept()['ownaccent'] == '#ffb040' and kept()['accent'] == '10', kept()

# another theme takes the place of the colours, and Undo brings them back
find('theme colours of the window', 'Dark')
rest()
assert kept()['theme'] == '0' and not kept().get('owncolour') and kept()['ownaccent'] == '#ffb040', kept()
u.PostMessageW(next(c for c in children() if 'made way' in text(c)), 0xF5, 0, 0)
rest()
assert kept()['theme'] == '13' and kept()['owncolour'] == '#1d2b53' and colour(*BAR) == '#1d2b53', kept()
command('Settings')
find('takes reset')
rest()
assert not kept().get('owncolour') and colour(*BAR) == was, kept()
shot(os.path.join(out, 'reset.png'))
assert stop(p) == 0

# how solid the window is
write(theme=0, opacity=4, corners=2, owncolour='#f4e8d0', owntabs='#c06030', owntext='#402010')
p = start()
rest()
assert alpha() == 204, alpha()
shot(os.path.join(out, 'home-sand.png'))
command('Settings')
shot(os.path.join(out, 'square.png'))
command('See-through window')
assert alpha() == 185, alpha()
command('See-through window')
assert alpha() == 204, alpha()
command('Full screen')
rest()
assert alpha() == 255, alpha()
u.PostMessageW(win(), 0x100, 0x7A, 0)
rest()
assert alpha() == 204, alpha()

# the slider follows the mouse and the arrow keys, and what is chosen says so
command('Settings')
l = look_for('opacity')
r = next(r for t, r in rows(l) if t.startswith('Window opacity'))
at = lambda x: (r.top + r.bottom) // 2 << 16 | x
seen = []
for msg, x in ((0x201, r.right - 74), (0x200, (r.left + r.right) // 2), (0x200, r.left)):
    u.PostMessageW(l, msg, 1, at(x))
    rest()
    seen.append(alpha())
time.sleep(.5)
assert kept()['opacity'] == '4', kept()['opacity']  # saved when the mouse lets go
u.PostMessageW(l, 0x202, 0, at(r.left))
u.PostMessageW(l, 0x200, 0, at(r.right - 74))  # not held any more
time.sleep(.3)
assert kept()['opacity'] == '8', kept()['opacity']
assert seen[0] == 255 and seen[2] == alpha() == 127 <= seen[1] < 255, (seen, alpha())
key(0x27, l)
rest()
assert alpha() == 153 and kept()['opacity'] == '7', (alpha(), kept()['opacity'])
assert [t for t, _ in rows(look_for('corners')) if t.endswith('chosen')] == ['Square corners, Corners, chosen']
assert stop(p) == 0

# a look is kept under a name, put on again, renamed and removed
themes = lambda: [l.rstrip('\n').split('\t') for l in open(os.path.join(out, 'themes.txt'), encoding='utf8')]
write(theme=3, opacity=2, corners=1, owncolour='#1d2b53', owntext='#ffffff')
p = start()
rest()
command('Settings')


def name_it(name):
    d = card()
    put(d, name)
    key(13, item(d, EDIT))
    rest()


def quiet():
    """Saving a theme says nothing."""
    said = [text(c) for c in children() if u.IsWindowVisible(C.c_void_p(c)) and 'Undo, button' in text(c)]
    assert not said, said


find('save this look')
name_it('Night \u05dc\u05d9\u05dc\u05d4')
quiet()
LOOK = 'theme=3 accent=0 opacity=2 corners=1 owncolour=#1d2b53 owntext=#ffffff'
assert themes() == [['Night \u05dc\u05d9\u05dc\u05d4', LOOK]], themes()
chosen = lambda: [t for t, _ in rows(look_for('theme colours of the window')) if t.endswith('chosen')]
assert chosen() == ['Night \u05dc\u05d9\u05dc\u05d4, Your theme, chosen'], chosen()
find('theme colours of the window', 'Mint')
rest()
assert kept()['theme'] == '9' and not kept().get('owncolour') and colour(*BAR) != '#1d2b53', kept()
find('saved', 'Night')
rest()
now = kept()
assert (now['theme'], now['opacity'], now['corners'], now['owncolour'], now['owntext']) == ('3', '2', '1', '#1d2b53', '#ffffff'), now
assert colour(*BAR) == '#1d2b53' and alpha() == 229, (colour(*BAR), alpha())
look_for('')
shot(os.path.join(out, 'saved.png'))

# colours that were not kept can come back
find('background colour')
name_it('#402020')
find('saved', 'Night')
rest()
assert kept()['owncolour'] == '#1d2b53'
u.PostMessageW(next(c for c in children() if 'made way' in text(c)), 0xF5, 0, 0)
rest()
assert kept()['owncolour'] == '#402020', kept()

# the same name again changes it, whatever the capitals
find('save this look')
name_it('NIGHT \u05dc\u05d9\u05dc\u05d4')
assert len(themes()) == 1 and '#402020' in themes()[0][1], themes()
quiet()
find('theme colours of the window', 'Dark')
rest()
find('save this look')
name_it('Plain')


def menu_of(title, downs):
    l = look_for('saved')
    r = next(r for t, r in rows(l) if t.startswith(title))
    u.PostMessageW(l, 0x205, 0, (r.top + r.bottom) // 2 << 16 | (r.left + r.right) // 2)
    d = card('#32768')
    for _ in range(downs):
        key(0x28, d)
        time.sleep(.1)
    key(13, d)


menu_of('Plain', 1)
name_it('night \u05dc\u05d9\u05dc\u05d4')  # taken
assert [t[0] for t in themes()] == ['Night \u05dc\u05d9\u05dc\u05d4', 'Plain'], themes()
menu_of('Plain', 1)
name_it('Day')
assert [t[0] for t in themes()] == ['Night \u05dc\u05d9\u05dc\u05d4', 'Day'], themes()
menu_of('Night', 3)
rest()
assert [t[0] for t in themes()] == ['Day'], themes()
u.PostMessageW(next(c for c in children() if 'Removed' in text(c)), 0xF5, 0, 0)
rest()
assert len(themes()) == 2, themes()

# saving from the menu, and an older Undo doesn't take away what was saved after it
now = themes()[0][1]
menu_of('Day', 2)
rest()
assert themes()[1][1] != now and 'theme=0' in themes()[1][1], themes()
quiet()
menu_of('Night', 3)
rest()
find('save this look')
name_it('Late')
quiet()
u.PostMessageW(next(c for c in children() if 'Removed' in text(c)), 0xF5, 0, 0)
rest()
assert [t[0] for t in themes()] == ['Day', 'Late'], themes()
assert stop(p) == 0

# the picture of the home page shows as much as was chosen, also right after a change, and a second window follows
Image.new('RGB', (64, 64), '#ff0000').save(os.path.join(out, 'red.png'))
write(theme=0, backdrop=os.path.join(out, 'red.png'), picture=1)
p = start()
rest()
faint = int(colour(100, 600)[1:3], 16)
command('New window')
rest()
both = windows()
assert len(both) == 2, both
command('Settings')
find('strength picture')
choose(0x26)  # "Full"
rest()
find('background colour')
d = card()
put(d, '#1d2b53')
key(13, item(d, EDIT))
rest()
seen = []
for window.at in both:
    seen.append((colour(*BAR), alpha()))
    shot(os.path.join(out, f'two{len(seen)}.png'))
    if not text(win()).startswith('Settings'):
        full = int(colour(100, 600)[1:3], 16)
assert seen == [('#1d2b53', 255)] * 2, seen
assert faint < 110 and full > 240, (faint, full)
for h in both:
    u.PostMessageW(h, 0x10, 0, 0)
assert p.wait(20) == 0
window.at = None

# a private window has the same colours, and a tab strip of its own
write(theme=0, owncolour='#1d2b53')
window.kind = 'private '
p = start('--private')
rest()
assert colour(*BAR) == '#1d2b53' and colour(600, 20) == '#2a1f42', (colour(*BAR), colour(600, 20))
shot(os.path.join(out, 'private.png'))
assert stop(p) == 0
print('ok, pictures in', out)
