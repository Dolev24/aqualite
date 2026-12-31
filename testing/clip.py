"""python clip.py path\\to\\aqualite.exe   Copy, Paste, Cut and the ways to copy a link, in the right-click menu of a page, and the copy button beside selected words.
It runs on a window station of its own, which has its own clipboard: the one of the PC's user is never read or changed."""
import ctypes as C, http.server, json, os, shutil, subprocess, sys, tempfile, threading, time
from ctypes import wintypes as W
user, k = C.WinDLL('user32', use_last_error=True), C.WinDLL('kernel32', use_last_error=True)
for f in (user.CreateWindowStationW, user.CreateDesktopW, user.GetProcessWindowStation, user.GetClipboardData, user.SetClipboardData, k.GlobalAlloc, k.GlobalLock):
    f.restype = C.c_void_p
user.SetProcessWindowStation.argtypes = k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = [C.c_void_p]
user.SetClipboardData.argtypes = [C.c_uint, C.c_void_p]


def station():
    b = C.create_unicode_buffer(200)
    assert user.GetUserObjectInformationW(C.c_void_p(user.GetProcessWindowStation()), 2, b, 400, None)
    return b.value


class Startup(C.Structure):
    _fields_ = [('cb', W.DWORD), ('r', W.LPWSTR), ('desk', W.LPWSTR), ('title', W.LPWSTR), ('n', W.DWORD * 8), ('show', W.WORD), ('m', W.WORD), ('more', C.c_void_p * 4)]


def elsewhere():
    """Run this again on a station of its own, and see that the clipboard here stays as it is."""
    here, count = user.GetProcessWindowStation(), user.GetClipboardSequenceNumber()
    mine = user.CreateWindowStationW(None, 0, 0xF037F, None)
    assert mine and user.SetProcessWindowStation(mine), C.get_last_error()
    desk = user.CreateDesktopW('clip', None, None, 0, 0x10000000, None)
    assert desk, C.get_last_error()
    s, p = Startup(desk=station() + '\\clip'), (C.c_void_p * 3)()
    s.cb = C.sizeof(s)
    user.SetProcessWindowStation(here)
    said = tempfile.mktemp('.txt', 'aqualite-clip-')
    line = C.create_unicode_buffer(f'cmd /c "{subprocess.list2cmdline([sys.executable, "-X", "utf8", __file__, sys.argv[1], "--here"])} > "{said}" 2>&1"')
    assert k.CreateProcessW(None, line, None, None, False, 0x08000000, None, None, C.byref(s), p), C.get_last_error()
    k.WaitForSingleObject(C.c_void_p(p[0]), 120000)
    code = W.DWORD()
    k.GetExitCodeProcess(C.c_void_p(p[0]), C.byref(code))
    with open(said, encoding='utf8') as f:
        print(f.read())
    os.remove(said)
    if user.GetClipboardSequenceNumber() != count:  # or they copied something themselves
        sys.exit("the user's own clipboard changed meanwhile")
    sys.exit(code.value)


if '--here' not in sys.argv:
    elsewhere()
assert station().lower() != 'winsta0', "never on the user's own clipboard"

out = tempfile.mkdtemp(prefix='aqualite-clip-')
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
import window
from window import *
window.u.IsWindowVisible = lambda h: True  # on a station without a screen nothing counts as visible

WORDS, bad = 'Some words שלום & more', []


PICK = '''<title>pick</title><script nonce=n>heard=[];for(const n of['pointerdown','mousedown','click'])document.addEventListener(n,e=>heard.push(n))</script>
<body style="font:20px Arial;margin:10px"><p id=t><b>Bold</b> words here</p><button id=b>Button</button><p><textarea id=a rows=2 cols=40>in a field</textarea></p>
<p><input id=p type=password value=secret></p><div id=s style="height:60px;overflow:auto"><div style="height:900px">other</div></div><iframe id=f src="/frame" width=400 height=90></iframe>
<dialog id=d><p id=dt>In a dialog</p></dialog><div style="height:3000px"></div>'''


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        if self.path in ('/pick', '/frame'):
            self.send_header('Content-Security-Policy', "default-src 'none'; frame-src 'self'; script-src 'nonce-n'; style-src 'unsafe-inline'; require-trusted-types-for 'script'")  # as strict as pages get
        self.end_headers()
        if self.path in ('/pick', '/frame'):
            return self.wfile.write((PICK if self.path == '/pick' else '<body style="font:20px Arial;margin:0"><p id=t>In a frame</p>').encode())
        self.wfile.write(f'''<title>clip</title><body style="font:20px Arial"><p id=t>{WORDS.replace('&', '&amp;')}</p><p><a id=l href="{LINK}">A link</a></p>
            <textarea id=a rows=3 cols=40></textarea><p><input id=i></p><div id=e contenteditable style="border:1px solid;min-height:40px"></div>'''.encode())

    def log_message(self, *a):
        pass


site = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
AT = f'http://127.0.0.1:{site.server_port}/'
LINK = AT + 'other?x=1&utm_source=test'


def board(new=None):
    """What is on this station's clipboard, after putting `new` there ('' empties it)."""
    for _ in range(50):
        if user.OpenClipboard(None):
            break
        time.sleep(.05)
    else:
        sys.exit('the clipboard stays busy')
    if new is not None:
        user.EmptyClipboard()
    if new:
        b = C.create_unicode_buffer(new)
        h = k.GlobalAlloc(2, C.sizeof(b))
        C.memmove(k.GlobalLock(h), b, C.sizeof(b))
        k.GlobalUnlock(h)
        user.SetClipboardData(13, h)
    h = user.GetClipboardData(13)
    said = C.wstring_at(k.GlobalLock(h)) if h else None
    if h:
        k.GlobalUnlock(h)
    user.CloseClipboard()
    return said


def check(what, seen, want):
    print('ok  ' if seen == want else 'BAD ', what, '' if seen == want else f'{seen!r}, not {want!r}', flush=True)
    if seen != want:
        bad.append(what)


def menu_of():
    """The open menu: its rows with their state."""
    for h in dialogs('#32768'):
        m = window.u.SendMessageW(h, 0x1E1, 0, 0)
        n = u.GetMenuItemCount(C.c_void_p(m)) if m else 0
        if n > 0:
            rows = []
            for i in range(n):
                b = C.create_unicode_buffer(300)
                u.GetMenuStringW(C.c_void_p(m), i, b, 300, 0x400)
                rows.append((b.value.split(' Ctrl')[0], u.GetMenuState(C.c_void_p(m), i, 0x400)))
            return rows


def until(f, secs=5):
    end = time.time() + secs
    while time.time() < end:
        if v := f():
            return v
        time.sleep(.05)


def right(on):
    at = js(AT, f"(r=>Math.round(r.x+12)+','+Math.round(r.y+12))(document.querySelector('{on}').getBoundingClientRect())").strip('"')
    js(AT, 'right:' + at)
    rows = until(menu_of)
    assert rows, 'no menu'
    return rows


def leave():
    key(27)
    assert until(lambda: not menu_of()), 'the menu stays'


def pick(on, name):
    rows = right(on)
    at = next((i for i, r in enumerate(rows) if r[0] == name), None)
    if at is None or rows[at][1] & 3:
        print('    ', name, 'is missing' if at is None else 'is grey', [r[0] for r in rows])
        return leave()
    for _ in range(len(rows)):
        key(0x28)
        time.sleep(.06)
        if menu_of()[at][1] & 0x80:
            break
    key(13)
    assert until(lambda: not menu_of()), 'the menu stays'
    time.sleep(.6)


value = lambda of: json.loads(js(AT, f"(e=>e.value??e.innerText.trim())(document.querySelector('{of}'))"))
with open(os.path.join(out, 'settings.txt'), 'w') as f:
    f.write('update\t0\n')
