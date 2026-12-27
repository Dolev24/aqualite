"""python shield.py path\\to\\aqualite.exe   The shield in the toolbar and its number stand in the middle of their button.
Needs a debug build (AQUALITE_DPI pretends a scaling) and a desktop of its own. All scalings run at once.
The first run downloads the filter lists. Pictures are left in Temp, in aqualite-shield."""
import http.server, os, shutil, subprocess, sys, tempfile, threading, time

HOME = os.path.join(tempfile.gettempdir(), 'aqualite-shield')
LISTS = os.path.join(HOME, 'lists')
# name: scaling, settings, width of the window
PARTS = {
    '100': (96, '', 1280), '125': (120, '', 1280), '150': (144, '', 1280), '200': (192, '', 1500),
    'light': (96, 'theme\t7\n', 1280), 'narrow': (96, '', 640), 'compact': (96, 'compact\t1\n', 1280),
}
if len(sys.argv) < 3:
    if not os.path.exists(os.path.join(LISTS, 'filters.dat')):
        os.makedirs(LISTS, exist_ok=True)
        subprocess.run([sys.argv[1], '--update-filters'], env=dict(os.environ, AQUALITE_DATA=LISTS), timeout=120)
    runs = [subprocess.Popen([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) for name in PARTS]
    wrong = sum([r.wait() != 0 for r in runs])
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
dpi, settings, wide = PARTS[name]
out = os.path.join(HOME, name)
shutil.rmtree(out, ignore_errors=True)
shutil.copytree(LISTS, out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none', AQUALITE_DPI=str(dpi))
os.environ.pop('AQUALITE_PORT', None)
from window import *


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        body = f'<title>{self.path[1:]}</title>'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.2', 0), Pages)  # the lists leave 127.0.0.1 alone
threading.Thread(target=server.serve_forever, daemon=True).start()
here = f'http://127.0.0.2:{server.server_port}/'
with open(os.path.join(out, 'settings.txt'), 'w', encoding='utf8') as f:
    f.write('update\t0\nrestore\t0\n' + settings)
px = lambda v: v * dpi // 96
STRIP, GAP, HIGH = (32, 2, 30) if 'compact' in settings else (38, 4, 32)
failed = []


def button(place, w):
    """Left and right of a button; `place`: how many of the 34 wide ones stand to the right of it."""
    right = W.RECT()
    u.GetClientRect(C.c_void_p(win()), C.byref(right))
    right = right.right - px(6) - place * (px(34) + px(2))
    return right - px(w), right


def look(what):
    """The toolbar without the frame around the window."""
    rest()
    file, r, o = os.path.join(out, what + '.png'), W.RECT(), W.POINT()
    shot(file)
    u.GetWindowRect(C.c_void_p(win()), C.byref(r))
    u.ClientToScreen(C.c_void_p(win()), C.byref(o))
    x, y = o.x - r.left, o.y - r.top
    pic, top = Image.open(file), y + px(STRIP) + px(GAP)
    pic = pic.crop((x, top, pic.width, top + px(HIGH)))
    pic.save(file)
    return pic


def ink(pic, left, right):
    """Where something is drawn between `left` and `right`: first and last column, first and last row."""
    part = pic.crop((left, 0, right, pic.height))
    back, dots = part.getpixel((0, 0)), part.load()
    if back != pic.getpixel((2, 2)):
        return None  # not the bar: something is still drawn over it
    far = [(x, y) for x in range(part.width) for y in range(part.height) if sum(abs(a - b) for a, b in zip(dots[x, y], back)) > 90]
    if not far:
        return None
    xs, ys = [x for x, _ in far], [y for _, y in far]
    return min(xs), max(xs) + 1, min(ys), max(ys) + 1


def shield(pic):
    return pic.crop((button(4, 52)[0], 0, button(4, 52)[1], pic.height))


def when(what, right):
    """The first picture for which `right` holds; other programs can keep the PC busy. None after 20 seconds."""
    begin = time.time()
    while time.time() < begin + 20:
        pic = look(what)
        if right(pic):
            print(f'      {name}: {what}, seen after {time.time() - begin:.1f} s', flush=True)
            return pic
        time.sleep(.1)
    print('WRONG', f'{name}: {what} was never seen', flush=True)
    failed.append(what)


def middle(what, right):
    l, r = button(4, 52)
    pic = when(what, lambda pic: ink(pic, l, r) and right(pic))
    if not pic:
        return None
    a, b, t, d = ink(pic, l, r)
    left, right = a, r - l - b
    ok = abs(left - right) <= max(2, px(2)) and min(left, right) >= 0
    print('ok   ' if ok else 'WRONG', f'{name}: {what}, {left} px free at the left and {right} at the right, rows {t} to {d}', flush=True)
    failed.extend([] if ok else [what])
    return pic


def lit(pic):
    """Where the button is coloured under the mouse, from its own edges."""
    l, r = button(4, 52)
    row = [x for x in range(l - 8, r + 8) if pic.getpixel((x, px(HIGH) // 2)) != pic.getpixel((l - 1, px(HIGH) // 2))]
    return row and (row[0] - l, row[-1] + 1 - r)


def grey(pic):
    """The shield itself has no accent colour, as when ads are allowed."""
    l, r = button(4, 52)
    a = l + ink(pic, l, r)[0]
    return all(max(c) - min(c) < 40 for x in range(a, a + px(12)) for c in [pic.getpixel((x, px(HIGH) // 2))])


p = start(here + 'a', size=(wide, 700))
try:
    end = time.time() + 40
    while js(here, 'document.title') != '"a"' and time.time() < end:
        time.sleep(.2)
    had, last = 0, None
    for n in (0, 7, 42, 100, 888, 1500):
        js(here, f"left={n - had};for(let i={had};i<{n};i++){{let a=new Image();a.onerror=()=>left--;a.src='https://securepubads.g.doubleclick.net/tag/js/gpt.js?'+i}}0")
        had, end = n, time.time() + 20
        while js(here, 'left') != '0':  # until each of them was refused
            assert time.time() < end, 'not all of them were blocked'
            time.sleep(.2)
        time.sleep(.5)
        pic = middle(f'{n} blocked', lambda pic: not grey(pic) and (not last or shield(pic).tobytes() != last))
        last = pic and shield(pic).tobytes()
    l, r = button(4, 52)
    y = px(STRIP + GAP + HIGH // 2)
    u.SendMessageW(win(), 0x200, 0, y << 16 | (l + r) // 2)
    if when('mouse on it', lambda pic: lit(pic) in ((0, 0), (0, 1))):  # GDI+ colours one more at the right, on every button
        print('ok   ', f'{name}: lit as wide as the button', flush=True)
    u.SendMessageW(win(), 0x200, 0, 5 << 16 | 5)
    u.PostMessageW(win(), 0x207, 0, y << 16 | (l + r) // 2)
    u.PostMessageW(win(), 0x208, 0, y << 16 | (l + r) // 2)
    u.PostMessageW(win(), 0x200, 0, 5 << 16 | 5)
    pic = middle('ads allowed here', grey)
    for i, what in enumerate(('menu', 'extensions', 'sound', 'dark')):
        l, r = button(i, 34)
        a, b, t, d = pic and ink(pic, l, r) or (0, 0, 0, 0)
        print(f'      {name}: beside it, {what}: {a} px free at the left and {r - l - b} at the right, rows {t} to {d}', flush=True)
finally:
    p.kill()
sys.exit(bool(failed))
