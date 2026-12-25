"""python volume.py path\\to\\aqualite.exe   The list of all tabs in the volume pop-up. Run it on a desktop of its own."""
import base64, http.server, io, json, math, os, shutil, struct, subprocess, sys, tempfile, threading, time, wave
out = os.path.join(tempfile.gettempdir(), 'aqualite-volume')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
import window
from window import *

tone = io.BytesIO()
with wave.open(tone, 'wb') as f:
    f.setnchannels(1); f.setsampwidth(2); f.setframerate(8000)
    f.writeframes(b''.join(struct.pack('<h', int(300 * math.sin(i / 3))) for i in range(8000)))
SOUND = 'data:audio/wav;base64,' + base64.b64encode(tone.getvalue()).decode()  # never heard: window.py mutes the engine

# the longest time its scripts stood still
STILL = '<script>still = [0, 0]; let last = Date.now(); setInterval(() => { const now = Date.now(); if (now - last > still[1] - still[0]) still = [last, now]; last = now; }, 200)</script>'


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        name = {'heb': 'שלום עולם'}.get(self.path[1:], self.path[1:])
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        self.wfile.write(f'<title>{name}</title><audio loop src="{SOUND}"></audio>{STILL}'.encode())


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here = f'http://127.0.0.1:{server.server_port}/'
ENTER, ESC, SPACE, LEFT, UP, RIGHT, DOWN = 13, 27, 32, 0x25, 0x26, 0x27, 0x28

# what the page really plays at: its own scripts only see the volume they set
REAL = '''const [port, url] = process.argv.slice(1), all = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const s = new WebSocket(all.find(p => p.url == url).webSocketDebuggerUrl); let n = 0; const wait = {};
s.onmessage = m => { const d = JSON.parse(m.data); wait[d.id]?.(d.result); }; await new Promise(r => s.onopen = r);
const ask = (method, params = {}) => new Promise(r => { wait[++n] = r; s.send(JSON.stringify({ id: n, method, params })); });
const { frameTree } = await ask('Page.getFrameTree');
const { executionContextId: contextId } = await ask('Page.createIsolatedWorld', { frameId: frameTree.frame.id });
console.log((await ask('Runtime.evaluate', { contextId, expression: 'document.querySelector("audio").volume' })).result.value); process.exit();'''


def real(name):
    return round(float(subprocess.run(['node', '--input-type=module', '-e', REAL, str(PORT), here + name], capture_output=True, text=True).stdout), 2)


def until(what, why, secs=10):
    end = time.time() + secs
    while not what():
        assert time.time() < end, why() if callable(why) else why
        time.sleep(.05)


def box():
    return next((c for c in children(name='ListBox') if text(c) == 'Sound' and u.IsWindowVisible(C.c_void_p(c))), None)


def rows():
    b, got = box(), []
    for i in range(u.SendMessageW(b, 0x18B, 0, 0) if b else 0):
        t = C.create_unicode_buffer(500)
        u.SendMessageW(b, 0x189, i, C.addressof(t))
        got.append(t.value)
    return got


def speaker():
    click(-95, 58)
    click(-95, 58, 0x202)
    until(box, 'the pop-up did not open')



def rect(i):
    r = W.RECT()
    u.SendMessageW(box(), 0x198, i, C.addressof(r))
    return r


def on(i, x, y=None, to=None):
    """Press the mouse in row `i`; `y` counts from its bottom. `to`: drag there first."""
    s, r = u.GetDpiForWindow(C.c_void_p(win())) / 96, rect(i)
    y = int(r.bottom - (y or 14) * s)
    b = box()
    u.PostMessageW(b, 0x201, 1, y << 16 | int(x * s))
    if to is not None:
        u.PostMessageW(b, 0x200, 1, y << 16 | int(to * s))
    u.PostMessageW(b, 0x202, 0, y << 16 | int((to or x) * s))


def says(i, what):
    until(lambda: len(rows()) > i and rows()[i] == what, lambda: f'row {i} is not {what!r}: {rows()}')


