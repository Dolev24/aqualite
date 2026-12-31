"""python narrow.py path\\to\\aqualite.exe [part]   Windows as narrow as a chat: nothing on the toolbar or between the tabs overlaps at
any width, and what has no room is in the menu. Needs a desktop of its own. Four parts run at once."""
import concurrent.futures, http.server, os, shutil, subprocess, sys, tempfile, threading, time

# settings, tabs ("*" the one in front, "^" pinned, "+" in a group), more for the program
PARTS = {
    'one': ('', '*a', {}),
    'two': ('', '*a b', {}),
    'many': ('', 'a b c d e f g *h i j k l', {}),
    'wide tabs': ('tabsize\t3\n', 'a *b c', {}),
    'pins': ('', 'a^ b^ c^ d^ e^ f^ g^ h^ i j *k l', {}),
    'pin in front': ('', 'a^ b^ c^ d^ e^ *f^ g^ h^ i j k l', {}),
    'group': ('', 'a *b+ c+ d', {}),
    'home button': ('homebutton\t1\nbar\t1\n', '*a b', {}),
    'side': ('side\t1\n', '*a b c', {}),
    'side right': ('side\t1\nsideright\t1\n', '*a b c', {}),
    'large': ('', '*a b c', {'AQUALITE_DPI': '144'}),
    'pop-up': ('', '*a', {}),
    'pages': ('', '*a', {}),
}
if len(sys.argv) < 3:
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        wrong = sum(pool.map(lambda name: subprocess.call([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) != 0, PARTS))
    print('all ok' if not wrong else f'{wrong} parts wrong')
    sys.exit(wrong != 0)

name = sys.argv[2]
settings, tabs, more = PARTS[name]
out = os.path.join(tempfile.gettempdir(), 'aqualite-narrow-' + name.replace(' ', '-'))
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], **more)
os.environ.pop('AQUALITE_PORT', None)
import window
from window import *


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def do_GET(self):
        body = f'<title>{self.path[1:]}</title><body style="background:#18181b;color:#eee">chat'.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
here, S = f'http://127.0.0.1:{server.server_port}/', int(more.get('AQUALITE_DPI', 96)) / 96
FRONT = next(t.strip('*^+') for t in tabs.split() if '*' in t)
for f, words in (('settings.txt', 'update\t0\nrestore\t1\nlivesearch\t0\n' + settings),
                 ('bookmarks.txt', ''.join(f'{here}mark{i}\tmark{i}\n' for i in range(3))),
                 ('tabs.txt', ''.join(f"{here}{t.strip('*^+')}\t{t.strip('*^+')}\t{int('*' in t)}\t{'pin' if '^' in t else 'group|1|0|7|Work' if '+' in t else ''}\n" for t in tabs.split()))):
    with open(os.path.join(out, f), 'w', encoding='utf8') as o:
        o.write(words)
failed = []


def check(what, ok, *seen):
    if not ok:
        print('WRONG', f'{name}: {what}', *seen, flush=True)
    failed.extend([] if ok else [what])


class Eyes:
    """What a screen reader is told of the window: names and places of everything that can be pressed."""
    CODE = r'''Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$w=[Windows.Automation.AutomationElement]::FromHandle([IntPtr]%d); $all=[Windows.Automation.Condition]::TrueCondition
while([Console]::In.ReadLine()){ $o=foreach($e in $w.FindAll('Children',$all)){ try{ $r=$e.Current.BoundingRectangle; if($r.Width -gt 0 -and $e.Current.ClassName -eq ''){ '{0}|{1}|{2}|{3}|{4}' -f [int]$r.X,[int]$r.Y,[int]$r.Right,[int]$r.Bottom,$e.Current.Name } }catch{} }; [Console]::Out.WriteLine(($o -join "`t")) }'''

    def __init__(self):
        self.p = subprocess.Popen(['powershell', '-NoProfile', '-Command', self.CODE % win()], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding='utf8')

    def see(self):
        self.p.stdin.write('go\n')
        self.p.stdin.flush()
        zero = W.POINT(0, 0)
        u.ClientToScreen(C.c_void_p(win()), C.byref(zero))
        found = [x.split('|', 4) for x in self.p.stdout.readline().strip('\n').split('\t') if x.count('|') >= 4]
        return [(x[4], (int(x[0]) - zero.x, int(x[1]) - zero.y, int(x[2]) - zero.x, int(x[3]) - zero.y)) for x in found]


def client():
    r = W.RECT()
    u.GetClientRect(C.c_void_p(win()), C.byref(r))
    return r.right, r.bottom


def wide(w, h=600):
    u.SetWindowPos(C.c_void_p(win()), None, 0, 0, int(w * S), int(h * S), 0x16)
    rest(2)


def picture(what):
    shot(os.path.join(out, what + '.png'))
    shot(os.path.join(out, what + '.png'))  # the first can come before a part is drawn


def letters(words):
    e = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(e, msg, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(e, 0xB1, 0, -1)
    for c in words:
        u.PostMessageW(e, 0x102, ord(c), 0)
    rest()
    return e


def address():
    r = W.RECT()
    e = children(name='Edit')[0]
    u.GetWindowRect(C.c_void_p(e), C.byref(r))
    return r.right - r.left


def meets(a, b):
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]


