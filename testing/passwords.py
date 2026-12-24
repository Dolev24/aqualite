"""python passwords.py path\\to\\aqualite.exe   Imports made-up passwords from a CSV file and lets a login page on this PC be filled in."""
import http.server, json, os, shutil, sqlite3, sys, tempfile, threading, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-passwords')
shutil.rmtree(out, True)
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
os.environ.setdefault('AQUALITE_PORT', '39781')
from window import *

HERE = 'http://127.0.0.1:39782'
WORD = 'made-up, "1" שלום '
FORM = b'<title>Login</title><form action=/in method=post><input id=u name=user autocomplete=username><input id=p name=pass type=password autocomplete=current-password><button>Go</button></form>'


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('content-type', 'text/html')
        self.end_headers()
        self.wfile.write(FORM)

    def log_message(self, *a):
        pass


def filled():
    """What the engine filled in by itself, after a while."""
    for _ in range(20):
        got = js(HERE, '[document.querySelector("#u").value, document.querySelector("#p").value]')
        if got.startswith('["') and got != '["",""]':
            break
        time.sleep(.3)
    return got


def command(words):
    edit = children(name='Edit')[0]
    for msg in (0x201, 0x202):
        u.PostMessageW(edit, msg, 0, 0x50005)
    u.SendMessageW(edit, 0xB1, 0, -1)
    time.sleep(.3)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, edit)


def choose(file):
    """In the window of Windows that asks for a file."""
    for _ in range(100):
        d = dialogs()
        box = [c for c in children(d[0], 'Edit')] if d else []
        if box:
            break
        time.sleep(.1)
    time.sleep(.7)
    b = C.create_unicode_buffer(file)
    u.SendMessageW(box[0], 0xC, 0, C.addressof(b))
    u.PostMessageW(d[0], 0x111, 1, 0)
    for _ in range(100):
        if not u.IsWindow(C.c_void_p(d[0])):
            return
        time.sleep(.1)
    raise SystemExit('the file window stayed open')


def kept():
    """How many passwords are in the engine's list. Only once the engine has stopped."""
    for _ in range(30):
        try:
            db = sqlite3.connect(os.path.join(out, 'web', 'EBWebView', 'Default', 'Login Data'), timeout=.2)
            n = db.execute('select count(*) from logins').fetchone()[0]
            db.close()
            return n
        except sqlite3.OperationalError:
            time.sleep(.2)


def import_(rows, picture):
    """Message boxes can't be read as text, so there is a picture."""
    file = os.path.join(out, 'made-up.csv')
    with open(file, 'w', encoding='utf8', newline='') as f:
        f.write('name,url,username,password,note\r\n' + ''.join(','.join('"%s"' % c.replace('"', '""') for c in r) + '\r\n' for r in rows))
    command('Import passwords')
    choose(file)
    for _ in range(50):
        if dialogs():
            break
        time.sleep(.1)
    time.sleep(.5)
    shot(os.path.join(out, picture), dialogs()[0])
    answer()
    os.remove(file)
    assert waits(), 'nothing was kept for the next start'


def waits():
    return os.path.exists(os.path.join(out, 'passwords-in.dat'))


if __name__ == '__main__':
    threading.Thread(target=http.server.ThreadingHTTPServer(('127.0.0.1', 39782), Page).serve_forever, daemon=True).start()
    p = start(HERE + '/')
    time.sleep(4)
    assert js(HERE, 'document.querySelector("#p").value') == '""'
    mine = ['here', HERE + '/login?a=1', 'ann', WORD, '']
    import_([mine, ['app', 'android://x@com.example/', 'ann', 'made-up-2', '']], 'ready.png')
    assert stop(p) == 0
    p = start(HERE + '/')  # at once, while the engine may still be closing
    time.sleep(3)
    shot(os.path.join(out, 'added.png'))
    assert json.loads(filled()) == ['ann', WORD], filled()
    assert not waits()
    import_([mine, ['b', 'https://example.com/', 'bob', 'made-up-3', '']], 'ready-again.png')
    assert stop(p) == 0
    assert kept() == 1
    p = start(HERE + '/')
    time.sleep(3)
    shot(os.path.join(out, 'again.png'))
    assert json.loads(filled()) == ['ann', WORD], filled()
    assert stop(p) == 0
    assert kept() == 2, kept()
    for folder, _, files in os.walk(out):
        for f in files:
            try:
                data = open(os.path.join(folder, f), 'rb').read()
            except OSError:
                continue
            assert b'made-up' not in data and 'made-up'.encode('utf-16-le') not in data, f'readable in {f}'
    print('ok, pictures in', out)
