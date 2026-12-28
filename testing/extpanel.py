"""python extpanel.py path\\to\\aqualite.exe [part]   Extensions in the toolbar and the list under the puzzle piece: what is used on a
site, pinning, the menu of a row, the pop-up under its icon, off and on, removing, a narrow window, a second one and a
private one. `fit-…`: how large pop-ups are. `update <folder>`: adding and updating, with the unpacked extension in that folder, which
needs a pop-up. Needs a debug build (AQUALITE_DPI pretends a scaling) and a desktop of its own. One part after the other, about
five minutes: a menu closes when the window of another part comes to the front.
Pictures are left in Temp, in aqualite-extpanel."""
import base64, hashlib, http.server, json, os, shutil, subprocess, sys, tempfile, threading, time

HOME = os.path.join(tempfile.gettempdir(), 'aqualite-extpanel')
PARTS = {'dark-100': (96, ''), 'light-100': (96, 'theme\t7\n'), 'dark-125': (120, ''), 'light-150': (144, 'theme\t7\n'), 'dark-200': (192, ''),
         'pins': (96, ''), 'popup': (96, ''), 'change': (96, ''), 'empty': (96, ''), 'update': (96, ''), 'early': (96, ''),
         'fit-100': (96, ''), 'fit-150': (144, ''), 'fit-200': (192, '')}
if len(sys.argv) < 3:
    wrong = sum([subprocess.call([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) != 0 for name in PARTS])
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
dpi, settings = PARTS[name]
out = os.path.join(HOME, name)
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none', AQUALITE_DPI=str(dpi))
os.environ.pop('AQUALITE_PORT', None)
import window
from window import *
from PIL import ImageDraw

px = lambda v: v * dpi // 96
failed = []


def check(what, ok, got=''):
    print('ok   ' if ok else 'WRONG', f'{name}: {what}', '' if ok else got, flush=True)
    failed.extend([] if ok else [what])


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(b'<title>A page</title><body style="font:20px Segoe UI;margin:40px">A page to look at')

    def log_message(self, *a):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=server.serve_forever, daemon=True).start()
PAGE = f'http://127.0.0.1:{server.server_port}/'


def extension(folder, title, colour=None, letter='', page=None, **more):
    """Its folder and its id."""
    folder = os.path.join(out, 'ext', folder)
    os.makedirs(folder)
    der = (title + ' belongs to nobody, only for the tests of Aqualite').encode() * 6
    if colour:
        pic = Image.new('RGBA', (128, 128))
        d = ImageDraw.Draw(pic)
        d.rounded_rectangle((4, 4, 123, 123), 30, fill=colour)
        d.ellipse((40, 40, 88, 88), fill='white')
        pic.save(os.path.join(folder, 'a.png'))
        more['icons'] = {'128': 'a.png'}
    with open(os.path.join(folder, 'manifest.json'), 'w', encoding='utf8') as f:
        json.dump(dict(manifest_version=3, name=title, version='1.0', key=base64.b64encode(der).decode()) | more, f)
    for file in ('p.html', 'o.html'):
        with open(os.path.join(folder, file), 'w') as f:
            f.write(page[0] if page else f'<title>{file}</title><body style="background:#246;color:#fff;font:20px Segoe UI">{file}')
    if page:
        with open(os.path.join(folder, 'p.js'), 'w') as f:
            f.write(page[1])
    return folder, ''.join(chr(97 + int(c, 16)) for c in hashlib.sha256(der).hexdigest()[:32])


pop, every = dict(action=dict(default_popup='p.html')), dict(host_permissions=['<all_urls>'])
LONG, HEBREW = 'A very long name of an extension that goes on until there is no room left for it', 'תוסף עם שם בעברית'
ALL = [('Night Reader', '#3a7bd5', pop | every | dict(options_ui=dict(page='o.html')), True), ('Quiet Ads', '#c0392b', pop | dict(permissions=['declarativeNetRequest']), True),
       ('Better Chat', '#8e44ad', every | dict(options_page='/o.html'), True), (LONG, '#16a085', pop | every, True), (HEBREW, '#e67e22', pop | every, True),
       ('Volume Helper', '#27ae60', pop | dict(permissions=['activeTab']), True), ('No Icon', None, {}, True), ('Notes', '#f1c40f', pop, True), ('Old Helper', '#7f8c8d', pop | every, False)]


