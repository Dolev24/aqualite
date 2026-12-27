"""Drive a test copy of Aqualite without disturbing the PC's user: its own data folder, its window
off screen, no sound. Needs Python 3 with Pillow, and Node 22 for `js`. See smoke.py for an example.

Set AQUALITE_DATA to an empty test folder and AQUALITE_EXE to the program before importing this."""
import ctypes as C, ctypes.wintypes as W, json, os, socket, subprocess, sys, threading, time
from PIL import Image

sys.stdout.reconfigure(encoding='utf8')
D = os.path.abspath(os.environ['AQUALITE_DATA'])
real = os.path.join(os.environ['LOCALAPPDATA'], 'Aqualite')
assert os.path.normcase(D) != os.path.normcase(real), "never test on the user's own data"
os.environ['AQUALITE_DATA'] = D
EXE = os.path.abspath(os.environ['AQUALITE_EXE'])


def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


PORT = int(os.environ.get('AQUALITE_PORT') or free_port())  # each run its own, so that two at once don't meet
kind = ''  # 'private ' for the private windows
at = None  # one of `windows()`, to work with that one
os.makedirs(D, exist_ok=True)

u, g = C.windll.user32, C.windll.gdi32
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
for f in (u.FindWindowW, u.FindWindowExW, u.GetDC, u.GetWindowDC, g.CreateDIBSection, g.CreateCompatibleDC, g.CreateCompatibleBitmap, g.SelectObject):
    f.restype = C.c_void_p
u.FindWindowExW.argtypes = [C.c_void_p, C.c_void_p, W.LPCWSTR, W.LPCWSTR]
u.PostMessageW.argtypes = u.SendMessageW.argtypes = [C.c_void_p, W.UINT, C.c_size_t, C.c_ssize_t]
u.SendMessageW.restype = C.c_ssize_t
u.SetWindowPos.argtypes = [C.c_void_p, C.c_void_p] + [C.c_int] * 4 + [W.UINT]
EACH = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)


def win():
    """The test window. Its class name holds the data folder, so this never finds the user's own."""
    if at and u.IsWindow(C.c_void_p(at)):
        return at
    return (windows() or [None])[0]


def windows():
    """All test windows that are open, the front one first."""
    out = []
    u.EnumWindows(EACH(lambda h, _: (out.append(h) if class_of(h) == ('Aqualite ' + kind + D)[:200] and u.IsWindowVisible(C.c_void_p(h)) else None) or True), None)
    return out


def launch(*args, more='', **env):
    """Run the program; when the test copy is open already, that one takes it over."""
    e = dict(os.environ, AQUALITE_QUIET='1', **env)  # off the screen, and never in front
    # this comes on top of what the browser passes itself: a flag left out here is still there
    e['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = (
        '--enable-low-end-device-mode '
        '--js-flags=--optimize-for-size,--max-semi-space-size=2 '
        '--disable-sync --disable-domain-reliability --disable-default-apps --disable-crash-reporter --disable-breakpad '
        '--enable-features=BackForwardCache,BackForwardCacheSize:cache_size/1/foreground_cache_size/1,'
        'QuickIntensiveWakeUpThrottlingAfterLoading,IntensiveWakeUpThrottling,StopInBackground,'
        'PartitionAllocMemoryReclaimer,PartitionAllocUsePoolOffsetFreelists,TrimOnMemoryPressure '
        '--disable-features=msWebView2SimulateMemoryPressureWhenInactive,SpareRendererForSitePerProcess,'
        'MediaRouter,OptimizationHints,OptimizationGuideModelDownloading,OptimizationTargetPrediction,'
        'AutofillServerCommunication,Translate,LiveCaption,InterestFeedContentSuggestions '
        f'--mute-audio --remote-debugging-port={PORT} --remote-allow-origins=* {more}'
    )
    return subprocess.Popen([EXE, *args], env=e, startupinfo=subprocess.STARTUPINFO(dwFlags=1, wShowWindow=4))


def start(arg=None, sleep=None, size=(1280, 860), more=''):
    """`sleep`: freeze background tabs after this many seconds, shut them down after six times that. `more`: for the engine."""
    p = launch(*[arg] if arg else [], more=more, **{'AQUALITE_SLEEP_SECS': str(sleep)} if sleep else {})
    for _ in range(200):
        if win():
            break
        time.sleep(.05)
    u.SetWindowPos(C.c_void_p(win()), None, -5000, 100, *size, 0x14)
    return p


