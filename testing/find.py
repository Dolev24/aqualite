"""python find.py path\\to\\aqualite.exe   Letters typed right after Ctrl+F, F3 and the other ways to find must go into the find box.
Run it on a hidden desktop. No window is in front there, so what Esc does with the keyboard can't be seen."""
import http.server, os, sys, tempfile, threading, time
out = tempfile.mkdtemp(prefix='aqualite-find-')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
from window import *

CTRL, F, F3, SLASH, ESC = 0x11, 0x46, 0x72, 0xBF, 27
HEAD = b'<title>t</title><script>keys="";own=0;addEventListener("keydown",e=>{if(e.key.length==1&&!e.ctrlKey)top.keys+=e.key},true)</script>'


def pdf():
    parts = [b'<</Type/Catalog/Pages 2 0 R>>', b'<</Type/Pages/Kids[3 0 R]/Count 1>>', b'<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 700]>>']
    body, at = b'%PDF-1.4\n', []
    for i, x in enumerate(parts, 1):
        at.append(len(body))
        body += b'%d 0 obj' % i + x + b'endobj\n'
    return body + b'xref\n0 4\n0000000000 65535 f \n' + b''.join(b'%010d 00000 n \n' % a for a in at) + b'trailer<</Size 4/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF' % len(body)


PAGES = {
    '/': HEAD + b'<body>some zebra words<br><input id=i>',
    '/own': HEAD + b'<script>addEventListener("keydown",e=>{if(e.ctrlKey&&e.key=="f"){own++;e.preventDefault()}})</script><body>zebra',
    '/frame': HEAD + b'<body>zebra<br><iframe src=/ width=500 height=300></iframe>',
    '/x.pdf': pdf(),
}


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        path = self.path.split('?')[0]
        body = PAGES.get(path, b'')
        self.send_response(200)
        self.send_header('Content-Type', 'application/pdf' if path == '/x.pdf' else 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=server.serve_forever, daemon=True).start()
here, wrong = f'http://127.0.0.1:{server.server_port}', []


class Info(C.Structure):
    _fields_ = [('cb', W.DWORD), ('flags', W.DWORD)] + [(n, C.c_void_p) for n in ('active', 'focus', 'capture', 'menu', 'move', 'caret')] + [('r', W.RECT)]


def focus():
    i = Info(cb=C.sizeof(Info))
    u.GetGUIThreadInfo(u.GetWindowThreadProcessId(C.c_void_p(win()), None), C.byref(i))
    return i.focus


def in_box():
    """The engine's find box is a window of its own, not inside ours."""
    f = focus()
    return bool(f) and f != win() and f not in children()


def as_one(h, do):
    """Share the state of the keyboard with that window's thread, not with the real keyboard."""
    me, it = C.windll.kernel32.GetCurrentThreadId(), u.GetWindowThreadProcessId(C.c_void_p(h), None)
    u.AttachThreadInput(me, it, True)
    do()
    u.AttachThreadInput(me, it, False)


def press(vk, *held):
    h, keys = focus(), (C.c_ubyte * 256)()
    scan = u.MapVirtualKeyW(vk, 0) << 16 | 1

    def do():
        for k in held:
            keys[k] = 0x80
        u.SetKeyboardState(keys)
        u.PostMessageW(h, 0x100, vk, scan)
        time.sleep(.03)
        u.PostMessageW(h, 0x101, vk, scan | 3 << 30)
        time.sleep(.02)
        u.SetKeyboardState((C.c_ubyte * 256)())
    as_one(h, do)


def to_page():
    h = children(name='Chrome_WidgetWin_1')[0]
    as_one(h, lambda: u.SetFocus(C.c_void_p(h)))
    time.sleep(.2)


def to_address():
    for m in (0x201, 0x202):
        u.PostMessageW(children(name='Edit')[0], m, 0, 0x50005)
    time.sleep(.3)


def command():
    e = children(name='Edit')[0]
    to_address()
    u.SendMessageW(e, 0xB1, 0, -1)
    for c in '> Find on page':
        u.PostMessageW(e, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, e)
    time.sleep(.1)


find = lambda: press(F, CTRL)
n = 0


def case(name, do=find, path='/', before=lambda at: None, box=True):
    global n
    for wait in (0, .1, .4):
        n += 1
        at = f'{here}{path}?{n}'
        go(at)
        time.sleep(1)
        to_page()
        before(at)
        do()
        time.sleep(wait)
        for c in 'ZEBRA':
            press(ord(c))
        time.sleep(.4)
        got = '' if path == '/x.pdf' else js(at, 'keys').strip('"').replace('/', '')
        ok = in_box() == box and got == ('' if box else 'zebra')
        if ok and box and path != '/x.pdf':
            press(ESC)  # leaves what was found selected
            time.sleep(.3)
            ok = js(at, '[window,...Array.from(frames)].map(w=>w.getSelection()+"").join("")') == '"zebra"'
        if ok and not box:
            ok = js(at, 'own') == '1'
        print('ok   ' if ok else 'WRONG', f'{name}, typed after {wait} s', '' if ok else f'page got {got!r}, keyboard in the box: {in_box()}', flush=True)
        if not ok:
            wrong.append(name)


def open_already(at):
    find()
    time.sleep(.5)
    to_page()


def run(site_keys):
    with open(os.path.join(out, 'settings.txt'), 'w') as f:
        f.write(f'update\t0\nrestore\t0\nslash\t1\nsitekeys\t{site_keys}\n')
    p = start(here + '/')
    try:
        time.sleep(3)
        keep_node()
        to_page()
        find()  # the first time the box needs longer to come
        time.sleep(1)
        if site_keys:
            case('Ctrl+F')
            case('Ctrl+F in a text field', before=lambda at: js(at, 'i.focus()'))
            case('Ctrl+F in a frame', path='/frame', before=lambda at: js(at, 'frames[0].focus()'))
            case('Ctrl+F in the address bar', before=lambda at: to_address())
            case('Ctrl+F in a PDF', path='/x.pdf')
            case('Ctrl+F with the box open', before=open_already)
            case('Ctrl+F in the address bar with the box open', before=lambda at: (open_already(at), to_address()))
            case('F3', lambda: press(F3))
            case('the command', command)
            case('/', lambda: press(SLASH))
            case('a page with its own Ctrl+F', path='/own', box=False)
        else:
            case('Ctrl+F kept from pages', path='/own')
    finally:
        import window
        window.node.kill()
        code = stop(p)
    if code:
        wrong.append(f'it stopped with {code}')


run(1)
run(0)
print('WRONG: ' + ', '.join(dict.fromkeys(wrong)) if wrong else 'all fine')
sys.exit(bool(wrong))
