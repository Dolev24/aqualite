"""python dark.py path\\to\\aqualite.exe [memory | sites | click]   Checks dark mode on small pages of its own, measures its memory,
or takes pictures of real websites."""
import atexit, base64, hashlib, http.server, json, os, re, shutil, subprocess, sys, tempfile, threading, time, urllib.request
out = tempfile.mkdtemp(prefix='aqualite-dark-')  # each run its own, and its own ports: two at once broke each other
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_THEME='light')
from window import *

atexit.register(shutil.rmtree, os.path.join(out, 'web'), True)  # the pictures stay
SITE = free_port()

A, B = f'http://127.0.0.1:{SITE}/', f'http://localhost:{SITE}/'  # two sites, so a frame of one in the other has its own process
WHITE = '<body style="background:#fff;color:#000;margin:0;font:20px sans-serif">'
PAGES = {
    '/top': WHITE + '<p>top</p><b id=y style="background:#fd0;color:#000;padding:9px">yellow</b><iframe src="%smid" style="position:absolute;left:300px;top:200px;width:600px;height:400px"></iframe>' % B,
    '/mid': WHITE + '<p>mid</p><iframe src="%sin" style="position:absolute;left:200px;top:100px;width:300px;height:200px"></iframe>' % A,
    '/in': WHITE + '<p>in</p>',
    # Dark Reader only looks at pages with an element in them
    '/own': '<style>html,body{background:#102030;color:#eee}</style><body><p>dark by itself',
    '/bare': '<p>no colours of its own',
    '/tones': WHITE + '<div style="width:200px;height:100px;background:rgb(150,100,100)"></div><dialog style="position:fixed;margin:0;left:300px;top:200px;width:100px;height:60px;border:0;background:#fff"></dialog>',
    # a photo, a logo in dark letters, and one that is part of the page (Dark Reader takes those above 32 pixels for a background)
    '/pictures': WHITE + """<img src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='200' height='100'><rect width='200' height='100' fill='orange'/></svg>">
        <img style="position:absolute;left:300px;top:0" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='200' height='100'><rect x='20' width='160' height='100' fill='rgb(17,17,17)'/></svg>">
        <svg id=in style="position:absolute;left:600px;top:0" width=30 height=30><rect width=30 height=30 fill="#111"/></svg>""".replace('#111', 'rgb(17,17,17)'),
}
# notes when the colour behind a row changes, in every picture that is drawn. Its rules (CSP) forbid styles from outside
RULES = "script-src 'nonce-n'; style-src 'nonce-n'; require-trusted-types-for 'script'"
LARGE = '<style nonce=n>body,.r{background:#fff;color:#111}' + ''.join(f'.c{i} .k{i % 97},.c{i}:hover{{color:#{i * 4099 % 0xffffff:06x};background:#f{i % 10}f}}' for i in range(4000)) + '''</style><body><script nonce=n>
for (let i = 0; i < 3000; i++) { const d = document.createElement('div'), e = document.createElement('span'); d.className = 'r c' + i; e.className = 'k' + i % 97; e.textContent = 'row ' + i; d.append(e); document.body.append(d); }
window.S = []; let was;
(function look() { const c = getComputedStyle(document.querySelector('.r')).backgroundColor; if (c != was) S.push([Date.now(), was = c]); requestAnimationFrame(look); })()</script>'''
PAGES.update({f'/large{i}': LARGE for i in range(4)})
# its id comes from the key
KEY = base64.b64encode(b'A key that belongs to nobody, only for the test extension of Aqualite' * 4).decode()
ID = ''.join(chr(97 + int(c, 16)) for c in hashlib.sha256(base64.b64decode(KEY)).hexdigest()[:32])