def look(eyes, tag, bare=False):
    seen, (w, h) = eyes.see(), client()
    # what is in the page area, and the box a screen reader finds twice, is not ours to judge
    seen = [(n, r) for n, r in seen if n]
    names = [n for n, _ in seen]
    check(f'{tag}: the window buttons are there', all(n in names for n in ('Minimise', 'Maximise', 'Close window')), names)
    for n, r in seen:
        check(f'{tag}: "{n}" is inside the window', r[0] >= 0 and r[2] <= w, r, w)
    for i, (n, r) in enumerate(seen):
        for m, q in seen[i + 1:]:
            within = lambda a, b: a[0] >= b[0] and a[2] <= b[2] and a[1] >= b[1] and a[3] <= b[3]
            button = lambda x: x.startswith('Close ') or 'ute' in x
            check(f'{tag}: "{n}" and "{m}" are apart', not meets(r, q) or button(m) and within(q, r) or button(n) and within(r, q), r, q)
    if not bare:
        check(f'{tag}: the tab in front shows', any(n.split(',')[0] == FRONT for n in names), names)
        check(f'{tag}: the address can be read', address() >= 60 * S, address())
    # some of the top row has to be left to move the window by
    zero = W.POINT(0, 0)
    u.ClientToScreen(C.c_void_p(win()), C.byref(zero))
    free = sum(u.SendMessageW(win(), 0x84, 0, (zero.y + int(20 * S)) << 16 | (zero.x + x) & 0xffff) == 2 for x in range(w))
    check(f'{tag}: there is a place to move the window by', free >= 14 * S, free)
    return names


def inside(h):
    r, me = W.RECT(), W.RECT()
    u.GetWindowRect(C.c_void_p(h), C.byref(r))
    u.GetWindowRect(C.c_void_p(win()), C.byref(me))
    return r.left >= me.left and r.right <= me.right


p = start(size=(int(1280 * S), int(860 * S)))
try:
    end = time.time() + 8
    while not text(win()).startswith(FRONT) and time.time() < end:
        time.sleep(.03)
    time.sleep(1)
    if name == 'pop-up':
        first = win()
        js(here, "window.open('/popup', 'x', 'width=340,height=600')")
        end = time.time() + 8
        while len(windows()) < 2 and time.time() < end:
            time.sleep(.05)
        window.at = next((h for h in windows() if h != first), None)
        check('it opens', window.at)
        time.sleep(1.5)
        rest()
        got = js(here + 'popup', 'innerWidth')
        check('it is as wide as the site asked', got == '340', got)
        look(Eyes(), 'as it opens', True)
        picture('popup')
        wide(100)
        look(Eyes(), 'smallest', True)
        picture('smallest')
    elif name == 'pages':
        wide(100)
        for what, command in (('New tab', 'new tab'), ('Settings', 'settings'), ('History and tabs', 'history'), ('Downloads', 'downloads'), ('Extensions', 'add-ons'), ('Bookmarks', 'bookmarks'), ('Help', 'help')):
            key(13, letters('> ' + command))
            time.sleep(.8)
            rest()
            picture(what)
    else:
        eyes = Eyes()
        wide(100)
        least = client()[0] / S
        check('it gets as narrow as a chat', S > 1 or least <= (425 if 'side' in name else 305), least)
        for w in [100, 340, 356, 380, 400, 420, 440, 460, 476, 480, 500, 520, 560, 600, 640, 700, 740, 800, 1000, 1280]:
            wide(max(w, 316) if S > 1 else w)  # the pretended size is unknown to Windows' own limit
            names = look(eyes, f'{int(client()[0] / S)} wide')
            if w in (100, 380, 480, 640):
                picture(str(w))
        if name == 'two':
            wide(100)
            # Volume, below New tab, New window, Private window, Reopen, Forward, Ad blocking; extensions have their button
            for downs, what in ((0, 'menu'), (8, 'lighting'), (6, 'blocking'), (7, 'volume')):
                click(-22, 58)
                click(-22, 58, 0x202)
                end = time.time() + 5
                while not dialogs('#32768') and time.time() < end:
                    time.sleep(.05)
                time.sleep(.4)
                if not downs:
                    shot(os.path.join(out, 'menu.png'), dialogs('#32768')[0])
                    key(0x1B)
                for _ in range(downs):
                    key(0x28)
                    time.sleep(.05)
                if downs:
                    key(13)
                time.sleep(.8)
                if what == 'lighting':
                    box = dialogs('Aqualite dark mode')
                    check('the lighting opens from the menu', box)
                    if box:
                        shot(os.path.join(out, 'lighting.png'), box[0])
                        u.PostMessageW(box[0], 0x10, 0, 0)
                        click(200, 300)
                        time.sleep(.5)
                if what == 'blocking':
                    box = dialogs('#32768')
                    check('the ad blocking opens from the menu', box)
                    if box:
                        shot(os.path.join(out, 'blocking.png'), box[0])
                        key(0x1B)
                        time.sleep(.5)
            box = [h for h in children(name='ListBox') if text(h) == 'Sound' and u.IsWindowVisible(C.c_void_p(h))]
            check('the volume opens from the menu, inside the window', box and inside(box[0]), box)
            picture('volume')
            letters('mark')
            picture('typing')
            # to the side while the window is too narrow for that
            key(13, letters('> tabs on the side'))
            time.sleep(1)
            check('tabs that go to the side widen it', client()[0] == 420, client())
            look(eyes, 'put at the side')
finally:
    window.at = None
    for h in windows():
        u.PostMessageW(h, 0x10, 0, 0)
    try:
        p.wait(20)
    except subprocess.TimeoutExpired:
        p.kill()
        check('it closes', False)
print('ok   ' if not failed else 'WRONG', name, flush=True)
sys.exit(bool(failed))
