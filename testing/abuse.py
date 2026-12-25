"""python abuse.py path\\to\\aqualite.exe   What a bad page or file tries: Aqualite has to stay open, and answer.
All parts run at once, each with its own data folder. Name one to run only that. The first run downloads the filter lists."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time

PARTS = ['names', 'closed tab', 'deep folders', 'windows', 'languages', 'reloads']
ADS = ['adsbox-square', 'adsbox970x90', 'adsbox990x90']


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        body = f'<html lang=es><title>{self.path[1:]}</title><p id=a>Los precios subieron un cinco por ciento el año pasado.</p>' + ''.join(f'<div class={c}>x</div>' for c in ADS)
        if self.path == '/again':  # for as long as the first page says
            body += '<script>if(+localStorage.end>Date.now())setTimeout(()=>location.reload(),150)</script>'
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        self.wfile.write(body.encode())


def one(name):
    out = os.path.join(tempfile.gettempdir(), 'aqualite-abuse', name.replace(' ', '-'))
    if name != 'names':  # that one keeps its lists
        shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out, exist_ok=True)
    os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
    server = http.server.ThreadingHTTPServer(('127.0.0.2', 0), Pages)  # the lists leave 127.0.0.1 alone
    threading.Thread(target=server.serve_forever, daemon=True).start()
    here = f'http://127.0.0.2:{server.server_port}'
    write = lambda f, s: open(os.path.join(out, f), 'w', encoding='utf8').write(s)
    write('settings.txt', f'update\t0\nbar\t1\nrestore\t1\nblock\t{int(name == "names")}\ntranslate\the\n')  # Spanish to Hebrew goes through English
    write('tabs.txt', '')
    if name == 'deep folders':
        write('bookmarks.txt', f'{here}/mark\tMark\t0\t' + ' / '.join(['f'] * 20000) + '\n')
    import window as w
    k = w.C.windll.kernel32

    def until(what, secs=20):
        end = time.time() + secs
        while not what():
            assert time.time() < end, 'waited too long'
            time.sleep(.2)

    def slowest(secs):
        """The longest the window took to answer."""
        worst, end = 0, time.time() + secs
        while time.time() < end:
            t, r = time.time(), w.C.c_size_t()
            w.u.SendMessageTimeoutW(w.C.c_void_p(w.win()), 0, 0, 0, 0, 8000, w.C.byref(r))
            worst = max(worst, time.time() - t)
            time.sleep(.01)
        return worst

    p = w.start(here + '/a')
    try:
        until(lambda: w.js(here + '/a', 'document.title') == '"a"')
        time.sleep(1)
        said = globals()['try_' + name.replace(' ', '_')](w, here, until, slowest, p)
        assert p.poll() is None, 'it ended'
        ended = w.stop(p)
        assert ended == 0, f'ended with {ended}'
    except (Exception, SystemExit) as e:
        print('WRONG', name, repr(e), 'exit code', p.poll(), flush=True)
        if p.poll() is None:
            p.kill()
        return False
    print('ok   ', name, said, flush=True)
    return True


def try_names(w, here, until, slowest, p):
    hidden = "[...document.querySelectorAll('div')].filter(d=>getComputedStyle(d).display=='none').map(d=>d.className).join()"
    page = here + '/a'

    def blocks():
        w.js(page, 'location.reload()')
        time.sleep(1.5)
        return w.js(page, hidden) not in ('""', '')
    until(blocks, 90)
    names = json.loads(w.js(page, hidden)).split(',')
    slowest(1)
    w.js(page, "for(let i=0;i<4;i++)chrome.webview.postMessage('aqualite-look'+JSON.stringify([Array(300000).fill('%s'),[]]));0" % names[0])
    long = slowest(6)
    w.js(page, "for(let i=0;i<10;i++)chrome.webview.postMessage('aqualite-look'+JSON.stringify([Array(40000).fill('%s'),[]]));0" % names[0])
    short = slowest(4)
    assert max(long, short) < .3, f'did not answer for {long:.1f} s and {short:.1f} s'
    assert w.js(page, hidden) not in ('""', ''), 'ads are back'
    return f'slowest answer {max(long, short) * 1000:.0f} ms'


def try_closed_tab(w, here, until, slowest, p):
    """The keyboard is on the last tab while a page closes one before it."""
    w.js(here + '/a', "window.one=open('/one');0")
    until(lambda: w.js(here + '/one', 'document.title') == '"one"')
    w.js(here + '/one', "open('/two');0")
    until(lambda: w.js(here + '/two', 'document.title') == '"two"')
    time.sleep(1)
    front = w.text(w.win())
    w.click(-600, 58)  # the address bar
    time.sleep(.5)
    for _ in range(2):  # the buttons, then the tabs
        w.key(0x75)
        time.sleep(.3)
    w.shot(os.path.join(w.D, 'tabs.png'))
    w.js(here + '/a', 'one.close();0')
    time.sleep(1)
    w.shot(os.path.join(w.D, 'closed.png'))
    w.key(13)
    time.sleep(1)
    assert p.poll() is None, 'a key press ended it'
    assert w.text(w.win()) == front, (front, w.text(w.win()))
    return ''


def try_deep_folders(w, here, until, slowest, p):
    w.click(40, 96)
    w.click(40, 96, 0x202)
    slow = slowest(2)
    assert p.poll() is None, 'opening the folder ended it'
    assert slow < 2, f'opening the folder took {slow:.0f} s'
    w.shot(os.path.join(w.D, 'folder.png'))
    w.key(27)
    time.sleep(.3)
    return ''


def try_windows(w, here, until, slowest, p):
    k, gdi = w.C.windll.kernel32, None
    k.OpenProcess.restype = w.C.c_void_p
    h = w.C.c_void_p(k.OpenProcess(0x400, False, p.pid))
    count = lambda: (w.u.GetGuiResources(h, 0), w.u.GetGuiResources(h, 1))
    seen = []
    for i in range(12):
        w.js(here + '/a', f"window.o=open('/w{i}','','width=300,height=300');0")
        until(lambda: len(w.windows()) == 2)
        until(lambda: w.js(here + f'/w{i}', 'document.title') == f'"w{i}"')
        w.js(here + '/a', 'o.close();0')
        until(lambda: len(w.windows()) == 1)
        time.sleep(.3)
        seen.append(count())
    grown = seen[-1][0] - seen[1][0]
    assert grown < 15, f'{grown} fonts and brushes left after 10 windows: {seen}'
    return f'{grown} more fonts and brushes after 10 windows, {seen[-1][1] - seen[1][1]} more icons and windows'


def threads_of(w, p):
    """Counts the threads of the program."""
    import ctypes.wintypes as W
    k = w.C.windll.kernel32

    class Entry(w.C.Structure):
        _fields_ = [('size', W.DWORD), ('use', W.DWORD), ('tid', W.DWORD), ('pid', W.DWORD), ('a', W.LONG), ('b', W.LONG), ('c', W.DWORD)]
    k.CreateToolhelp32Snapshot.restype = w.C.c_void_p

    def threads():
        snap, e, n = w.C.c_void_p(k.CreateToolhelp32Snapshot(4, 0)), Entry(size=w.C.sizeof(Entry)), 0
        more = k.Thread32First(snap, w.C.byref(e))
        while more:
            n += e.pid == p.pid
            more = k.Thread32Next(snap, w.C.byref(e))
        k.CloseHandle(snap)
        return n
    return threads


def try_languages(w, here, until, slowest, p):
    threads = threads_of(w, p)
    at = here + '/a'
    w.js(at, "{const a=Element.prototype.attachShadow;Element.prototype.attachShadow=function(){return window.S=a.call(this,{mode:'open'})}}0")
    w.js(at, "getSelection().selectAllChildren(document.getElementById('a'))")
    w.js(at, 'right:40,25')
    time.sleep(.8)
    for _ in range(3):
        w.key(0x28)
        time.sleep(.05)
    w.shot(os.path.join(w.D, 'menu.png'))
    before = threads()
    w.key(13)
    time.sleep(.5)
    chosen = lambda: w.js(at, "[...window.S.querySelectorAll('select')].map(e=>e.value).join()")
    until(lambda: chosen() == '"es,he"', 5)
    # the number of the box isn't known to the page, but there are few
    w.js(at, "for(let r=0;r<200;r++)for(let n=1;n<60;n++)chrome.webview.postMessage(`translate ${n} es ${['fr','de','it','en'][r%4]}`);0")
    most = 0
    for _ in range(20):
        most = max(most, threads())
        time.sleep(.05)
    assert most - before < 15, f'{most - before} more threads'
    # the language that was chosen last still comes: it was part of the download for the one before
    until(lambda: 'percent' in w.js(at, "window.S.querySelector('[role=status]').textContent"), 45)
    return f'{most - before} more threads at most, and the last language came'


def try_reloads(w, here, until, slowest, p):
    """A page that is being translated loads itself again and again while its language downloads."""
    threads = threads_of(w, p)
    w.click(-300, 58)
    until(lambda: os.path.isdir(os.path.join(w.D, 'translate')), 5)
    before = threads()
    w.js(here + '/a', "localStorage.end=Date.now()+8000;location='/again';0")
    most, end = 0, time.time() + 8
    while time.time() < end:
        most = max(most, threads())
        time.sleep(.05)
    assert most - before < 15, f'{most - before} more threads'
    until(lambda: any('א' <= c <= 'ת' for c in w.js(here + '/again', 'a.innerText')), 45)
    return f'{most - before} more threads at most, and the page was translated in the end'


if len(sys.argv) > 2:
    sys.exit(not one(' '.join(sys.argv[2:])))
running = [subprocess.Popen([sys.executable, '-X', 'utf8', os.path.abspath(__file__), sys.argv[1], name]) for name in PARTS]
wrong = sum(r.wait() != 0 for r in running)
print('all ok' if not wrong else f'{wrong} wrong')
sys.exit(wrong != 0)
