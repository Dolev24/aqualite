"""python tabs.py path\\to\\aqualite.exe [part]   Opening and closing tabs: the cross, its button, and how the others move.
Needs a debug build (it ignores that the mouse isn't really there) and a desktop of its own. Four parts run at
once: with more, the PC is too busy to tell how smoothly the tabs move."""
import concurrent.futures, http.server, os, shutil, subprocess, sys, tempfile, threading, time

# name: settings, number of tabs, more for the program
PARTS = {
    'wide': ('', 4, {}),
    'narrow': ('', 12, {}),
    'scrolled': ('', 40, {}),
    'side': ('side\t1\n', 6, {}),
    'side scrolled': ('side\t1\n', 40, {}),
    'pinned and groups': ('', 6, {}),
    'still': ('', 4, {'AQUALITE_STILL': '1'}),
    'large': ('', 4, {'AQUALITE_DPI': '144'}),
    'double': ('', 4, {'AQUALITE_DPI': '192'}),
    'light': ('theme\t7\n', 4, {}),
    'contrast': ('theme\t12\n', 4, {}),
    'marks': ('bar\t1\n', 4, {}),
    'dragged': ('', 4, {}),
    'without cross': ('hidecross\t1\n', 4, {}),
    'open': ('', 3, {}),
    'open full': ('', 14, {}),
    'open scrolled': ('', 40, {}),
    'open side': ('side\t1\n', 4, {}),
    'open still': ('', 3, {'AQUALITE_STILL': '1'}),
    'open large': ('', 3, {'AQUALITE_DPI': '144'}),
}
if len(sys.argv) < 3:
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        wrong = sum(pool.map(lambda name: subprocess.call([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) != 0, PARTS))
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
settings, count, more = PARTS[name]
out = os.path.join(tempfile.gettempdir(), 'aqualite-tabs-' + name.replace(' ', '-'))
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none', **more)
os.environ.pop('AQUALITE_PORT', None)
from window import *


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        body = f'<title>{self.path[1:]}</title>'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here = f'http://127.0.0.1:{server.server_port}/'
place = lambda i: {0: 'pin', 1: 'pin', 3: 'group|1|0|7|Work', 4: 'group|1|0|7|Work'}.get(i, '') if name == 'pinned and groups' else ''
FRONT = count - 1 if 'scrolled' in name else 1
for f, words in (('settings.txt', 'update\t0\nrestore\t1\n' + settings),
                 ('tabs.txt', ''.join(f'{here}tab{i}\ttab{i}\t{int(i == FRONT)}\t{place(i)}\n' for i in range(count)))):
    with open(os.path.join(out, f), 'w', encoding='utf8') as o:
        o.write(words)
if name == 'marks':
    with open(os.path.join(out, 'bookmarks.txt'), 'w', encoding='utf8') as o:
        o.write(''.join(f'{here}mark{i}\tmark{i}\n' for i in range(3)))
side, S = 'side' in name, int(more.get('AQUALITE_DPI', 96)) / 96
failed = []
g.CreateDIBSection.restype = u.GetDC.restype = C.c_void_p


def check(what, ok, *seen):
    print('ok   ' if ok else 'WRONG', f'{name}: {what}', *(seen if not ok else ()), flush=True)
    failed.extend([] if ok else [what])


class Strip:
    """What is really on the window where the tabs are; asking for a picture would make it draw."""
    def __init__(self):
        r = W.RECT()
        u.GetClientRect(C.c_void_p(win()), C.byref(r))
        self.w, self.h = (int(220 * S), r.bottom) if side else (r.right, int(38 * S))
        self.dc = C.c_void_p(g.CreateCompatibleDC(None))
        head, self.bits = (C.c_int32 * 10)(40, self.w, -self.h, 1 | 32 << 16), C.c_void_p()
        g.SelectObject(self.dc, C.c_void_p(g.CreateDIBSection(self.dc, C.byref(head), 0, C.byref(self.bits), None, 0)))

    def raw(self):
        dc = C.c_void_p(u.GetDC(C.c_void_p(win())))
        g.BitBlt(self.dc, 0, 0, self.w, self.h, dc, 0, 0, 0xCC0020)
        u.ReleaseDC(C.c_void_p(win()), dc)
        g.GdiFlush()
        return C.string_at(self.bits, self.w * self.h * 4)

    def pic(self, raw=None):
        return Image.frombuffer('RGB', (self.w, self.h), raw or self.raw(), 'raw', 'BGRX', 0, 1)

    def film(self, do, secs=.6):
        """The different pictures from just before `do`, each with its time."""
        seen, begin = [(0, self.raw())], time.perf_counter()
        do()
        while time.perf_counter() - begin < secs:
            f = self.raw()
            if f != seen[-1][1]:
                seen.append((time.perf_counter() - begin, f))
        return seen


def mouse(x, y, *msgs):
    for m in (0x200, *msgs):
        # with the button held only between down and up
        u.SendMessageW(win(), m, 1 if m == 0x201 else 0, int(y) << 16 | int(x))


def tabs():
    """The addresses of the open tabs, which are written down every now and then, so only at the end."""
    with open(os.path.join(out, 'tabs.txt'), encoding='utf8') as f:
        return [l.split('\t')[0].replace(here, '') for l in f if l.strip()]


front = lambda: text(win()).split(' - ')[0]


def until(f, wait=8):
    end = time.time() + wait
    while not f() and time.time() < end:
        time.sleep(.03)
    return f()


def settle(strip):
    """Until nothing moves and no page has news."""
    rest()
    last, same = None, 0
    while same < 5:
        now = strip.raw()
        last, same = now, same + 1 if now == last else 0
        time.sleep(.04)
    return last


def differ(a, b, box):
    A, B = (strip.pic(x).crop([int(v) for v in box]) for x in (a, b))
    return sum(p != q for p, q in zip(A.get_flattened_data(), B.get_flattened_data()))


def opening():
    """The button for a new tab, several quickly, some closed meanwhile, and a link from another program."""
    def button():
        # it lights up under the mouse, and is the last thing before the search button
        if side:
            return 100, 58
        for x in range(int(1056 * S), 60, -int(8 * S)):
            mouse(3, 300 * S)
            rest()
            a = strip.raw()
            mouse(x, 22 * S)
            rest()
            if differ(a, strip.raw(), (x - 4, 10 * S, x + 4, 34 * S)) > 20 * S:
                return x - int(6 * S), 22 * S
    x, y = button()
    mouse(x, y)
    base = settle(strip)
    ready = []

    def press():
        t = time.perf_counter()
        mouse(x, y, 0x201, 0x202)
        while front() != 'New tab':
            pass
        ready.append(time.perf_counter() - t)
    film = strip.film(press, .5)
    after = settle(strip)
    print('     ', name, len(film), 'pictures, the first after', round(film[1][0], 3), 'the last after', round(film[-1][0], 3), 's, in front after', round(ready[0], 3), 's', flush=True)
    sheet = Image.new('RGB', (strip.w * (min(len(film), 12) if side else 1), strip.h if side else (strip.h + 4) * len(film)), 'red')
    for n, (_, f) in enumerate(film[:12] if side else film):
        sheet.paste(strip.pic(f), (strip.w * n, 0) if side else (0, (strip.h + 4) * n))
    sheet.save(os.path.join(out, 'opening.png'))
    if name == 'open still':
        check('without animations it is there at once', len(film) <= 3, len(film))
    else:
        check('it grows in small steps, and not for long', len(film) >= 5 and film[-1][0] - film[1][0] < .25, len(film), film[-1][0])
    check('it is drawn soon after the click', film[1][0] < .15, film[1][0])
    # several, and two closed, before the others have arrived
    n = count + 1
    for step in range(6):
        if step == 5:
            launch(f'{here}more').wait(20)
        else:
            mouse(*((x, y) if side or count > 12 else ((8 + n * min(220, 1018 // n) + 18) * S, y)), 0x201, 0x202)
            n += 1
        time.sleep(.03)
        save(strip.raw(), f'mixed{step}')
        if step in (2, 4):
            spot = (100, 100) if side else (int(60 * S), int(20 * S))
            u.SendMessageW(win(), 0x208, 0, spot[1] << 16 | spot[0])
            n -= 1
            time.sleep(.03)
    time.sleep(1.5)
    mouse(3, 300 * S)
    end = settle(strip)
    save(end, 'opened')
    u.InvalidateRect(C.c_void_p(win()), None, False)
    rest()
    # beside the list at the side, the caret blinks in the address bar
    check('what is left is drawn clean', differ(end, strip.raw(), (0, 42 if side else 0, strip.w, strip.h)) == 0)


def save(raw, what):
    strip.pic(raw).save(os.path.join(out, what + '.png'))


p = start(size=(int(1280 * S), int(860 * S)))
# what is off the screen has no picture. 0x400: at double size it may be wider than the screen
u.SetWindowPos(C.c_void_p(win()), None, 0, 0, int(1280 * S), int(860 * S), 0x414)
try:
    until(lambda: front() == f'tab{FRONT}')
    time.sleep(1.5)
    strip = Strip()
    base = settle(strip)
    save(base, 'still')
    left = list(range(count))
    if name.startswith('open'):
        opening()
        left = row = None
    elif side:
        row = lambda n: (8, 40 + 42 + 36 * n, 212, 40 + 42 + 36 * n + 34)  # below the toolbar and the new tab button
        shown = min(count, (strip.h - 82 - 40) // 36)
    elif name == 'narrow' or name == 'scrolled' or name == 'pinned and groups':
        row = None
    else:
        row = lambda n: tuple(v * S for v in (8 + 220 * n, 6, 228 + 220 * n, 38))
    if row and 'scrolled' not in name:
        cross = lambda n: (row(n)[2] - (16 if side else 18) * S, (row(n)[1] + row(n)[3] + (0 if side else 6 * 0)) / 2)
        box = lambda n: (cross(n)[0] - 10 * S, cross(n)[1] - 10 * S, cross(n)[0] + 10 * S, cross(n)[1] + 10 * S)
        body = lambda n: (row(n)[0] + 60 * S, cross(n)[1])
        there = lambda raw, n: strip.pic(raw).crop([int(v) for v in box(n)])
        # at the side a sleeping tab has a moon there
        plain = lambda raw, n: len(set(there(raw, n).get_flattened_data())) == 1 or side and there(raw, n) == there(base, 5)
        mouse(*body(2))
        over = settle(strip)
        save(over, 'over')
        if name == 'dragged':
            # right after a tab was closed, while the others still move: the first one goes past the second
            mouse(*body(2))
            u.SendMessageW(win(), 0x208, 0, int(body(2)[1]) << 16 | int(body(2)[0]))
            u.SendMessageW(win(), 0x201, 1, int(body(0)[1]) << 16 | int(body(0)[0]))
            for x in range(80, 420, 20):
                u.SendMessageW(win(), 0x200, 1, int(body(0)[1]) << 16 | x)
                time.sleep(.01)
            u.SendMessageW(win(), 0x202, 0, int(body(0)[1]) << 16 | 400)
            settle(strip)
            save(strip.raw(), 'dropped')
            left = [1, 0, 3]
        elif name == 'marks':
            marks = lambda: [l.split('\t')[1].strip() for l in open(os.path.join(out, 'bookmarks.txt'), encoding='utf8') if l.strip()]
            u.SendMessageW(win(), 0x200, 0, int(cross(1)[1]) << 16 | int(cross(1)[0]))
            u.SendMessageW(win(), 0x201, 1, int(cross(1)[1]) << 16 | int(cross(1)[0]))
            for x in (30, 60, 100, 130, 170, 200):
                u.SendMessageW(win(), 0x200, 1, 92 << 16 | x)
            u.SendMessageW(win(), 0x202, 0, 92 << 16 | 200)
            time.sleep(1)
            shot(os.path.join(out, 'marks.png'))
            check('a cross held and dragged over the bookmarks leaves them alone', marks() == ['mark0', 'mark1', 'mark2'], marks())
        elif name == 'without cross':
            check('no cross, not even under the mouse', plain(over, 1) and plain(over, 2))
            mouse(*cross(2), 0x201, 0x202)
            check('a click there goes to the tab', until(lambda: front() == 'tab2'), front())
        else:
            check('only the front tab has a cross', not plain(base, 1) and all(plain(base, n) for n in (0, 2, 3)))
            check('the one under the mouse gets one', not plain(over, 2) and plain(over, 0) and plain(over, 3))
            # a click that comes without the mouse: the cross isn't there
            mouse(*body(0))
            settle(strip)
            for m in (0x201, 0x202):
                u.SendMessageW(win(), m, 0, int(cross(3)[1]) << 16 | int(cross(3)[0]))
            check('a hidden cross only goes to the tab', until(lambda: front() == 'tab3'), front())
            mouse(*body(1), 0x201, 0x202)
            until(lambda: front() == 'tab1')
            for n, what in ((1, 'front'), (2, 'other')):
                mouse(*body(n))
                bare = settle(strip)
                mouse(*cross(n))
                hot = settle(strip)
                save(hot, 'hot-' + what)
                mouse(*cross(n), 0x201)
                down = settle(strip)
                save(down, 'down-' + what)
                area = (20 * S) ** 2
                check(f'the cross of the {what} tab turns into a button', differ(bare, hot, box(n)) > area / 2, differ(bare, hot, box(n)))
                check('and is stronger while it is held', differ(hot, down, box(n)) > area / 2, differ(hot, down, box(n)))
                u.SendMessageW(win(), 0x200, 1, int(body(n)[1]) << 16 | int(body(n)[0]))
                u.SendMessageW(win(), 0x202, 0, int(body(n)[1]) << 16 | int(body(n)[0]))
                mouse(*cross(n), 0x201)
                u.SendMessageW(win(), 0x215, 0, 0)  # something else took the mouse
                u.SendMessageW(win(), 0x202, 0, int(cross(n)[1]) << 16 | int(cross(n)[0]))
                time.sleep(.3)
            mouse(*body(0))
            check('let go elsewhere, or with the mouse taken away, nothing is closed', differ(settle(strip), base, (0, 0, strip.w, strip.h)) and not plain(settle(strip), 1) and 'tab1' == front(), front())
        if name not in ('without cross', 'dragged', 'marks'):
            # close the second one, which is in front: the third moves into its place
            mouse(*cross(1))
            settle(strip)
            film = strip.film(lambda: mouse(*cross(1), 0x201, 0x202))
            after = settle(strip)
            frames = [f for f in film if f[1] != after][1:]
            # only what is behind the next tab: that one is loading, and its picture may come late
            behind = lambda raw: strip.pic(raw).crop((0, row(2)[3] + 2, strip.w, strip.h) if side else (int(450 * S), 0, strip.w, strip.h)).tobytes()
            took = max([t for (_, f), (t, g_) in zip(film, film[1:]) if behind(f) != behind(g_)], default=0)
            print('     ', name, len(film), 'pictures, the last after', round(took, 3), 's', flush=True)
            if name == 'still':
                rest_of = (460 * S, 0, 900 * S, 38 * S)  # pictures of sites may still come
                check('without animations it is in its place at once', all(differ(f, film[0][1], rest_of) == 0 or differ(f, after, rest_of) < 300 for _, f in film), len(film), took)
            else:
                check('the others move there in many small steps', len(film) >= 5 and .06 < took < .3, len(film), took)
                for share in (0, 1, 2, 3):
                    save(film[min(1 + share * len(film) // 8, len(film) - 1)][1], f'moving{share}')
            until(lambda: front() != 'tab1')
            check('the next tab is in front', front() == 'tab2', front())
            check('the next cross is under the mouse', not plain(after, 1))
            left.remove(1)
    elif not name.startswith('open'):
        # by the middle button, somewhere in the row
        spot = (100, 200) if side else ((400, 20) if name != 'pinned and groups' else (60, 20))
        film = strip.film(lambda: u.SendMessageW(win(), 0x208, 0, spot[1] << 16 | spot[0]))
        settle(strip)
        print('     ', name, len(film), 'pictures, the last after', round(film[-1][0], 3), 's', flush=True)
        check('the others move there in many small steps', len(film) >= 5 and .06 < film[-1][0] < .3, len(film), film[-1][0])
        for share in (0, 1, 2, 3):
            save(film[min(1 + share * len(film) // 8, len(film) - 1)][1], f'moving{share}')
        if name == 'pinned and groups':
            for x in (330, 470):
                film = strip.film(lambda: u.SendMessageW(win(), 0x208, 0, 20 << 16 | x))
                save(film[len(film) // 3][1], f'moving at {x}')
                settle(strip)
        left = None

    if name == 'narrow':
        # several within one animation, and a click on a tab meanwhile
        for _ in range(4):
            u.SendMessageW(win(), 0x208, 0, 20 << 16 | 500)
            time.sleep(.04)
        save(strip.raw(), 'fast')
        u.SendMessageW(win(), 0x200, 0, 20 << 16 | 30)
        for m in (0x201, 0x202):
            u.SendMessageW(win(), m, 0, 20 << 16 | 30)
        check('a click while they move goes to its tab', until(lambda: front() == 'tab0'), front())
        end = settle(strip)
        u.SendMessageW(win(), 0x2A3, 0, 0)
        shot(os.path.join(out, 'all.png'))
        time.sleep(.2)
        # the whole window drawn again looks the same: nothing is left over from the animation
        check('what is left is drawn clean', differ(end, strip.raw(), (0, 0, strip.w, strip.h)) == 0)
    # nothing goes on once it is over
    d, a, b, k, used = W.DWORD(), C.c_uint64(), C.c_uint64(), C.windll.kernel32, []
    u.GetWindowThreadProcessId(C.c_void_p(win()), C.byref(d))
    k.OpenProcess.restype = C.c_void_p
    h = C.c_void_p(k.OpenProcess(0x1000, False, d.value))
    time.sleep(2)
    for _ in range(8):  # a timer would be in each of them, a tab that is put to sleep only in one
        k.QueryProcessCycleTime(h, C.byref(a))
        time.sleep(.4)
        k.QueryProcessCycleTime(h, C.byref(b))
        used.append(b.value - a.value)
    check('at rest it does nothing', sorted(used)[3] < 1_000_000, used)
finally:
    code = stop(p)
check('it stops well', code == 0, code)
if name.startswith('open'):
    check('two sites are closed and one came', len(tabs()) == count - 1, len(tabs()))
elif left:
    check('the right tabs are left', tabs() == [f'tab{i}' for i in left], tabs())
elif name == 'narrow':
    check('five are closed', len(tabs()) == count - 5, tabs())
sys.exit(bool(failed))