class Pages(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('content-type', 'text/html')
        if self.path.startswith('/large'):
            self.send_header('content-security-policy', RULES)
        self.end_headers()
        self.wfile.write(('<title>t</title>' + PAGES.get(self.path, '')).encode())

    def log_message(self, *_):
        pass


def say(command):
    edit = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(edit, msg, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + command:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    rest()
    key(13, edit)
    rest()


def colours(name, *spots):
    """Colours of places in the page, in its own pixels from the top left of it."""
    shot(os.path.join(out, name + '.png'))
    time.sleep(.4)
    shot(os.path.join(out, name + '.png'))  # the first one can be the frame before
    im, s = Image.open(os.path.join(out, name + '.png')), u.GetDpiForWindow(C.c_void_p(win())) / 96
    top = im.height - int(js('http', 'innerHeight*devicePixelRatio').split('.')[0])
    return [im.getpixel((int(x * s) + 8, int(y * s) + top - 8)) for x, y in spots]


def shows(name, is_so, *spots):
    """The same once they are as they should be, or as they are when that takes too long."""
    end = time.time() + 10
    while True:
        c = colours(name, *spots)
        if is_so(c) or time.time() > end:
            return c


def loaded(page):
    """Until it is there, frames too, and has had the time to change once more."""
    wait(lambda: js(page, 'document.readyState') == '"complete"', 20)
    time.sleep(2)


def settings(**kw):
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, 'settings.txt'), 'w') as f:
        f.writelines(f'{k}\t{v}\n' for k, v in dict(theme=13, **kw).items())
    for f in ('tabs.txt', 'sites.txt', 'dark.json', 'extensions.txt'):
        if os.path.exists(os.path.join(out, f)):
            os.remove(os.path.join(out, f))


bad = []


def check(what, ok, seen=''):
    print('ok  ' if ok else 'BAD ', what, seen, flush=True)
    if not ok:
        bad.append(what)


dark = lambda c: max(c) < 60
white = lambda c: min(c) > 240
SPOTS = (600, 40), (800, 250), (700, 400)  # the page, a frame of another site, a frame in that


prefs = lambda: json.load(open(os.path.join(out, 'dark.json'), encoding='utf8'))


def press(name, at=0):
    """A button in the pop-up of the moon, by what a screen reader says: with "on" or what is chosen behind it."""
    found = [c for c in children(dialogs('Aqualite dark mode')[0]) if text(c) == name or text(c).startswith((name + ', ', name + ': '))]
    u.PostMessageW(found[at], 0xF5, 0, 0)
    time.sleep(.8)


def middle(says):
    """A middle click on the moon, and what the window says then."""
    for msg in (0x207, 0x208):
        click(-132, 58, msg)
    seen = lambda: ' '.join(text(c) for c in children() if u.IsWindowVisible(C.c_void_p(c)))
    wait(lambda: says in seen())
    rest()
    return seen()


def looks():
    settings(restore=0, https=0, bar=0)
    p = start(A + 'top')
    loaded(A)
    c = colours('off', *SPOTS)
    check('nothing is darkened at first', all(map(white, c)), c)
    say('Turn dark mode on or off')
    c = shows('all', lambda c: all(map(dark, c)) and c[0] == (24, 26, 27), *SPOTS)
    check('page and frames of other sites, without loading again', all(map(dark, c)), c)
    check('in the colours of Dark Reader', c[0] == (24, 26, 27), c[0])
    go(B + 'mid')
    c = shows('next', lambda c: all(map(dark, c)), (700, 40), (400, 250))
    check('the next site and its frame', all(map(dark, c)), c)
    go(A + 'pictures')
    wait(lambda: js(A + 'pictures', "getComputedStyle(document.querySelector('#in rect')).fill") not in ('"rgb(17, 17, 17)"', ''))
    loaded(A + 'pictures')
    c = colours('pictures', (100, 50), (400, 50), (700, 50))
    check('no picture is turned into its negative', c[0] == (255, 165, 0) and max(c[1]) < 40, c)
    check('drawings in the page get lighter', js(A, "getComputedStyle(document.querySelector('#in rect')).fill") != '"rgb(17, 17, 17)"')
    go(A + 'own')
    loaded(A + 'own')
    c = colours('own', (600, 300))
    check('a site that is dark by itself stays as it is', c[0] == (16, 32, 48), c)
    go(A + 'bare')
    shows('site-on', lambda c: dark(c[0]), (600, 300))
    say('Dark mode on this site, or not')
    c = shows('site-off', lambda c: white(c[0]), (600, 300))
    check('this site left out', white(c[0]) and prefs()['disabledFor'] == [f'127.0.0.1:{SITE}'], c)
    for on, is_so in (('on', dark), ('off', white)):
        said = middle(f'Dark mode is {on} on 127.0.0.1')
        c = shows('middle-' + on, lambda c: is_so(c[0]), (600, 300))
        check(f'a middle click on the moon: {on}', is_so(c[0]) and f'Dark mode is {on} on 127.0.0.1' in said, c)
    go(B + 'bare')
    c = shows('bare', lambda c: dark(c[0]), (600, 300))
    check('other sites are still dark', dark(c[0]), c)
    menu_works()
    say('Turn dark mode on or off')
    c = shows('all-off', lambda c: white(c[0]), (600, 300))
    check('all off again', white(c[0]), c)
    lists = prefs()['disabledFor']
    check('a middle click then only offers to turn it on', 'Dark mode is off.' in middle('Dark mode is off.') and prefs()['disabledFor'] == lists)
    say('Settings')
    shot(os.path.join(out, 'settings.png'))
    check('closes', stop(p) == 0)
    # what was chosen in 0.5.1
    settings(restore=0, https=0, bar=0, darken=1, brightness=4, warmth=3)
    p = start(A + 'top')
    c = shows('tone', lambda c: all(map(dark, c)) and c[0][0] < 24, *SPOTS)
    check('darker and warmer', all(map(dark, c)) and c[0][0] < 24 and c[0][0] > c[0][2] and prefs()['theme']['brightness'] == 60, c)
    stop(p)
    settings(restore=0, https=0, bar=0, grey=1)
    p = start(A + 'pictures')
    loaded(A)
    c = shows('grey', lambda c: max(c[1]) - min(c[1]) < 3, (600, 300), (100, 50))
    check('grey without dark', white(c[0]) and max(c[1]) - min(c[1]) < 3, c)
    stop(p)