p = start(AT)
try:
    assert until(lambda: js(AT, 'document.title') == '"clip"', 20), 'the page did not open'
    time.sleep(1)
    board('')
    grey = dict(right('#a'))
    check('nothing to cut, copy or paste: grey', [bool(grey[n] & 3) for n in ('Cut', 'Copy', 'Paste')], [True] * 3)
    leave()
    js(AT, "getSelection().selectAllChildren(document.querySelector('#t'))")
    pick('#t', 'Copy')
    check('Copy', board(), WORDS)
    for on in ('#a', '#i', '#e'):
        pick(on, 'Paste')
        check('Paste into ' + on, value(on), WORDS)
    board('from another program')
    js(AT, "document.querySelector('#a').value=''")
    pick('#a', 'Paste')
    check('Paste from another program', value('#a'), 'from another program')
    board('')
    js(AT, "document.querySelector('#a').focus();document.querySelector('#a').setSelectionRange(0,5)")
    pick('#a', 'Cut')
    check('Cut', (board(), value('#a')), ('from ', 'another program'))
    js(AT, 'getSelection().removeAllRanges()')
    for name, want in (('Copy link', LINK), ('Copy link with its name', 'A link\r\n' + LINK), ('Copy link without tracking', AT + 'other?x=1')):
        board('')
        pick('#l', name)
        check(name, board(), want)
    js(AT, "location='/pick'")
    page = AT + 'pick'
    assert until(lambda: js(page, 'document.readyState') == '"complete"', 20), 'the second page did not open'
    time.sleep(.5)
    # where the button is: in the page, or in its frame, whose own place comes on top
    seen = lambda: json.loads(js(page, f"(()=>{{const f=document.querySelector('#f'),at=(d,x,y)=>[...d.querySelectorAll('[title=Copy]')].map(h=>h.getBoundingClientRect()).map(r=>[r.x+x+13,r.y+y+13,r.width]);const r=f.getBoundingClientRect();return [...at(document,0,0),...at(f.contentDocument,r.x+2,r.y+2)]}})()"))

    def drag(on, inside=''):
        x, y, w, h, fx, fy = json.loads(js(page, f"(()=>{{const f=document.querySelector('#f'),d={'f.contentDocument' if inside else 'document'},r=d.querySelector('{on}').getBoundingClientRect(),o={'f.getBoundingClientRect()' if inside else '{x:-2,y:-2}'};return [r.x,r.y,r.width,r.height,o.x+2,o.y+2]}})()"))
        js(page, 'getSelection().removeAllRanges()')  # or it would move the words
        js(page, f'drag:{x + fx + 1},{y + fy + min(h / 2, 14)},{x + fx + min(w, 300) - 3},{y + fy + min(h / 2, 14)}')
        time.sleep(.25)
        return seen()

    def press(at):
        js(page, f'click:{at[0]},{at[1]},left,0')
        time.sleep(.25)

    def copied(what, want, on, inside=''):
        board('')
        at = drag(on, inside)
        check(f'{what}: one small button', [round(a[2]) for a in at], [26])
        if at:
            press(at[0])
            check(f'{what}: copied', board(), want)

    # its middle, from the top right corner of the words: 15 to the right, and 15 above them or 17 below
    corner = lambda at: json.loads(js(page, f"(r=>[Math.round({at[0]}-r.right),Math.round(r.top-{at[1]}),Math.round({at[1]}-r.bottom)])(getSelection().getRangeAt(0).getBoundingClientRect())"))
    check('no room above: below the words', corner(drag('#t')[0])[::2], [15, 17])
    js(page, "document.body.style.paddingTop='60px'")
    check('room above: at the top right', corner(drag('#t')[0])[:2], [15, 15])
    js(page, 'heard.length=0')
    copied('words', 'Bold words here', '#t')
    check('the words stay selected', js(page, 'String(getSelection())'), '"Bold words here"')
    check('the page hears only the drag', js(page, 'heard.filter(n=>n=="mousedown").length'), '1')
    time.sleep(.9)
    check('the button goes after copying', seen(), [])
    b = json.loads(js(page, "(r=>[r.x+9,r.y+9])(document.querySelector('#b').getBoundingClientRect())"))
    press(b)
    check('a click with old words selected brings nothing', seen(), [])
    copied('a field', 'in a field', '#a')
    check('a password brings nothing', drag('#p'), [])
    copied('a frame', 'In a frame', '#t', 'in it')
    check('something else that scrolls leaves it', (len(drag('#t')), js(page, "document.querySelector('#s').scrollTop=50"), time.sleep(.3), len(seen())), (1, '50', None, 1))
    js(page, 'scrollTo(0,40)')
    time.sleep(.3)
    check('scrolling the words takes it away', seen(), [])
    js(page, "scrollTo(0,0);document.querySelector('#d').showModal()")
    time.sleep(.3)
    copied('a dialog', 'In a dialog', '#dt')
    check('the dialog stays open', js(page, "document.querySelector('#d').open"), 'true')
    check('it closes by itself', stop(p), 0)
    with open(os.path.join(out, 'settings.txt'), 'a') as f:
        f.write('copyicon\t0\n')
    p = start(page)
    assert until(lambda: js(page, 'document.readyState') == '"complete"', 20), 'the page did not open again'
    time.sleep(1)
    check('switched off: no button', (drag('#t'), js(page, 'String(getSelection())')), ([], '"Bold words here"'))
    check('it closes by itself again', stop(p), 0)
finally:
    if p.poll() is None:
        p.kill()
time.sleep(1)
shutil.rmtree(out, True)
sys.exit(f'{len(bad)} went wrong' if bad else print('all fine'))
