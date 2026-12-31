"""python lock.py path\\to\\aqualite.exe [part]   A tab that is dragged stays in the row of tabs until the mouse is clearly away
from it, and the mouse on a tab lights up only that one. Needs a debug build and a desktop of its own. The parts run at once."""
import concurrent.futures, http.server, os, shutil, subprocess, sys, tempfile, threading, time

# settings, more for the program
PARTS = {'top': ('', {}), 'side': ('side\t1\n', {}), 'large': ('', {'AQUALITE_DPI': '144'}), 'compact': ('compact\t1\n', {})}
if len(sys.argv) < 3:
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        wrong = sum(pool.map(lambda name: subprocess.call([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) != 0, PARTS))
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
settings, more = PARTS[name]
out = os.path.join(tempfile.gettempdir(), 'aqualite-lock-' + name)
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
MOUSE = os.path.join(out, 'mouse')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE=MOUSE, **more)
os.environ.pop('AQUALITE_PORT', None)
import window
from window import *


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def do_GET(self):
        body = f'<title>{self.path[1:]}</title>'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here, side, S = f'http://127.0.0.1:{server.server_port}/', name == 'side', int(more.get('AQUALITE_DPI', 96)) / 96
# the first two have the same address
for f, words in (('settings.txt', 'update\t0\nrestore\t1\n' + settings),
                 ('tabs.txt', ''.join(f'{here}{t}\t{t}\t{int(i == 2)}\t\n' for i, t in enumerate(('same', 'same', 'front', 'last'))))):
    with open(os.path.join(out, f), 'w', encoding='utf8') as o:
        o.write(words)
failed = []
u.MapWindowPoints.argtypes = [C.c_void_p, C.c_void_p, C.c_void_p, W.UINT]


def check(what, ok, *seen):
    print('ok   ' if ok else 'WRONG', f'{name}: {what}', *(seen if not ok else ()), flush=True)
    failed.extend([] if ok else [what])


def mouse(x, y, msg=0x200, down=0):
    at = W.POINT(int(x * S), int(y * S))
    lp = at.y << 16 | at.x & 0xffff
    u.MapWindowPoints(C.c_void_p(main), None, C.byref(at), 1)
    with open(MOUSE, 'w') as f:
        f.write(f'{at.x} {at.y} {down}')
    u.SendMessageW(main, msg, down, lp)
    rest()


def picture(what):
    path = os.path.join(out, what + '.png')
    shot(path, main)
    shot(path, main)
    return Image.open(path).convert('RGB')


def tab(n):
    """The left, top, right and bottom of a tab, in the window."""
    return (8, 82 + 36 * n, 212, 82 + 36 * n + 34) if side else (8 + 220 * n, 6, 228 + 220 * n, 30)


def at(pic, x, y):
    """The colour at a place in the window."""
    to = W.POINT(int(x * S), int(y * S))
    u.MapWindowPoints(C.c_void_p(main), None, C.byref(to), 1)
    w = W.RECT()
    u.GetWindowRect(C.c_void_p(main), C.byref(w))
    return pic.getpixel((to.x - w.left, to.y - w.top))


def lit(pic, n):
    """The colour of a tab, beside its text."""
    r = tab(n)
    return at(pic, r[2] - 30, r[1] + 3)


p = start(size=(int(1280 * S), int(860 * S)))
try:
    main = window.at = win()
    end = time.time() + 8
    while not text(main).startswith('front') and time.time() < end:
        time.sleep(.03)
    time.sleep(1)
    mouse(640, 600)
    calm = picture('calm')
    if not side:
        # the row through the middle of the last tab, over its right edge: tab, line, strip
        r = tab(3)
        seen = [at(calm, x, (r[1] + r[3]) / 2) for x in (r[2] + n / 2 for n in range(-12, 8))]
        check('a tab behind the others has an edge', len(set(seen)) > 1 and seen[-1] == seen[0], seen)
    mouse(tab(0)[0] + 60, (tab(0)[1] + tab(0)[3]) / 2)
    over = picture('over')
    check('the tab under the mouse lights up', lit(over, 0) != lit(calm, 0))
    check('another one with the same address stays as it is', lit(over, 1) == lit(calm, 1), lit(calm, 1), lit(over, 1))

    # the last one is held and goes one place back, a little beside the row all the time
    r = tab(3)
    x, y = r[0] + 60, (r[1] + r[3]) / 2
    mouse(x, y)
    mouse(x, y, 0x201, 1)
    edge = 220 if side else 32 if name == 'compact' else 38
    held = lambda off: (edge + off, y - 20) if side else (x - 60, edge + off)
    mouse(*((x, y - 20) if side else (x - 60, y)), down=1)
    inside = picture('inside')
    for off in (10, 36):
        mouse(*held(off), down=1)
        check(f'{off} beside the row it stays there', len(windows()) == 1, len(windows()))
        now = picture(f'beside{off}')
        strip = tuple(int(v * S) for v in ((8, 80, 220, 260) if side else (0, 0, 900, edge + 6)))
        check('and is drawn in its row, not under the mouse', now.crop(strip).tobytes() == inside.crop(strip).tobytes())
    mouse(*(held(30) if side else (tab(2)[0] + 30, edge + 30)), down=1)
    if side:
        mouse(edge + 30, tab(2)[1] + 5, down=1)
    mouse(0 if side else tab(2)[0] + 30, tab(2)[1] + 5 if side else 20, 0x202)
    check('it can change places meanwhile', len(windows()) == 1, len(windows()))
    # and away: the mouse is on it, wherever it is now
    r = tab(2)
    x, y = r[0] + 60, (r[1] + r[3]) / 2
    after = picture('moved')
    check('the one it went past is not lit', lit(after, 3) == lit(calm, 0), lit(calm, 0), lit(after, 3))
    mouse(x, y)
    mouse(x, y, 0x201, 1)
    mouse(x + 10, y + 5, down=1)
    mouse(*held(60), down=1)
    end = time.time() + 5
    while len(windows()) < 2 and time.time() < end:
        time.sleep(.05)
    check('60 beside the row it gets a window of its own', len(windows()) == 2, len(windows()))
    check('and that is the tab that was moved', sorted(text(h).split(' - ')[0] for h in windows()) == ['front', 'last'], [text(h) for h in windows()])
finally:
    with open(MOUSE, 'w') as f:
        f.write('0 0 0')
    window.at = None
    for h in windows():
        u.PostMessageW(h, 0x10, 0, 0)
    try:
        p.wait(20)
    except subprocess.TimeoutExpired:
        p.kill()
        check('it closes', False)
sys.exit(bool(failed))