def away_and_back():
    """The handle has to be under the mouse, also when it is back where the list last heard of it."""
    u.SetWindowPos(C.c_void_p(win()), None, 0, 0, 0, 0, 0x15)
    s, r, b = u.GetDpiForWindow(C.c_void_p(win())) / 96, rect(0), box()
    far, near, y = int(240 * s), int(90 * s), int(r.top + 42 * s)
    move = lambda x, msg=0x200: u.PostMessageW(b, msg, 1, y << 16 | x)
    g.GetPixel.argtypes = [C.c_void_p, C.c_int, C.c_int]
    dc = C.c_void_p(u.GetDC(C.c_void_p(b)))
    dot = lambda x: g.GetPixel(dc, x, y - int(5 * s))  # above the track, where only the handle is
    move(near, 0x201)
    time.sleep(.3)
    ink, back = dot(near), dot(far)
    assert ink != back, 'no handle under the mouse'
    for i in range(24):
        move(far)
        time.sleep(.005 * (i % 6))
        move(near)
        time.sleep(.15)
        assert (dot(near), dot(far)) == (ink, back), f'the handle stayed behind, turn {i}'
    u.PostMessageW(b, 0x202, 0, y << 16 | near)
    u.ReleaseDC(C.c_void_p(b), dc)


def command(words):
    edit = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(edit, msg, 0, 0x50005)
    u.SendMessageW(edit, 0xB1, 0, -1)
    time.sleep(.2)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    rest()
    key(ENTER, edit)
    rest()


def settings(more=''):
    open(os.path.join(D, 'settings.txt'), 'w').write('update\t0\nblock\t0\n' + more)


def title(name):
    until(lambda: text(win()).startswith(name), lambda: f'{name} is not in front: {text(win())}')


def several(theme):
    settings(f'theme\t{theme}\n')
    open(os.path.join(D, 'tabs.txt'), 'w').close()
    p = start(here + 'one', sleep=4)
    title('one')
    for name in ('two', 'heb'):
        launch(here + name)
        title('שלום' if name == 'heb' else name)
    for name in ('one', 'two', 'heb'):
        until(lambda: js(here + name, 'document.readyState') == '"complete"', name + ' does not load')
    rest()
    speaker()
    assert rows() == ['Volume 100%', 'All tabs, hidden'], rows()
    shot(os.path.join(out, f'closed{theme}.png'))
    on(1, 100)
    until(lambda: len(rows()) == 4, 'the other tabs are not listed')
    assert rows() == ['Volume 100%', 'All tabs, shown', 'one: 100%', 'two: 100%'], rows()
    on(2, 110)
    until(lambda: rows()[2] != 'one: 100%', 'the slider of another tab does nothing')
    half = int(rows()[2].split()[1][:-1])
    assert 40 < half < 60 and rows()[0] == 'Volume 100%' and rows()[3] == 'two: 100%', rows()
    until(lambda: real('one') == half / 100, lambda: f'the page of the other tab plays at {real("one")}, not {half}%')
    assert real('two') == real('heb') == 1
    on(2, 95, y=38)  # its title
    on(3, 20)
    says(3, 'two: 100%, muted')
    on(2, 295, y=38)
    says(2, 'one: 100%')
    on(3, 174, to=400)
    says(3, 'two: 800%')
    b = box()
    for k in (UP, UP, SPACE):
        key(k, b)
    until(lambda: len(rows()) == 2, 'Space on "All tabs" does not hide them')
    key(ENTER, b)
    until(lambda: len(rows()) == 4, 'Enter on "All tabs" does not show them')
    for k in (DOWN, LEFT, LEFT):
        key(k, b)
    says(2, 'one: 90%')
    key(UP, b); key(UP, b); key(LEFT, b)
    says(0, 'Volume 95%')
    shot(os.path.join(out, f'open{theme}.png'))
    away_and_back()
    # a page that is frozen gets it when it wakes up
    key(ESC, b)
    until(lambda: not box(), 'Esc does not close it')
    time.sleep(5)
    u.PostMessageW(win(), 0x113, 1, 0)  # the check for idle tabs, which only comes every 20 seconds
    time.sleep(4)
    speaker()
    on(1, 100)
    until(lambda: len(rows()) == 4, 'the other tabs are not listed')
    at = next(i for i, r in enumerate(rows()) if r.startswith('one'))
    on(at, 110)
    until(lambda: '90%' not in rows()[at], 'a frozen tab can not be changed')
    want, then = int(rows()[at].split()[1][:-1]), time.time() * 1000
    time.sleep(1.5)
    key(ESC, box())
    click(60, 20)
    click(60, 20, 0x202)
    title('one')
    until(lambda: real('one') == want / 100, lambda: f'after waking up it plays at {real("one")}, not {want}%', 5)
    a, b = json.loads(js(here + 'one', 'still'))
    assert a + 2000 < then < b - 1000, f'it was not frozen, or the change woke it up: {a}, {then}, {b}'
    speaker()
    says(0, f'Volume {want}%')
    key(ESC, box())
    # a tab that plays comes first, also from a page of our own
    js(here + 'one', 'document.querySelector("audio").play()')
    command('Settings')
    title('Settings')
    speaker()
    assert rows() == ['All tabs, hidden'], rows()
    on(0, 100)
    until(lambda: len(rows()) > 1, 'the other tabs are not listed')
    assert rows()[0] == 'All tabs, shown' and len(rows()) == 4 and rows()[1].startswith('one'), rows()
    shot(os.path.join(out, f'own-page{theme}.png'))
    # new titles show up
    js(here + 'two', 'document.title = "deux"')
    until(lambda: any(r.startswith('deux') for r in rows()), lambda: f'the new title is missing: {rows()}')
    key(ESC, box())
    # another window
    command('New window')
    until(lambda: len(windows()) == 2, 'no second window')
    first = next(h for h in windows() if text(h).startswith('Settings'))
    window.at = next(h for h in windows() if h != first)
    u.SetWindowPos(C.c_void_p(win()), None, -5000, 100, 1280, 860, 0x14)
    go(here + 'four')
    title('four')
    speaker()
    on(1, 100)
    until(lambda: len(rows()) == 5, lambda: f'the tabs of the other window are not listed: {rows()}')
    i = next(i for i, r in enumerate(rows()) if r.startswith('one'))
    on(i, 295, y=38)
    says(i, 'one: 100%')
    until(lambda: real('one') == 1, 'the page in the other window was not changed')
    window.at = None
    for h in windows():
        u.PostMessageW(h, 0x10, 0, 0)
    p.wait(20)