def stop(p):
    u.PostMessageW(win(), 0x10, 0, 0)
    return p.wait(20)


def rest(secs=10):
    """Until the program itself, not the engine, has done all it was sent: it answers, and used no processor time for a moment."""
    d, used, k = W.DWORD(), C.c_uint64(), C.windll.kernel32
    u.GetWindowThreadProcessId(C.c_void_p(win()), C.byref(d))
    k.OpenProcess.restype = C.c_void_p
    p = k.OpenProcess(0x1000, False, d.value)
    end, quiet, before = time.time() + secs, 0, None
    while p and quiet < 6 and time.time() < end:
        u.SendMessageW(win(), 0, 0, 0)
        k.QueryProcessCycleTime(C.c_void_p(p), C.byref(used))
        quiet = quiet + 1 if before is not None and used.value - before < 1_000_000 else 0
        before = used.value
        time.sleep(.03)
    k.CloseHandle(C.c_void_p(p))


def text(h):
    b = C.create_unicode_buffer(3000)
    u.SendMessageW(h, 0xD, 3000, C.addressof(b))
    return b.value


def class_of(h):
    b = C.create_unicode_buffer(256)
    u.GetClassNameW(C.c_void_p(h), b, 256)
    return b.value


def children(h=None, name=None):
    out = []
    u.EnumChildWindows(C.c_void_p(h or win()), EACH(lambda c, _: out.append(c) or True), None)
    return [c for c in out if not name or class_of(c).lower() == name.lower()]


def shot(path, h=None):
    """Picture of the whole window, or of another one of the program, also while it is off screen."""
    h, r = C.c_void_p(h or win()), W.RECT()
    u.GetWindowRect(h, C.byref(r))
    w, t = r.right - r.left, r.bottom - r.top
    screen = C.c_void_p(u.GetDC(None))
    dc = C.c_void_p(g.CreateCompatibleDC(screen))
    bmp = C.c_void_p(g.CreateCompatibleBitmap(screen, w, t))
    old = g.SelectObject(dc, bmp)
    u.PrintWindow(h, dc, 0 if h.value != win() else 2)  # a page needs 2, which can catch a button of a pop-up half drawn
    head = (C.c_int32 * 10)(40, w, -t, 1 | 32 << 16)
    buf = C.create_string_buffer(w * t * 4)
    g.GetDIBits(dc, bmp, 0, t, buf, C.byref(head), 0)
    g.SelectObject(dc, C.c_void_p(old)); g.DeleteObject(bmp); g.DeleteDC(dc); u.ReleaseDC(None, screen)
    Image.frombuffer('RGB', (w, t), buf, 'raw', 'BGRX', 0, 1).save(path)


class Film:
    """Looks at a window again and again while something happens."""
    def __init__(self, h, page=False):
        r = W.RECT()
        u.GetWindowRect(C.c_void_p(h), C.byref(r))
        self.h, self.page, self.w, self.t = C.c_void_p(h), page, r.right - r.left, r.bottom - r.top
        self.dc = C.c_void_p(g.CreateCompatibleDC(None))
        head, bits = (C.c_int32 * 10)(40, self.w, -self.t, 1 | 32 << 16), C.c_void_p()
        self.bmp = g.CreateDIBSection(self.dc, C.byref(head), 0, C.byref(bits), None, 0)
        g.SelectObject(self.dc, C.c_void_p(self.bmp))
        self.bits = bits

    def end(self):
        g.DeleteDC(self.dc)
        g.DeleteObject(C.c_void_p(self.bmp))

    def at(self, x, y):
        """The colour of one spot now."""
        u.PrintWindow(self.h, self.dc, 2)
        return '#' + C.string_at(self.bits.value + (y * self.w + x) * 4, 3)[::-1].hex()

    def frame(self):
        if self.page:
            u.PrintWindow(self.h, self.dc, 2)
        else:
            dc = C.c_void_p(u.GetWindowDC(self.h))
            g.BitBlt(self.dc, 0, 0, self.w, self.t, dc, 0, 0, 0xCC0020)
            u.ReleaseDC(self.h, dc)
            g.GdiFlush()
        return C.string_at(self.bits, self.w * self.t * 4)

    def take(self, do, secs):
        """Every different picture, in order."""
        seen, n, end = [self.frame()], 0, time.time() + secs
        t = threading.Timer(.05, do)
        t.start()
        while time.time() < end:
            f = self.frame()
            n += 1
            if f != seen[-1]:
                seen.append(f)
        t.join()
        return [Image.frombuffer('RGB', (self.w, self.t), f, 'raw', 'BGRX', 0, 1) for f in seen], n


