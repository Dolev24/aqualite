"""python last.py path\\to\\aqualite.exe   Closing the last tab closes the browser, and the next start doesn't bring that tab
back. Closing the window does keep its tabs. All parts run at once, each with its own data folder. All but the ones that wait
happen within 20 seconds of the start, before the tabs are written down by themselves."""
import http.server, os, subprocess, sys, tempfile, threading, time

# name: settings, sites, tabs, the page to start with, the one in front, what is done, the tabs that are kept
PARTS = {
    'closed one by one': ('', '', 'ab', '', 'a', 'tab tab', ''),
    'a page opened just before': ('', '', '', 'c', 'c', 'tab', ''),
    'written down before it was closed': ('', '', 'a', '', 'a', 'wait tab', ''),
    'closing the window keeps all': ('', '', 'ab', '', 'a', 'window', 'ab'),
    'a site to be forgotten stays away': ('', '127.0.0.1\tforget\n', 'd', '', 'd', 'tab', ''),
    'only offered, so offered again': ('restore\t0\n', '', 'ef', '', 'New tab', 'tab', 'ef'),
    'offered, and another one closed': ('restore\t0\n', '', 'ef', 'c', 'c', 'wait tab', 'ef'),
}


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


def one(name):
    settings, sites, tabs, arg, front, todo, want = PARTS[name]
    out = tempfile.mkdtemp(prefix='aqualite-last-')
    os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    here = f'http://127.0.0.1:{server.server_port}/'
    file = lambda f: os.path.join(out, f)
    for f, words in (('settings.txt', 'update\t0\n' + settings), ('sites.txt', sites),
                     ('tabs.txt', ''.join(f'{here}{t}\t{t}\t{int(i == 0)}\t\n' for i, t in enumerate(tabs)))):
        with open(file(f), 'w', encoding='utf8') as o:
            o.write(words)
    import window as w

    def showing(page):
        for _ in range(60):
            if w.text(w.win()).startswith(page + ' - '):
                return time.sleep(.5)
            time.sleep(.25)
        raise AssertionError(f'{page} is not in front, but {w.text(w.win())}')

    p = w.start(here + arg if arg else None)
    try:
        showing(front)
        for step in todo.split():
            if step == 'tab':
                w.click(60, 18, 0x208)
                time.sleep(.7)
            elif step == 'wait':
                time.sleep(25)
            else:
                w.u.PostMessageW(w.win(), 0x10, 0, 0)
        ended = p.wait(20)
        with open(file('tabs.txt'), encoding='utf8') as f:
            got = ''.join(l.split('\t')[0].replace(here, '') for l in f if l.strip())
        if 'restore' not in settings:
            time.sleep(1)
            p = w.start()
            showing(want[0] if want else 'New tab')
            w.stop(p)
    except BaseException:
        if p.poll() is None:
            w.stop(p)
        raise
    ok = got == want and ended == 0
    print('ok   ' if ok else 'WRONG', name, '' if ok else f'want {want!r} got {got!r} ended {ended}', flush=True)
    return ok


if len(sys.argv) > 2:
    sys.exit(not one(' '.join(sys.argv[2:])))
running = [subprocess.Popen([sys.executable, os.path.abspath(__file__), sys.argv[1], name]) for name in PARTS]
wrong = sum([r.wait() != 0 for r in running])
print('all ok' if not wrong else f'{wrong} wrong')
sys.exit(wrong != 0)