def fit_page(css, body, js=''):
    return f'<!doctype html><title>p.html</title><style>*{{box-sizing:border-box}}body{{margin:0;background:#246}}{css}</style><body>{body}<script src="p.js"></script>', js


# their pages, and the size each should have: width, height; None is not checked here
LIST = '<div id=l style="flex:1;overflow:auto;min-height:0">' + '<p style="height:40px;margin:0">row</p>' * 30 + '</div>'
FITS = {
    'Small': (fit_page('body{width:250px;height:120px}', 'x'), 250, 120),
    'Old style': (('<title>p.html</title><script src="p.js"></script><body style="background:#246"><div style="width:284px;height:104px">x</div>', ''), 300, 120),
    'Wide': (fit_page('', '<div style="width:600px;height:300px">x</div>'), 600, 300),
    'Huge': (fit_page('', '<div style="width:900px;height:900px">x</div>'), 800, 600),
    'High': (fit_page('', '<div style="width:300px;height:900px">x</div>'), 315, 600),
    'Full height': (fit_page('html,body{height:100%}', '<div style="width:320px;height:240px">x</div>'), 320, 240),
    'Window high': (fit_page('body{min-height:100vh;box-sizing:content-box;padding:10px;width:280px}', '<div style="height:180px">x</div>'), 300, 200),
    'Own size': (fit_page('html{width:420px;height:260px}', 'x'), 420, 260),
    'Late': (fit_page('', '<div id=a style="width:300px;height:100px">x</div>', "setTimeout(()=>a.insertAdjacentHTML('afterend','<div style=\"width:500px;height:200px\">y</div>'),500)"), 500, 300),
    'Shrinks': (fit_page('', '<div style="width:300px;height:100px">x</div><div id=a style="width:500px;height:300px">y</div>', "setTimeout(()=>a.remove(),500)"), 300, 100),
    'Late root': (fit_page('', '<div id=a></div>', "setTimeout(()=>a.innerHTML='<div style=\"width:350px;height:250px\">y</div>',200)"), 350, 250),
    'Text': (fit_page('body{font:16px Segoe UI}', 'Only a few words of text'), None, None),
    'Loose': (fit_page('', '<div style="position:absolute;width:260px;height:180px">x</div>' '<div style="width:260px"></div>'), 260, 180),
    'Silent': (fit_page('', '<div style="width:250px;height:100px">x</div>', 'chrome.webview.postMessage=()=>{}'), 400, 600),
    'Swings': (fit_page('body{width:500px;height:100px}@media(min-width:450px){body{width:300px}}', 'x'), 500, 100),
    'Turns': (fit_page('', '<div id=a style="width:300px;height:100px">x</div>', "addEventListener('resize',()=>{a.style.height=innerHeight<150?'200px':'100px'})"), 300, 200),
    'Lists': (fit_page('html,body{height:100%}body{width:300px;display:flex;flex-direction:column}', '<b id=a>x</b>' + LIST), 300, 600),
}
if name.startswith('fit'):
    ALL = [(t, None, pop | dict(page=v[0]), True) for t, v in FITS.items()]
made = {t: extension(str(i), t, c, **more) for i, (t, c, more, _) in enumerate(ALL)} if name not in ('empty', 'update') else {}
ids = {t: i for t, (_, i) in made.items()}
with open(os.path.join(out, 'extensions.txt'), 'w', encoding='utf8') as f:
    f.writelines(f"{ids[t]}\t{'' if on else '!'}{made[t][0]}|{t}\n" for t, _, _, on in ALL if made)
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


def until(what, secs=15):
    end = time.time() + secs
    while not (got := what()) and time.time() < end:
        time.sleep(.05)
    return got


def at_part(x, y=58, msg=0x201, h=None):
    """x counts from the right edge."""
    r = W.RECT()
    u.GetClientRect(C.c_void_p(h or win()), C.byref(r))
    for m in (msg, msg + 1):
        u.PostMessageW(h or win(), m, 1, px(y) << 16 | (r.right - px(x)))


def panel():
    return (dialogs('Aqualite extensions') or [None])[0]