def click(x, y, msg=0x201):
    """In pixels at 100% scaling; a negative x counts from the right edge. 0x208 is a middle click."""
    r = W.RECT()
    u.GetClientRect(C.c_void_p(win()), C.byref(r))
    s = u.GetDpiForWindow(C.c_void_p(win())) / 96
    x, y = int(x * s if x >= 0 else r.right + x * s), int(y * s)
    u.PostMessageW(win(), msg, 1, y << 16 | x)


def key(vk, h=None):
    """Only plain keys: Ctrl and Shift are read from the real keyboard."""
    u.PostMessageW(h or win(), 0x100, vk, 0)


def go(address):
    """Type into the address bar and press Enter."""
    e = children(name='Edit')[0]
    b = C.create_unicode_buffer(address)
    u.SendMessageW(e, 0xC, 0, C.addressof(b))
    key(13, e)


SECTIONS = ['Get started', 'Appearance', 'New tab page', 'Tabs', 'Blocking', 'Privacy and security', 'Search engine', 'Autofill and passwords', 'Extensions',
            'Downloads', 'Memory', 'System', 'About Aqualite']


def section(name, left=0):
    """Click a section in the menu of the Settings page, in a window that is wide enough for its names. `left`: what is beside the page, such as side tabs."""
    l = next(c for c in children(name='ListBox') if text(c) not in ('Suggestions', 'Sound'))
    r, s = W.RECT(), u.GetDpiForWindow(C.c_void_p(win())) / 96
    u.GetWindowRect(C.c_void_p(l), C.byref(r))
    u.MapWindowPoints(None, C.c_void_p(win()), C.byref(r), 2)
    top = r.top - 124 * s
    row = min(int(38 * s), int(r.bottom - top - 84 * s) // len(SECTIONS))
    click(left + 60, (top + 76 * s + row * (SECTIONS.index(name) + .5)) / s)
    rest()


def menu(downs):
    """Open the main menu and choose its n-th item. Greyed items count, lines between them don't."""
    u.PostMessageW(win(), 0x8003, 0, 0)
    time.sleep(.7)
    for _ in range(downs):
        key(0x28)
        time.sleep(.05)
    key(13)
    time.sleep(1)


def dialogs(name='#32770'):
    """The open message boxes, or other windows of this class, of the test copy."""
    def pid(h):
        d = W.DWORD()
        u.GetWindowThreadProcessId(C.c_void_p(h), C.byref(d))
        return d.value
    me, out = pid(win()), []
    u.EnumWindows(EACH(lambda h, _: (out.append(h) if u.IsWindowVisible(C.c_void_p(h)) and class_of(h) == name and pid(h) == me else None) or True), None)
    return out


def answer(ok=True, wait=30):
    """Read a message box and press OK or Cancel. Returns its text, or None when none came."""
    end = time.time() + wait
    while not dialogs():
        if time.time() > end:
            return None
        time.sleep(.1)
    time.sleep(.3)
    d = dialogs()[0]
    said = ' | '.join(text(c) for c in children(d, 'Static') if text(c))
    u.PostMessageW(d, 0x111, 1 if ok else 2, 0)
    time.sleep(.5)
    return said


node = None  # the one that `keep_node` started


def keep_node():
    """From now on one Node runs all of `js`, on one connection for each page. Not where a page has to fall asleep:
    one with a connection never does."""
    global node
    node = subprocess.Popen(['node', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'js.mjs'), str(PORT)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding='utf8')


def js(page, code):
    """Run `code` in the open page whose address starts with `page`, as if the user had just clicked."""
    if node:
        node.stdin.write(json.dumps([page, code]) + '\n')
        node.stdin.flush()
        return node.stdout.readline().strip()
    here = os.path.dirname(os.path.abspath(__file__))
    return subprocess.run(['node', os.path.join(here, 'js.mjs'), str(PORT), page, code], capture_output=True, text=True, encoding='utf8').stdout.strip()