def many():
    settings('restore\t1\n')
    open(os.path.join(D, 'tabs.txt'), 'w', encoding='utf8').write(''.join(f'{here}t{i}\tTab {i}\n' for i in range(45)))
    p = start()
    rest()
    speaker()
    on(1, 100)
    until(lambda: len(rows()) == 46, lambda: f'{len(rows())} rows')
    b, r, c = box(), W.RECT(), W.RECT()
    u.GetWindowRect(C.c_void_p(b), C.byref(r)); u.GetWindowRect(C.c_void_p(win()), C.byref(c))
    assert r.bottom <= c.bottom, 'the list goes out of the window'
    shot(os.path.join(out, 'many.png'))
    for _ in range(60):
        key(DOWN, b)
    until(lambda: u.SendMessageW(b, 0x188, 0, 0) == 45, 'Down does not reach the last tab')
    top = u.SendMessageW(b, 0x18E, 0, 0)
    in_, last = W.RECT(), rect(45)
    u.GetClientRect(C.c_void_p(b), C.byref(in_))
    assert top > 20 and last.bottom == in_.bottom, f'a gap or a cut row at the end: {last.bottom}, {in_.bottom}'
    key(LEFT, b)
    until(lambda: rows()[45].endswith('95%'), rows()[45])
    assert u.SendMessageW(b, 0x18E, 0, 0) == top, 'the list jumps when a volume changes'
    time.sleep(.3)
    shot(os.path.join(out, 'many-end.png'))
    before = rows()
    u.PostMessageW(b, 0x20A, 120 << 16, (r.top + 200) << 16 | (r.left + 90) & 0xffff)
    until(lambda: u.SendMessageW(b, 0x18E, 0, 0) < top, 'the wheel does not scroll')
    assert rows() == before, 'the wheel changed a volume'
    assert stop(p) == 0


for theme in (1, 7):  # dark, light
    several(theme)
many()
print('ok, pictures in', out)