def opened():
    if not panel():
        time.sleep(.3)  # a click right after it closed is the one that closed it
        at_part(58)
    until(panel)
    rest()
    return panel()


def lines():
    """The list, and where each of its rows is."""
    h = children(panel(), 'ListBox')[0]
    all = {}
    for i in range(u.SendMessageW(h, 0x18B, 0, 0)):
        b, r = C.create_unicode_buffer(3000), W.RECT()
        u.SendMessageW(h, 0x189, i, C.addressof(b))
        u.SendMessageW(h, 0x198, i, C.addressof(r))
        all[b.value] = r
    return h, all


def on_row(title, what='name', msg=0x201):
    h, all = lines()
    r = next(r for t, r in all.items() if t.startswith(title))
    x = {'name': r.left + px(100), 'pin': r.right - px(52), 'dots': r.right - px(20)}[what]
    u.PostMessageW(h, msg, 1, (r.top + r.bottom) // 2 << 16 | x)
    rest()


def choose(downs):
    """Of the menu that is open."""
    until(lambda: dialogs('#32768'))
    time.sleep(.3)
    for _ in range(downs):
        key(0x28)
        time.sleep(.05)
    key(13)
    until(lambda: not dialogs('#32768'))
    rest()


def pinned():
    try:
        with open(os.path.join(out, 'pinned.txt'), encoding='utf8') as f:
            got = [l.split('\t')[0].strip() for l in f if l.strip()]
    except FileNotFoundError:
        return []
    back = {i: t for t, i in ids.items()}
    return [back[i] for i in got]


def icons_in(h=None, size=None):
    """Which of our colours are in the toolbar, from left to right."""
    path = os.path.join(out, 'bar.png')
    shot(path, h)
    pic = Image.open(path).convert('RGB')
    pic = pic.crop((0, px(42), pic.width, px(76)))
    found = []
    for t, c, _, _ in ALL:
        if c:
            rgb = tuple(int(c[i:i + 2], 16) for i in (1, 3, 5))
            xs = [i % pic.width for i, p in enumerate(zip(*[iter(pic.tobytes())] * 3)) if sum(abs(a - b) for a, b in zip(p, rgb)) < 12]
            if len(xs) > 20:
                found.append((min(xs), t))
    return [t for _, t in sorted(found)]


def said():
    return ' | '.join(text(c) for c in children() if u.IsWindowVisible(C.c_void_p(c)) and text(c))


def begin(size=(1000, 800), arg=PAGE, real=()):
    p = start(arg, size=(px(size[0]), px(size[1])), more='--load-extension=' + ','.join(made[t][0] for t in real) + (f' --force-device-scale-factor={dpi / 96}' if name.startswith('fit') else '') if real else '')
    rest()
    u.SetWindowPos(C.c_void_p(win()), None, 20, 20, 0, 0, 0x15)
    until(lambda: 'A page' in text(win())) if arg == PAGE else None
    rest()
    return p


def looks():
    for t in ('Night Reader', HEBREW, 'No Icon', 'Old Helper'):
        opened()
        on_row(t, 'pin')
    check('all four are kept, in the order they were pinned', pinned() == ['Night Reader', HEBREW, 'No Icon', 'Old Helper'], pinned())
    check('the list stays open while pinning', panel())
    key(27, lines()[0])
    until(lambda: not panel())
    opened()
    h, all = lines()
    names = list(all)
    want = ['Used on this site. They can see or change this page', LONG[:20], 'Better Chat', 'Night Reader, pinned', 'Quiet Ads', HEBREW + ', pinned',
            'Not used on this site', 'No Icon, pinned', 'Notes', 'Volume Helper', 'Switched off', 'Old Helper, pinned, switched off']
    check('the groups are right', len(names) == len(want) and all_start(names, want), names)
    u.PostMessageW(h, 0x200, 0, (all['Quiet Ads'].top + px(20)) << 16 | px(80))
    rest()
    shot(os.path.join(out, 'panel.png'), panel())
    shot(os.path.join(out, 'window.png'))
    a, b = W.RECT(), W.RECT()
    u.GetWindowRect(C.c_void_p(win()), C.byref(a))
    u.GetWindowRect(C.c_void_p(panel()), C.byref(b))
    both = Image.open(os.path.join(out, 'window.png'))
    both.paste(Image.open(os.path.join(out, 'panel.png')), (b.left - a.left, b.top - a.top))
    both.save(os.path.join(out, 'both.png'))
    check('three of them have an icon in the toolbar', icons_in() == ['Night Reader', HEBREW], icons_in())
    on_row('Night Reader', 'dots')
    until(lambda: dialogs('#32768'))
    time.sleep(.4)
    shot(os.path.join(out, 'menu.png'), dialogs('#32768')[0])
    check('the list stays behind its menu', panel())
    key(27)
    until(lambda: not dialogs('#32768'))
    key(27, h)
    check('Escape closes it', until(lambda: not panel()))


def all_start(names, want):
    return all(n.startswith(w) for n, w in zip(names, want))


def pins():
    global at
    opened()
    for t in ('Notes', 'Night Reader', 'Volume Helper'):
        on_row(t, 'pin')
    on_row('Night Reader', 'pin')
    on_row('Night Reader', 'pin')
    check('one that is pinned again is the last', pinned() == ['Notes', 'Volume Helper', 'Night Reader'], pinned())
    check('and in the toolbar', icons_in() == ['Notes', 'Volume Helper', 'Night Reader'], icons_in())
    h, _ = lines()
    # the keys: to the first row, two down, its menu, and there the first item
    for k in (0x24, 0x28, 0x28):
        key(k, h)
    rest()
    b = C.create_unicode_buffer(300)
    u.SendMessageW(h, 0x189, u.SendMessageW(h, 0x188, 0, 0), C.addressof(b))
    check('the arrow keys go past titles', b.value == 'Night Reader, pinned', b.value)
    shot(os.path.join(out, 'keys.png'), panel())
    u.PostMessageW(h, 0x7B, h, -1)
    choose(1)
    check('unpinned with the keys', pinned() == ['Notes', 'Volume Helper'], pinned())
    at_part(58)
    check('a second click on the button closes the list', until(lambda: not panel()))
    opened()
    u.SendMessageW(panel(), 6, 0, 0)  # what Windows says when somebody clicks elsewhere
    at_part(58)
    time.sleep(.5)
    check('so does one elsewhere, and on the button it does not open again', not panel())
    # right click on the last icon, which is next to the button
    at_part(94, msg=0x204)
    choose(1)
    check('unpinned at its icon', pinned() == ['Notes'], pinned())
    opened()
    for t in ('Quiet Ads', 'Better Chat', HEBREW, 'Volume Helper', 'Night Reader', LONG[:20]):
        on_row(t, 'pin')
    key(27, lines()[0])
    rest()
    check('seven fit in a wide window', len(icons_in()) == 7, icons_in())
    size = lambda w: (u.SetWindowPos(C.c_void_p(win()), None, 0, 0, w, 600, 0x16), rest())
    size(760)
    few = icons_in()
    shot(os.path.join(out, 'narrow.png'))
    check('the first ones fit in a smaller one', 0 < len(few) < 7 and few == pinned()[:len(few)], few)
    size(480)
    check('and none in the smallest', icons_in() == [], icons_in())
    size(1000)
    # a second window of the same program
    command('New window')
    if until(lambda: len(windows()) == 2, 10):
        two = windows()
        for h in two:
            u.SetWindowPos(C.c_void_p(h), None, 20, 20, 1000, 700, 0x14)
        rest()
        at = two[0]
        opened()
        on_row('Notes', 'pin')
        time.sleep(.5)
        got = [icons_in(h) for h in two]
        check('another window follows', got[0] == got[1] and 'Notes' not in got[1] and len(got[1]) == 6, got)
        at = None
    else:
        check('a second window opens', False, len(windows()))
    for h in windows():
        u.PostMessageW(h, 0x10, 0, 0)
    p.wait(20)
    want = pinned()
    window.kind = 'private '
    launch('--private', PAGE)
    until(win)
    u.SetWindowPos(C.c_void_p(win()), None, 20, 20, 1000, 800, 0x14)
    until(lambda: 'A page' in text(win()))
    rest()
    check('a private window has none of them', icons_in() == [], icons_in())
    at_part(58)
    check('and its button opens the page, not the list', until(lambda: 'Extensions' in text(win())) and not panel(), text(win()))
    u.PostMessageW(win(), 0x10, 0, 0)
    until(lambda: not win())
    window.kind = ''
    again = begin()
    check('they are there after a restart', len(want) == 6 and icons_in() == want, icons_in())
    return again


def pop_box():
    """Where the pop-up is, from the right edge of the window. It waits outside until its size is known."""
    b = fit_box()
    return b and b[2]


def popup():
    opened()
    for t in ('Night Reader', 'Better Chat', 'No Icon'):
        on_row(t, 'pin')
    key(27, lines()[0])
    rest()
    at_part(94 + 72)
    got = until(pop_box)
    check('its pop-up opens under its icon', got is not None and abs(got - (94 + 72 - 17)) < 4, got)
    time.sleep(1)
    shot(os.path.join(out, 'popup.png'))
    check('with its page in it', until(lambda: 'p.html' in js(f"chrome-extension://{ids['Night Reader']}", 'document.title')))
    at_part(94 + 72)
    check('a second click closes it', until(lambda: pop_box() is None))
    time.sleep(1)
    check('and it stays closed', pop_box() is None)
    at_part(94 + 72)
    at_part(94 + 72)
    time.sleep(3)
    check('so do two quick ones', pop_box() is None)
    opened()
    on_row('Night Reader')
    check('a click in the list opens it too', until(pop_box) and not panel())
    time.sleep(1)
    check('and it stays', pop_box() is not None)
    at_part(94 + 36)
    check('one without a pop-up opens its options', until(lambda: 'o.html' in text(win())), text(win()))
    at_part(94)
    check('and one without anything says why nothing opens', until(lambda: 'No Icon has no pop-up' in said()), said())
    shot(os.path.join(out, 'nothing.png'))
    go(PAGE)
    until(lambda: 'A page' in text(win()))
    opened()
    on_row('Better Chat', 'dots')
    choose(2)
    check('its options open in a tab', until(lambda: 'o.html' in text(win())), text(win()))
    time.sleep(1)
    shot(os.path.join(out, 'options.png'))
    opened()
    check('no groups on a page where extensions do not run', list(lines()[1])[0].startswith(LONG[:20]), list(lines()[1]))
    on_row('Old Helper')
    check('one that is off says so', until(lambda: 'Old Helper is switched off' in said()), said())


def change():
    row = lambda t: next((l for l in lines()[1] if l.startswith(t)), None)
    opened()
    for t in ('Notes', 'Night Reader'):
        on_row(t, 'pin')
    on_row('Notes', 'dots')
    choose(2)  # no options, so the second item is the switch
    check('switched off from the list, which stays', until(lambda: panel() and row('Notes') == 'Notes, pinned, switched off'), panel() and list(lines()[1]))
    check('its icon is gone, its pin is not', icons_in() == ['Night Reader'] and pinned() == ['Notes', 'Night Reader'], (icons_in(), pinned()))
    on_row('Notes', 'dots')
    choose(2)
    check('and on again in its place', until(lambda: icons_in() == ['Notes', 'Night Reader']), icons_in())
    if panel():
        key(27, lines()[0])
    at_part(94, msg=0x204)
    choose(5)
    got = answer()
    check('removing asks first', got and 'Night Reader' in got, got)
    check('then its icon and its pin are gone', until(lambda: icons_in() == ['Notes'] and pinned() == ['Notes']), (icons_in(), pinned()))
    # the dots on the Extensions page
    opened()
    manage = next(c for c in children(panel(), 'Button') if text(c) == 'Manage extensions')
    u.PostMessageW(manage, 0xF5, 0, 0)
    until(lambda: 'Extensions' in text(win()))
    rest()
    on_page('Volume Helper', 20)
    choose(1)
    check('pinned on the page', until(lambda: icons_in() == ['Notes', 'Volume Helper']), icons_in())
    shot(os.path.join(out, 'page.png'))


def empty():
    opened()
    shot(os.path.join(out, 'panel.png'), panel())
    check('nothing in the list', not lines()[1])
    names = [text(c) for c in children(panel(), 'Button')]
    check('three buttons with names', names == ['Find extensions', 'Manage extensions', 'Close'], names)
    u.PostMessageW(children(panel(), 'Button')[2], 0xF5, 0, 0)
    check('the cross closes it', until(lambda: not panel()))


def on_page(row, aside):
    """Click in this row of the Extensions page, so far from its right end."""
    h = next(h for h in children(name='ListBox') if u.IsWindowVisible(C.c_void_p(h)))
    for i in range(u.SendMessageW(h, 0x18B, 0, 0)):
        b, r = C.create_unicode_buffer(3000), W.RECT()
        u.SendMessageW(h, 0x189, i, C.addressof(b))
        u.SendMessageW(h, 0x198, i, C.addressof(r))
        if b.value.startswith(row):
            for msg in (0x201, 0x202):
                u.PostMessageW(h, msg, 1, (r.top + r.bottom) // 2 << 16 | (r.right - px(aside)))
            return
    raise AssertionError('no row ' + row)


def add(folder):
    if 'Extensions' not in text(win()):
        command('Extensions')
        until(lambda: 'Extensions' in text(win()))
        rest()
    on_page('Add from a folder', 40)
    until(dialogs)
    time.sleep(1)
    d = dialogs()[0]
    b = C.create_unicode_buffer(folder)
    u.SendMessageW(children(d, 'Edit')[0], 0xC, 0, C.addressof(b))
    time.sleep(.3)
    for _ in range(5):  # the first time it may only go into the folder
        u.PostMessageW(d, 0x111, 1, 0)
        if until(lambda: not u.IsWindow(C.c_void_p(d)), 1.5):
            break
    return answer()


def update():
    if len(sys.argv) > 3:
        folder = os.path.join(out, 'real')
        shutil.copytree(sys.argv[3], folder, ignore=shutil.ignore_patterns('_metadata'))
    else:
        folder, _ = extension('one', 'Growing', '#3a7bd5', **pop | every)
    asked = add(folder)
    check('it asks before adding', asked, asked)
    check('added', until(lambda: said().startswith('Added')), said())
    title = said()[6:-1]
    ids[title] = open(os.path.join(out, 'extensions.txt'), encoding='utf8').read().split('\t')[0]
    without = icon_picture()
    opened()
    shot(os.path.join(out, 'panel.png'), panel())
    on_row(title[:12], 'pin')
    key(27, lines()[0])
    rest()
    before = icon_picture()
    check('pinned', len(pinned()) == 1 and before != without, pinned())
    # the next version, with another icon
    file = os.path.join(folder, 'manifest.json')
    m = json.load(open(file, encoding='utf8'))
    m['version'] = '2030.1'
    Image.new('RGB', (128, 128), '#c0392b').save(os.path.join(folder, 'new.png'))
    m['icons'] = {'128': 'new.png'}
    m['action'].pop('default_icon', None)
    json.dump(m, open(file, 'w', encoding='utf8'))
    add(folder)
    check('updated', until(lambda: said().startswith('Updated')), said())
    rest()
    check('it is still pinned', len(pinned()) == 1 and icon_picture() != without, pinned())
    check('with its new icon', icon_picture() != before)
    at_part(94)
    check('its pop-up opens', until(pop_box) is not None)
    time.sleep(2)
    shot(os.path.join(out, 'popup.png'))
    check('and stays', pop_box() is not None)


def early():
    """While the page still loads, which wants the keyboard then."""
    at_part(94)
    check('a click right after the start opens it', until(pop_box) is not None)
    time.sleep(2.5)
    check('and it stays', pop_box() is not None)


def fit_box():
    """The pop-up in the window: how wide and high it is, how far its right edge is from that of the window, and
    how high it can be there."""
    for c in children():
        if class_of(c) == 'Static' and u.IsWindowVisible(C.c_void_p(c)) and children(c):
            r = W.RECT()
            u.GetWindowRect(C.c_void_p(c), C.byref(r))
            u.MapWindowPoints(None, C.c_void_p(win()), C.byref(r), 2)
            a = W.RECT()
            u.GetClientRect(C.c_void_p(win()), C.byref(a))
            if r.left >= 0:
                return r.right - r.left, r.bottom - r.top, a.right - r.right, a.bottom - px(8) - r.top


def shut():
    key(27, next(c for c in children(name='Chrome_WidgetWin_1') if u.IsWindowVisible(C.c_void_p(c))))
    at_part(500, 70)
    until(lambda: fit_box() is None)


def fit():
    sizes = {}
    for t, (_, w, h) in FITS.items():
        opened()
        on_row(t)
        seen = [until(fit_box)]
        end = time.time() + (1.6 if t in ('Late', 'Shrinks', 'Silent', 'Swings', 'Turns') else .7)
        while time.time() < end:
            if (b := fit_box()) != seen[-1]:
                seen.append(b)
            time.sleep(.005)
        got = sizes[t] = seen[-1]
        origin = 'chrome-extension://' + ids[t]
        if w:
            check(f'{t} is {w} x {h}', got and abs(got[0] - px(w)) <= 2 and abs(got[1] - min(px(h), got[3])) <= 2, (got, seen, js(origin, 'devicePixelRatio')))
        check(f'{t}: the right edge stays under the button', len({s[2] for s in seen if s}) == 1, seen)
        if t not in ('Late', 'Shrinks', 'Swings', 'Turns', 'Silent'):
            check(f'{t}: no jump to be seen', len(seen) == 1, seen)
        check(f'{t}: nothing left in its page', js(origin, "document.documentElement.attributes.length+document.adoptedStyleSheets.length+''") == ('"1"' if t == 'Window high' else '"0"'))
        bars = js(origin, "[innerWidth-document.documentElement.clientWidth>0,innerHeight-document.documentElement.clientHeight>0]+''")
        check(f'{t}: only what is cut off scrolls', bars == {'Huge': '"true,true"', 'High': '"true,false"'}.get(t, '"false,false"'), bars)
        shot(os.path.join(out, t.replace(' ', '-') + '.png'))
        if t == 'Lists':
            js(origin, 'l.scrollTop=200')
            time.sleep(.2)
            js(origin, "window.n=0;l.onscroll=()=>n++;a.textContent='changed'")
            time.sleep(.4)
            at_list = js(origin, "l.scrollTop+' '+n")
            check('a list stays where it was scrolled to', at_list == '"200 0"', at_list)
        if t == 'Wide':
            u.SetWindowPos(C.c_void_p(win()), None, 0, 0, px(560), px(420), 0x16)
            time.sleep(.6)
            small, r = fit_box(), W.RECT()
            u.GetClientRect(C.c_void_p(win()), C.byref(r))
            check('it stays inside a window that gets smaller', small and small[0] == r.right - px(16) and small[2] == px(8), small)
            shot(os.path.join(out, 'narrow.png'))
            u.SetWindowPos(C.c_void_p(win()), None, 0, 0, px(1100), px(800), 0x16)
            time.sleep(.6)
            check('and has its size again in a large one', fit_box() == got, fit_box())
        shut()
    check('a page with only text is small', sizes['Text'] and sizes['Text'][0] < px(150) and sizes['Text'][1] < px(200), sizes['Text'])
    # closed before it could be seen
    opened()
    on_row('Late root')
    shut()
    time.sleep(1.5)
    check('one that is closed at once does not come later', fit_box() is None, fit_box())
    print({t: s and [round(v * 96 / dpi) for v in s[:2]] for t, s in sizes.items()})


def icon_picture():
    path = os.path.join(out, 'bar.png')
    shot(path)
    pic = Image.open(path)
    return pic.crop((pic.width - px(94 + 16), px(46), pic.width - px(94 - 16), px(70))).tobytes()


if name == 'early':
    with open(os.path.join(out, 'pinned.txt'), 'w') as f:
        f.write(ids['Night Reader'] + '\t\n')
    p = start(PAGE, size=(1000, 800), more='--load-extension=' + made['Night Reader'][0])
else:
    p = begin((1100, 800) if name.startswith('fit') else (1000, 800), real=[t for t in ids if t != 'Old Helper'] if name in ('popup', 'change') or name.startswith('fit') else ())
try:
    p = {'pins': pins, 'popup': popup, 'change': change, 'empty': empty, 'update': update, 'early': early}.get(name, fit if name.startswith('fit') else looks)() or p
finally:
    p.kill()
sys.exit(bool(failed))
