"""python enter.py path\\to\\aqualite.exe   What Enter does in the boxes for typing, and which tabs have a cross.
A stand-in answers for the search engine, late. Run it on a hidden desktop.
With a debug build and AQUALITE_MOUSE=none it tries the mouse on the tabs too."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.parse
out = os.path.join(tempfile.gettempdir(), 'aqualite-enter')
shutil.rmtree(out, ignore_errors=True)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
os.environ.setdefault('AQUALITE_PORT', '39481')
late = 1.2


class Engine(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        path, _, query = self.path.partition('?')
        body, kind = f'<title>{path[1:].replace("tab", "Tab ")}</title><body style="height:2000px">{path}'.encode(), 'text/html'
        if path == '/ac':
            time.sleep(late)
            words = urllib.parse.parse_qs(query).get('q', [''])[0]
            body, kind = json.dumps([words, [words + ' ' + w for w in ('one', 'two', 'three')]]).encode(), 'application/json'
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Engine)
threading.Thread(target=server.serve_forever, daemon=True).start()
here = f'http://127.0.0.1:{server.server_port}'
os.environ['AQUALITE_SUGGEST'] = here + '/ac?q='
from window import *

now, failed = int(time.time()), []
# "livesearch" is what "ask" is called on the branch with live suggestions
SET = 'update\t0\ncopied\t0\nask\t1\nlivesearch\t1\nrestore\t1\n'
write = lambda name, rows: open(os.path.join(D, name), 'w', encoding='utf8').write(rows)
read = lambda name: open(os.path.join(D, name), encoding='utf8').read()
write('settings.txt', SET)
write('history.txt', ''.join(f'{here}/zebra{i}\tZebra {i}\t{now - 60 * i}\n' for i in range(1, 6)) + f'https://www.example.com/\tExample Domain\t{now - 900}\n' * 3)
write('tabs.txt', ''.join(f'{here}/tab{i}\tTab {i}\t{int(i == 1)}\n' for i in range(1, 13)))


def check(name, ok, *more):
    print('ok  ' if ok else 'FAIL', name, *(more if not ok else ()), flush=True)
    failed.extend([] if ok else [name])


def until(f, wait=6):
    end = time.time() + wait
    while not f() and time.time() < end:
        time.sleep(.05)
    return f()


def edit():
    return children(name='Edit')[0]


def boxes():
    """The list under the address bar, and the one of our own pages."""
    lists = children(name='ListBox')
    drop = [c for c in lists if text(c) == 'Suggestions'][0]
    return drop, [c for c in lists if c != drop and u.IsWindowVisible(C.c_void_p(c))]


def said(box):
    found = []
    for i in range(u.SendMessageW(box, 0x18B, 0, 0) if u.IsWindowVisible(C.c_void_p(box)) else 0):
        b = C.create_unicode_buffer(900)
        u.SendMessageW(box, 0x189, i, C.addressof(b))
        found.append(b.value)
    return found


def rows():
    return said(boxes()[0])


def chosen():
    return u.SendMessageW(boxes()[0], 0x188, 0, 0)


def type_in(words, box=None):
    box = box or edit()
    if box == edit():
        for m in (0x201, 0x202):
            u.PostMessageW(box, m, 0, 0x50005)
        time.sleep(.2)
    b = C.create_unicode_buffer('')
    u.SendMessageW(box, 0xC, 0, C.addressof(b))
    for c in words:
        u.PostMessageW(box, 0x102, ord(c), 0)
    time.sleep(.4)


def own_page(name):
    type_in('> ' + name)
    key(13, edit())
    assert until(lambda: '/' not in text(edit()) and len([c for c in children(name='Edit') if u.IsWindowVisible(C.c_void_p(c))]) > 1), (name, text(win()))
    time.sleep(.4)
    return [c for c in children(name='Edit') if c != edit() and u.IsWindowVisible(C.c_void_p(c))][0]


class Eyes:
    """What a screen reader is told of the window: names and places of everything that can be pressed."""
    CODE = r'''Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$w=[Windows.Automation.AutomationElement]::FromHandle([IntPtr]%d); $all=[Windows.Automation.Condition]::TrueCondition
while([Console]::In.ReadLine()){ $o=foreach($e in $w.FindAll('Children',$all)){ try{ $r=$e.Current.BoundingRectangle; if($r.Width -gt 0){ '{0}|{1}|{2}|{3}|{4}' -f [int]$r.X,[int]$r.Y,[int]$r.Right,[int]$r.Bottom,$e.Current.Name } }catch{} }; [Console]::Out.WriteLine(($o -join "`t")) }'''

    def __init__(self):
        self.p = subprocess.Popen(['powershell', '-NoProfile', '-Command', self.CODE % win()], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding='utf8')

    def see(self):
        self.p.stdin.write('go\n')
        self.p.stdin.flush()
        r = W.RECT()
        u.GetWindowRect(C.c_void_p(win()), C.byref(r))
        zero = W.POINT(0, 0)
        u.ClientToScreen(C.c_void_p(win()), C.byref(zero))
        found = [x.split('|', 4) for x in self.p.stdout.readline().strip('\n').split('\t') if x.count('|') >= 4]
        return [(x[4], [int(x[0]) - zero.x, int(x[1]) - zero.y, int(x[2]) - zero.x, int(x[3]) - zero.y]) for x in found]

    def tabs(self):
        return [(n, r) for n, r in self.see() if n.startswith('Tab ') and ', ' in n]  # the page itself has no address in its name

    def crosses(self):
        return [n for n, _ in self.see() if n.startswith('Close Tab ')]


def mouse(x, y, *msgs):
    for m in (0x200, *msgs):
        u.SendMessageW(win(), m, 0, y << 16 | x)  # not posted, or Windows says in between that the real mouse is elsewhere


p = start()
eyes = None
try:
    assert until(win)
    time.sleep(3)
    eyes = Eyes()

    # ---- tabs ----
    tabs = eyes.tabs()
    scale = u.GetDpiForWindow(C.c_void_p(win())) / 96
    check('twelve narrow tabs', len(tabs) == 12 and tabs[0][1][2] - tabs[0][1][0] < 160 * scale, tabs)
    front = [n for n in eyes.crosses()]
    check('only the front tab has a cross', len(front) == 1, front)
    cross = lambda r: (int(r[2] - 18 * scale), (r[1] + r[3]) // 2)
    n = len(tabs)
    x, y = cross(tabs[5][1])
    for m in (0x201, 0x202):  # no mouse move before it, so the cross isn't there
        u.PostMessageW(win(), m, 0, y << 16 | x)
    time.sleep(.8)
    check('a hidden cross does not close the tab', len(eyes.tabs()) == n, eyes.tabs())
    check('it goes to that tab', until(lambda: 'Tab 6' in text(win())), text(win()))
    if 'AQUALITE_MOUSE' in os.environ:
        x, y = cross(tabs[8][1])
        mouse(x, y)
        time.sleep(.3)
        check('the tab under the mouse has a cross too', [c.split(',')[0] for c in eyes.crosses()] == ['Close Tab 6', 'Close Tab 9'], eyes.crosses())
        for left in (n - 1, n - 2, n - 3, n - 4):
            mouse(x, y, 0x201, 0x202)
            time.sleep(.5)
            now_tabs = eyes.tabs()
            check(f'closing in a row, the mouse stays where it is: {left} left', len(now_tabs) == left, now_tabs)
            check('and the tabs keep their width', now_tabs[0][1] == tabs[0][1], now_tabs[0], tabs[0])
        x, y = cross(tabs[5][1])
        for left in (n - 5, n - 6):  # the front one
            mouse(x, y, 0x201, 0x202)
            time.sleep(1)
            check(f'the same from the front tab on: {left} left', len(eyes.tabs()) == left, eyes.tabs())
    else:
        print('--   the mouse was not tried: that needs a debug build and AQUALITE_MOUSE=none')

    # ---- address bar ----
    type_in('blue wh')
    first = rows()
    check('words are searched for first', first and first[0].startswith('blue wh') and 'Search with' in first[0], first)
    check('nothing is really chosen', chosen() == -1, chosen())
    check('late rows come', until(lambda: any('blue wh one' in r for r in rows()), 5), rows())
    check('they do not move the first one', rows()[0] == first[0] and chosen() == -1, first, rows())
    check('nothing is there twice', len(set(rows())) == len(rows()), rows())
    key(0x28, edit())
    time.sleep(.2)
    check('an arrow goes on from the first one', chosen() == 1, chosen())
    key(27, edit())
    time.sleep(.3)
    check('Esc leaves the choice, or closes the list', chosen() == -1 or not rows(), chosen())

    for words, want in (('127.0', '127.0.0.1'), ('example.com', 'example.com')):
        for wait in (.0, 2.):
            type_in(words)
            time.sleep(wait)
            top = rows()[0]
            key(13, edit())
            # what the row says, and where Enter went
            check(f'"{words}" after {wait} s: Enter opens the first row', until(lambda: want in text(edit())) and (want.strip('/') in top.lower()), top, text(edit()))
            time.sleep(.7)
    type_in('example.com')
    check('the address is there once', sum('example.com' in r and 'Search' not in r for r in rows()) == 1, rows())
    type_in('6*7')
    check('a sum has its answer', any('42' in r for r in rows()), rows())
    type_in('@history zebra 3')
    top = rows()[0]
    key(13, edit())
    check('"@history" opens the first one found', until(lambda: '/zebra' in text(edit()) and text(edit()).rpartition('/')[2] in top), top, text(edit()))
    type_in('@history zebra')
    r, drop, had = W.RECT(), boxes()[0], rows()
    u.GetClientRect(C.c_void_p(drop), C.byref(r))
    u.PostMessageW(drop, 0x201, 1, r.bottom // len(had) * 3 // 2 << 16 | r.right - 20)
    time.sleep(.1)
    check('the cross takes a page out of the list and opens nothing', until(lambda: rows() == had[:1] + had[2:], 3) and '@history' in text(edit()), had, rows(), text(edit()))
    for m in (0x202, 0x203, 0x202):  # Windows makes a double click of a fast second one
        u.PostMessageW(drop, m, 1, r.bottom // len(had) * 3 // 2 << 16 | r.right - 20)
    check('a fast second click takes out the next one', until(lambda: rows() == had[:1] + had[3:], 3) and '@history' in text(edit()), had, rows(), text(edit()))
    type_in('')
    key(27, edit())

    # ---- search in our own pages ----
    find = own_page('Search tabs and history')
    type_in('zebra', find)
    listed = said(boxes()[1][0])
    group = [i for i, r in enumerate(listed) if 'as a group' in r]
    check('opening all of them comes last', group and group[0] == len(listed) - 1, listed)
    key(13, find)
    check('Enter in the history opens the best match', until(lambda: '/zebra' in text(edit())), text(edit()))
    time.sleep(.5)
    check('and not all of them', sum('zebra' in x[0].lower() for x in eyes.see()) <= 4, eyes.see())

    find = own_page('Settings')
    type_in('hide the cross', find)
    lists = boxes()[1]
    key(13, find)
    time.sleep(.6)
    check('Enter in the settings search changes nothing', 'hidecross\t1' not in read('settings.txt'), read('settings.txt'))
    key(13, lists[0])
    check('a second Enter does', until(lambda: 'hidecross\t1' in read('settings.txt'), 3))
    time.sleep(.5)
    check('without crosses there are none', not [x for x in eyes.see() if x[0].startswith('Close ') and x[0] != 'Close window'], eyes.see())
finally:
    if eyes:
        eyes.p.kill()
    code = stop(p)
check('it stops well', code == 0, code)
print('FAILED: ' + ', '.join(failed) if failed else 'all fine')
sys.exit(bool(failed))