def lighting():
    """The sliders, with dark mode off and on pages that are dark by themselves."""
    settings(restore=0, https=0, bar=0)
    p = start(A + 'tones')
    loaded(A)
    spots = (100, 50), (100, 300)  # a dull red, and the page
    sheets = lambda: js('http', 'document.adoptedStyleSheets.length')
    check('nothing in the page while nothing is changed', sheets() == '0' and colours('tones', *spots) == [(150, 100, 100), (255, 255, 255)])
    say('Lighting menu')
    wait(lambda: dialogs('Aqualite dark mode'))
    box = dialogs('Aqualite dark mode')[0]
    for _ in range(4):
        press('Vibrance: more')
    c = shows('vibrance', lambda c: c[0][0] - c[0][1] > 55, *spots)
    check('more vibrance, and white stays white', c[0][0] - c[0][1] > 55 and white(c[1]) and prefs()['theme']['vibrance'] == 120, c)
    bar = [c for c in children(box) if text(c) == 'Brightness: 100%'][0]
    r = W.RECT()
    u.GetClientRect(C.c_void_p(bar), C.byref(r))
    u.PostMessageW(bar, 0x201, 1, 10 << 16 | r.right // 2)
    for x in range(r.right // 2, r.right // 4, -4):
        u.PostMessageW(bar, 0x200, 1, 10 << 16 | x)
        time.sleep(.016)
    c = shows('light-drag', lambda c: max(c[1]) < 215, *spots)
    check('the page follows a slider with dark mode off', max(c[1]) < 215 and prefs()['theme']['brightness'] == 100, c)
    u.PostMessageW(bar, 0x202, 0, 10 << 16 | r.right // 4)
    rest()
    now = colours('light-kept', *spots)
    js('http', "document.querySelector('dialog').showModal()")
    c = shows('dialog', lambda c: max(c[0]) < 215, (350, 230))
    check('dialogs too', c[0] == now[1], (c, now))
    eye = [c for c in children(box) if text(c).startswith('Hold')][0]
    u.PostMessageW(eye, 0x201, 1, 10 << 16 | 10)
    c = shows('light-peek', lambda c: white(c[0]), (350, 230))
    u.PostMessageW(eye, 0x202, 0, 10 << 16 | 10)
    after = shows('light-after', lambda c: c[0] == now[1], (350, 230))
    check('the eye shows the original', white(c[0]) and after[0] == now[1], (c, after))
    js('http', "document.querySelector('dialog').close()")  # what is behind it is a bit darker
    shot(os.path.join(out, 'menu-light.png'), box)
    press(f'127.0.0.1:{SITE}')
    c = shows('light-left-out', lambda c: white(c[1]), *spots)
    check('a site can be left out', white(c[1]) and prefs()['disabledFor'] == [f'127.0.0.1:{SITE}'], c)
    press(f'127.0.0.1:{SITE}')
    check('and comes back', shows('light-back', lambda c: c == now, *spots) == now and not prefs()['disabledFor'])
    power = [c for c in children(box) if text(c).startswith('All websites')][0]
    u.PostMessageW(power, 0xF5, 0, 0)
    c = shows('light-off', lambda c: white(c[1]), *spots)
    check('all of it off', white(c[1]) and prefs()['lighting'] is False, c)
    press('Contrast: more')
    c = shows('light-on', lambda c: not white(c[1]), *spots)
    check('a slider switches it on again', not white(c[1]) and prefs()['lighting'] is True, c)
    press('Contrast: less')
    press('Dark')
    c = shows('light-dark', lambda c: dark(c[1]), *spots)
    check('dark with the same sliders', dark(c[1]) and max(c[1]) < 24, c)
    u.PostMessageW(box, 0x10, 0, 0)
    go(A + 'own')
    c = shows('light-own', lambda c: c[0] != (16, 32, 48), (600, 300))
    check('a site that is dark by itself has the sliders', max(c[0]) < 48 and c[0][2] > c[0][0], c)
    stop(p)


def menu_works():
    say('Lighting menu')
    wait(lambda: dialogs('Aqualite dark mode'))
    box = dialogs('Aqualite dark mode')
    check('the menu opens', len(box) == 1)
    if not box:
        return
    pic = lambda n: (shot(os.path.join(out, n + '.png'), box[0]), time.sleep(.3), shot(os.path.join(out, n + '.png'), box[0]))
    pic('menu')
    bar = [c for c in children(box[0]) if text(c) == 'Brightness: 100%'][0]
    r = W.RECT()
    u.GetClientRect(C.c_void_p(bar), C.byref(r))
    was = colours('drag-before', (600, 300))
    u.PostMessageW(bar, 0x201, 1, 10 << 16 | r.right // 2)
    for x in range(r.right // 2, 8, -6):
        u.PostMessageW(bar, 0x200, 1, 10 << 16 | x)
        time.sleep(.016)
    c = shows('drag', lambda c: max(c[0]) < max(was[0]), (600, 300))
    check('the page follows a slider before it is let go', max(c[0]) < max(was[0]) and prefs()['theme']['brightness'] == 100, (was, c))
    u.PostMessageW(bar, 0x200, 1, 10 << 16 | r.right // 2)
    u.PostMessageW(bar, 0x202, 0, 10 << 16 | r.right // 2)
    rest()
    # two clicks at the left, with a hand that isn't quite still
    at = lambda x: 10 << 16 | x
    for m, k, x in ((0x201, 1, 30), (0x202, 0, 30), (0x203, 1, 30), (0x200, 1, 33), (0x202, 0, 33)):
        u.PostMessageW(bar, m, k, at(x))
        time.sleep(.2)
        if m == 0x202 and x == 30:
            check('a click moves a slider', prefs()['theme']['brightness'] < 80)
    check('a double-click sets it back', prefs()['theme']['brightness'] == 100, prefs()['theme']['brightness'])
    eye = [c for c in children(box[0]) if text(c).startswith('Hold')][0]
    for how, down, up in (('mouse', (0x201, 1, at(10)), (0x202, 0, at(10))), ('space bar', (0x100, 0x20, 1), (0x101, 0x20, 0xC0000001))):
        was = colours('peek-before', (600, 300))
        u.PostMessageW(eye, *down)
        c = shows('peek', lambda c: white(c[0]), (600, 300))
        if how == 'mouse':
            pic('menu-peek')
        u.PostMessageW(eye, *up)
        after = shows('peek-after', lambda c: c == was, (600, 300))
        check('its own colours while the eye is held with the ' + how, dark(was[0]) and white(c[0]) and after == was, (was, c, after))
    press('Brightness: less')
    press('Light')
    c = shows('light', lambda c: min(c[0]) > 150, (600, 300))
    check('light and a bit dimmer', prefs()['theme']['brightness'] == 95 and min(c[0]) > 150 and not white(c[0]), c)
    press('Dark')
    for engine in ('Filter', 'Filter+', 'Static', 'Dynamic'):
        press('More')
        press(engine, -1)  # a tab is called Filter too
        c = colours('engine-' + engine, (600, 300))
        check('dark with ' + engine, dark(c[0]), c)
    pic('menu-more')
    press(f'localhost:{SITE}')
    c = shows('menu-site', lambda c: white(c[0]), (600, 300))
    check('the button of the site', white(c[0]), c)
    press(f'localhost:{SITE}')
    press('Site list')
    pic('menu-list')
    press('More')
    press('Websites')
    pic('menu-sites')
    press('Back')
    press('Colours and more')
    pic('menu-colours')
    press('Back')
    press('When pages are dark')
    press('Like Windows')
    c = shows('system', lambda c: white(c[0]), (600, 300))
    check('light while Windows is light', white(c[0]), c)
    pic('menu-auto')
    press('Like Windows')
    press('Back')
    press('Filter')
    press('Brightness: more')
    before = used_by_menu()
    u.PostMessageW(box[0], 0x10, 0, 0)
    wait(lambda: not dialogs('Aqualite dark mode'))
    check('the menu closes', not dialogs('Aqualite dark mode'), before)


used_by_menu = lambda: f"{u.GetGuiResources(C.windll.kernel32.OpenProcess(0x400, False, pid_of(win())), 0)} drawing objects"


def pid_of(h):
    d = W.DWORD()
    u.GetWindowThreadProcessId(C.c_void_p(h), C.byref(d))
    return d.value


def wait(until, secs=10):
    """Seconds until something is there, or None when it doesn't come."""
    begin = time.time()
    while time.time() - begin < secs:
        if until():
            return round(time.time() - begin, 2) or .01
        time.sleep(.05)


def at_once():
    """A large page is dark at once, not when the engine has gone through all its styles. Tabs before it don't hold it up."""
    settings(restore=0, https=0, bar=0)
    p = start(A + 'large0')
    for i in 1, 2, 3:
        loaded(A + f'large{i - 1}')
        launch(A + f'large{i}')
    loaded(A + 'large3')
    page, took = A + 'large3', []
    seen = lambda: json.loads(json.loads(js(page, 'JSON.stringify(S)')))
    for _ in range(3):
        n, edit = len(seen()), children(name='Edit')[0]
        for msg in (0x201, 0x202):
            u.PostMessageW(edit, msg, 0, 0x50005)
        time.sleep(.2)
        u.SendMessageW(edit, 0xB1, 0, -1)
        for c in '> Turn dark mode on or off':
            u.PostMessageW(edit, 0x102, ord(c), 0)
        rest()
        at = time.time() * 1000
        key(13, edit)
        time.sleep(2)
        new = seen()[n:]
        took.append(round(new[0][0] - at) if new else 9999)
        check('a large page is dark, and light never came back meanwhile', new and all(sum(map(int, re.findall(r'\d+', c)[:3])) < 150 for _, c in new), new)
        check('the plain colours of the first moment are gone', js(page, "Object.getOwnPropertySymbols(window).some(s=>s.description.endsWith('-base'))") == 'false')
        say('Turn dark mode on or off')
        time.sleep(1)
    check('that takes no longer than 150 ms', sorted(took)[1] <= 150, took)
    stop(p)


def extensions():
    """Their pop-ups keep their own colours."""
    settings(restore=0, https=0, bar=0, darken=1)
    folder = os.path.join(out, 'test-extension')
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, 'manifest.json'), 'w') as f:
        json.dump(dict(manifest_version=3, name='Test', version='1', key=KEY, action=dict(default_popup='popup.html')), f)
    with open(os.path.join(folder, 'popup.html'), 'w') as f:
        f.write('<body style="background:#fff;color:#000;width:200px;height:100px">pop-up')
    with open(os.path.join(out, 'extensions.txt'), 'w') as f:
        f.write(f'{ID}\t{folder}|Test\n')
    p = start(A + 'bare', more=f'--load-extension={folder}')  # the list alone doesn't put it into the engine
    c = shows('beside-popup', lambda c: dark(c[0]), (600, 300))
    check('the page is dark', dark(c[0]), c)
    click(-55, 58)
    menu_open = wait(lambda: dialogs('Aqualite extensions'))
    time.sleep(.3)
    key(13, children(dialogs('Aqualite extensions')[0], 'ListBox')[0])
    pages = lambda: [t for t in json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json')) if t['url'].startswith('chrome-extension://') and t['type'] == 'page']
    took = wait(pages, 15)
    check('the pop-up of an extension opens', menu_open and took, f'menu after {menu_open}, pop-up after {took} seconds')
    time.sleep(1.5)  # and stays
    seen = js('chrome-extension://', "getComputedStyle(document.body).backgroundColor+' '+[...document.documentElement.attributes].map(a=>a.name)+document.querySelectorAll('.darkreader').length+document.adoptedStyleSheets.length")
    check('the pop-up of an extension is not', seen == '"rgb(255, 255, 255) 00"', seen)
    shot(os.path.join(out, 'extension.png'))
    stop(p)


def sites():
    """Pictures to look at, of websites as they are and with dark mode."""
    for name, kw in (('off', {}), ('dark', dict(darken=1))):
        settings(restore=0, **kw)
        p = start('https://github.com/darkreader/darkreader')
        for i, url in enumerate(('https://github.com/darkreader/darkreader', 'https://www.google.com/', 'https://en.wikipedia.org/wiki/Whale', 'https://www.bbc.com', 'https://stackoverflow.com/questions', 'https://www.microsoft.com')):
            go(url)
            time.sleep(9)
            c = colours(f'site{i}-{name}', (30, 300))
            print(name, url, c, flush=True)
        stop(p)


def sleeps():
    settings(restore=0, https=0, darken=1)
    p = start(A + 'top', sleep=3)
    loaded(A)
    say('New tab')
    end = time.time() + 75
    pages = lambda: [t['url'] for t in json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json')) if t['url'] == A + 'top']
    try:
        while time.time() < end and pages():
            time.sleep(1)
            u.PostMessageW(win(), 0x113, 1, 0)  # the check for idle tabs, which by itself comes every 20 seconds
        gone = not pages()
    except OSError:
        gone = True  # the whole engine was closed
    check('a dark tab in the background is still unloaded', gone)
    stop(p)


def used():
    """Private working set of the program and its pages, in MB."""
    ps = ("$i=Get-CimInstance Win32_Process|?{$_.ProcessId -eq %d -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*aqualite-dark*')}|%%{$_.ProcessId};"
          "(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process|?{$i -contains $_.IDProcess}|Measure-Object WorkingSetPrivate -Sum).Sum") % now.pid
    return int(subprocess.run(['powershell', '-NoProfile', '-Command', ps], capture_output=True, text=True).stdout or 0) / 2**20


# time between frames while scrolling
FRAMES = """new Promise(r=>{const t=[];let l=performance.now(),n=0;const f=()=>{const x=performance.now();t.push(x-l);l=x;scrollBy(0,40);++n<200?requestAnimationFrame(f):r(t.sort((a,b)=>a-b))};requestAnimationFrame(f)}).then(t=>[t[100],t[190]].map(x=>x.toFixed(1)).join(' / '))"""


def memory():
    global now
    for site in ('https://en.wikipedia.org/wiki/Web_browser', 'https://www.theguardian.com/international'):
        for turn in (1, 2):
            for name, kw in (('off', dict()), ('dark', dict(darken=1)), ('dark, by filter', dict(darken=1, filter=1))):
                by_filter = kw.pop('filter', 0)
                settings(restore=0, **kw)
                if by_filter:
                    with open(os.path.join(out, 'dark.json'), 'w') as f:
                        json.dump(dict(theme=dict(engine='cssFilter')), f)
                now = start(site)
                time.sleep(20)
                mb = used()
                print(f'{site.split("/")[2]} {turn} {name}: {mb:.0f} MB, ms per frame, middle / slow: {js("https", FRAMES)}', flush=True)
                shot(os.path.join(out, f'{site.split("/")[2]} {name}.png'.replace(',', '')))
                stop(now)


if 'memory' in sys.argv:
    memory()
elif 'sites' in sys.argv:
    sites()
else:
    threading.Thread(target=http.server.ThreadingHTTPServer(('127.0.0.1', SITE), Pages).serve_forever, daemon=True).start()
    if 'click' not in sys.argv:
        lighting()
        looks()
        extensions()
        sleeps()
    at_once()
    print('pictures in', out)
    sys.exit(f'{len(bad)} went wrong' if bad else 0)
