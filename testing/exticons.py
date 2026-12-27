"""python exticons.py path\\to\\aqualite.exe   The icons of extensions, on their page and in the list under the button: the right size, a puzzle
piece where there is none or where the path leads out of the folder, and a new one after an update.
Needs a debug build (AQUALITE_DPI pretends a scaling) and a desktop of its own. All parts run at once.
Pictures are left in Temp, in aqualite-exticons."""
import base64, hashlib, json, os, shutil, subprocess, sys, tempfile, time

HOME = os.path.join(tempfile.gettempdir(), 'aqualite-exticons')
PARTS = {'dark-100': (96, ''), 'light-100': (96, 'theme\t7\n'), 'dark-150': (144, ''), 'light-150': (144, 'theme\t7\n'), 'remove': (96, '')}
if len(sys.argv) < 3:
    runs = [subprocess.Popen([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) for name in PARTS]
    wrong = sum([r.wait() != 0 for r in runs])
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
dpi, settings = PARTS[name]
out = os.path.join(HOME, name)
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none', AQUALITE_DPI=str(dpi))
os.environ.pop('AQUALITE_PORT', None)
from window import *
from PIL import ImageDraw

RED, GREEN, BLUE, PINK, CYAN, ORANGE = (230, 30, 30), (20, 200, 40), (40, 90, 250), (240, 40, 200), (20, 210, 230), (250, 150, 20)
px = lambda v: v * dpi // 96
failed = []


def check(what, ok, got=''):
    print('ok   ' if ok else 'WRONG', f'{name}: {what}', '' if ok else got, flush=True)
    failed.extend([] if ok else [what])


def icon(path, size, colour, kind='PNG'):
    """A round one, so that what is behind it has to show in the corners."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    pic = Image.new('RGBA', (size, size))
    ImageDraw.Draw(pic).ellipse((0, 0, size - 1, size - 1), fill=colour + (255,))
    pic.save(path, kind, **({'sizes': [(size, size)]} if kind == 'ICO' else {}))


def extension(folder, title, **more):
    folder = os.path.join(out, 'ext', folder)
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, 'manifest.json'), 'w', encoding='utf8') as f:
        json.dump(dict(manifest_version=3, name=title, version='1.0') | more, f)
    with open(os.path.join(folder, 'p.html'), 'w') as f:
        f.write('pop-up')
    return folder


KEY = base64.b64encode(b'A key that belongs to nobody, only for the test extension of Aqualite' * 4).decode()
ID = ''.join(chr(97 + int(c, 16)) for c in hashlib.sha256(base64.b64decode(KEY)).hexdigest()[:32])
pop = dict(default_popup='p.html')
LONG = 'A very long name of an extension that goes on and on until there is no room left for it'
sizes = extension('sizes', 'Four sizes', key=KEY, action=pop, icons={'16': 'i/16.png', '32': '/i/32.png', '128': './i/128.png'})
for size, colour in ((16, RED), (32, GREEN), (128, BLUE)):
    icon(os.path.join(sizes, 'i', f'{size}.png'), size, colour)
icon(os.path.join(extension('one', LONG, action=pop | {'default_icon': 'a.png'}), 'a.png'), 48, PINK)
icon(os.path.join(extension('off', 'תוסף עם שם בעברית', action=pop, icons={'48': 'a.ico'}), 'a.ico'), 48, ORANGE, 'ICO')
second = extension('second', 'Broken, then good', action=pop, icons={'16': 'gone.png', '32': 'text.png', '48': 'a.png'})
icon(os.path.join(second, 'a.png'), 48, CYAN)
with open(os.path.join(second, 'text.png'), 'w') as f:
    f.write('not a picture')
icon(os.path.join(out, 'ext', 'outside.png'), 48, RED)
extension('leaves', 'Leaves its folder', action=pop, icons={'16': '../outside.png', '48': os.path.join(out, 'ext', 'outside.png')})
with open(os.path.join(extension('drawn', 'Only a drawing', action=pop, icons={'48': 'a.svg'}), 'a.svg'), 'w') as f:
    f.write('<svg xmlns="http://www.w3.org/2000/svg"><rect width="48" height="48" fill="red"/></svg>')
extension('none', 'No icon')
ALL = [('sizes', ID, 'Four sizes'), ('one', 'b' * 32, LONG), ('off', 'c' * 32, 'תוסף עם שם בעברית'), ('second', 'd' * 32, 'Broken, then good'),
       ('leaves', 'e' * 32, 'Leaves its folder'), ('drawn', 'f' * 32, 'Only a drawing'), ('none', 'g' * 32, 'No icon')]
with open(os.path.join(out, 'extensions.txt'), 'w', encoding='utf8') as f:
    f.writelines(f"{i}\t{'!' if d == 'off' else ''}{os.path.join(out, 'ext', d)}|{t}\n" for d, i, t in ALL)
with open(os.path.join(out, 'settings.txt'), 'w', encoding='utf8') as f:
    f.write('update\t0\nrestore\t0\nextupdate\t0\n' + settings)


def command(what):
    e = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(e, msg, 0, 0x50005)
    u.SendMessageW(e, 0xB1, 0, -1)
    time.sleep(.3)
    for c in '> ' + what:
        u.PostMessageW(e, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, e)
    time.sleep(.7)
    rest()


def rows():
    """The list of our own pages, and where each of its rows is, by its words."""
    h = next(h for h in children(name='ListBox') if u.IsWindowVisible(C.c_void_p(h)))
    all = {}
    for i in range(u.SendMessageW(h, 0x18B, 0, 0)):
        b, r = C.create_unicode_buffer(3000), W.RECT()
        u.SendMessageW(h, 0x189, i, C.addressof(b))
        u.SendMessageW(h, 0x198, i, C.addressof(r))
        all[b.value] = r
    return h, all


def near(a, b):
    return sum(abs(x - y) for x, y in zip(a, b)) < 24


def points(pic):
    b = pic.convert('RGB').tobytes()
    return list(zip(b[::3], b[1::3], b[2::3]))


def colours(pic):
    """Which of ours are in it, by how many points."""
    dots = points(pic)
    named = dict(red=RED, green=GREEN, blue=BLUE, pink=PINK, cyan=CYAN, orange=ORANGE)
    return {n: k for n, c in named.items() if (k := sum(near(p, c) for p in dots)) > 20}


def page(file):
    """What stands in the small square in front of each extension."""
    h, all = rows()
    path, seen, o, w = os.path.join(out, file + '.png'), {}, W.POINT(), W.RECT()
    shot(path)
    u.ClientToScreen(C.c_void_p(h), C.byref(o))
    u.GetWindowRect(C.c_void_p(win()), C.byref(w))
    pic, left, top = Image.open(path), o.x - w.left, o.y - w.top
    for folder, _, title in ALL:
        r = next((r for t, r in all.items() if t.startswith(title)), None)
        if r:
            x, y = left + r.left + px(12), top + (r.top + r.bottom - px(28)) // 2
            seen[folder] = pic.crop((x, y, x + px(28), y + px(28)))
    return seen


def menu_shot(file):
    r = W.RECT()
    u.GetClientRect(C.c_void_p(win()), C.byref(r))
    at = px(58) << 16 | (r.right - px(58))
    for msg in (0x201, 0x202):
        u.PostMessageW(win(), msg, 1, at)
    end = time.time() + 8
    while not dialogs('Aqualite extensions') and time.time() < end:
        time.sleep(.05)
    time.sleep(.4)
    path = os.path.join(out, file + '.png')
    box = dialogs('Aqualite extensions')[0]
    shot(path, box)
    key(27, children(box, 'ListBox')[0])
    time.sleep(.4)
    return Image.open(path)


def looks():
    command('Extensions')
    seen = page('page')
    check('every extension is there', len(seen) == len(ALL), list(seen))
    has = {f: list(colours(p)) for f, p in seen.items()}
    want = dict(sizes=['green'], one=['pink'], off=['orange'], second=['cyan'], leaves=[], drawn=[], none=[])
    check('each has its own icon in the right size', has == want, has)
    check('the others have the same puzzle piece', len({seen[f].tobytes() for f in ('leaves', 'drawn', 'none')}) == 1 and len(set(points(seen['none']))) > 5)
    got = colours(menu_shot('menu'))
    check('the list has them too', set(got) == {'green', 'pink', 'cyan', 'orange'}, got)

    # an update brings another icon under the same name, and another one loses its icon
    icon(os.path.join(sizes, 'i', '16.png'), 16, CYAN)
    icon(os.path.join(sizes, 'i', '32.png'), 32, CYAN)
    shutil.rmtree(os.path.join(out, 'ext', 'one'))
    # nothing was added here, so what a change of the theme does too: all pictures are read again
    u.SendMessageW(win(), 0x1A, 0, 0)
    rest()
    got = colours(menu_shot('menu-after'))
    check('the list shows the new one after an update', set(got) == {'cyan', 'orange'}, got)
    command('Settings')
    command('Extensions')
    has = {f: list(colours(p)) for f, p in page('page-after').items()}
    check('and so does the page', (has['sizes'], has['one'], has['off']) == (['cyan'], [], ['orange']), has)


def remove():
    command('Extensions')
    h, all = rows()
    r = next(r for t, r in all.items() if t.startswith('Four sizes'))
    for msg in (0x201, 0x202):
        u.PostMessageW(h, msg, 1, (r.top + r.bottom) // 2 << 16 | (r.right - px(20)))
    until = time.time() + 8
    while not dialogs('#32768') and time.time() < until:
        time.sleep(.05)
    time.sleep(.3)
    for k in (0x28, 0x28, 0x28, 13):  # pin, switch off, remove
        key(k)
        time.sleep(.05)
    said = answer()
    check('it asks first', said and 'Four sizes' in said, said)
    end = time.time() + 20
    while any(t.startswith('Four sizes') for t in rows()[1]) and time.time() < end:
        time.sleep(.2)
    has = {f: list(colours(p)) for f, p in page('page').items()}
    check('the others keep their own when one is removed', has == dict(one=['pink'], off=['orange'], second=['cyan'], leaves=[], drawn=[], none=[]), has)
    got = colours(menu_shot('menu'))
    check('and in the list', set(got) == {'pink', 'cyan', 'orange'}, got)


p = start('about:blank', size=(px(1000), px(800)), more=f'--load-extension={sizes}' if name == 'remove' else '')
try:
    rest()
    u.SetWindowPos(C.c_void_p(win()), None, 20, 20, 0, 0, 0x15)  # on the desktop it runs on, or Windows moves the menu
    time.sleep(1.5)
    remove() if name == 'remove' else looks()
finally:
    p.kill()
sys.exit(bool(failed))
