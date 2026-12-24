"""python translate.py path\\to\\aqualite.exe   Translates selected words through the right-click menu. Downloads two or three small
language models from Mozilla the first time. Run it on a desktop of its own: a menu always shows on the screen."""
import atexit, http.server, json, os, sys, tempfile, threading, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-translate')
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
os.environ.setdefault('AQUALITE_PORT', '39448')
from window import *

ES = 'Los precios de la vivienda subieron un cinco por ciento el año pasado, según el banco central.'
PAGES = {'/es': ('es', f'<p id=a>{ES}</p>'), '/low': ('es', f'<p id=a style="position:absolute;bottom:4px">{ES}</p>'),
         '/de': ('', '<p>Er stand früh auf und sagte: <b id=a>Guten Morgen</b>, dann ging er langsam durch die Straße nach Hause zurück.</p>'),
         '/few': ('es', '<p id=a>Hola amigo</p>'), '/name': ('en', '<p id=a>ChatGPT can now read your files and answer questions about them.</p>'),
         '/en': ('en', '<p id=a>House prices rose five percent last year.</p>')}


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        lang, body = PAGES.get(self.path, ('', ''))
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.send_header('Content-Security-Policy', "default-src 'none'; style-src 'unsafe-inline'; require-trusted-types-for 'script'")  # as strict as pages get
        self.end_headers()
        self.wfile.write(f'<!doctype html><html lang="{lang}"><title>t</title><body>{body}'.encode())

    def log_message(self, *a):
        pass


site = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
AT = f'http://127.0.0.1:{site.server_port}'
BOX = "(s=>JSON.stringify([s?.host.isConnected?s.querySelector('[role=status]').textContent:null,...[...s?.querySelectorAll('select')??[]].map(e=>e.value),s?.host.getBoundingClientRect().bottom<=innerHeight]))(window.S)"


def box(want=None, wait=20):
    """What the box says, the two languages and whether it is all in the window."""
    end, t0 = time.time() + wait, time.time()
    while True:
        b = json.loads(json.loads(js(AT, BOX)))
        if (b[0] and '...' not in b[0]) or time.time() > end:
            print(f'{time.time() - t0:.1f} s', b, flush=True)
            assert want is None or want(b), b
            return b
        time.sleep(.05)


def translate(path):
    go(AT + path)
    time.sleep(1.5)
    js(AT, "{const a=Element.prototype.attachShadow;Element.prototype.attachShadow=function(){return window.S=a.call(this,{mode:'open'})};getSelection().selectAllChildren(document.getElementById('a'))}0")
    r = js(AT, "(r=>Math.round(r.x+20)+','+Math.round(r.y+r.height/2))(document.getElementById('a').getBoundingClientRect())").strip('"')
    js(AT, 'right:' + r)
    time.sleep(.7)
    for _ in range(3):  # below the two ways to search
        key(0x28)
        time.sleep(.05)
    key(13)


def choose(place, lang):
    js(AT, f"{{const e=window.S.querySelectorAll('select')[{place}];e.value='{lang}';e.dispatchEvent(new Event('change'))}}0")


for f in ('tabs.txt', 'settings.txt'):
    if os.path.exists(os.path.join(D, f)):
        os.remove(os.path.join(D, f))
p = start(AT + '/es')
atexit.register(lambda: p.poll() is None and p.kill())  # a check that fails leaves nothing running
time.sleep(4)
ends = lambda *w: lambda b: b[1:] == [*w, True]
translate('/es')
box(lambda b: 'five percent' in b[0] and ends('es', 'en')(b), 120)
shot(os.path.join(out, 'box.png'))
translate('/low')
box(lambda b: 'five percent' in b[0] and ends('es', 'en')(b))
shot(os.path.join(out, 'low.png'))
translate('/few')  # Windows alone takes this for Portuguese
box(lambda b: 'friend' in b[0].lower() and ends('es', 'en')(b))
translate('/de')
box(lambda b: 'morning' in b[0].lower() and ends('de', 'en')(b), 120)
translate('/en')
box(lambda b: 'already' in b[0] and b[1:3] == ['en', ''])
shot(os.path.join(out, 'same.png'))
choose(1, 'he')
time.sleep(.3)
box(lambda b: any('א' <= c <= 'ת' for c in b[0]) and ends('en', 'he')(b), 120)
shot(os.path.join(out, 'hebrew.png'))
way = lambda: js(AT, "getComputedStyle(window.S.querySelector('[role=status]')).direction").strip('"')
translate('/name')  # the translation starts with an English name, and still reads from the right
b = box(lambda b: any('א' <= c <= 'ת' for c in b[0]) and ends('en', 'he')(b))
assert b[0].startswith('ChatGPT') and way() == 'rtl', (b, way())
shot(os.path.join(out, 'name.png'))
choose(1, 'en')
box(lambda b: 'already' in b[0])
assert way() == 'ltr'  # a note is English
choose(1, 'he')
time.sleep(.3)
box(lambda b: any('א' <= c <= 'ת' for c in b[0]))
translate('/es')  # Hebrew is remembered now, and goes through English
box(lambda b: any('א' <= c <= 'ת' for c in b[0]) and ends('es', 'he')(b))
js(AT, "document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))")
assert js(AT, "''+window.S.host.isConnected") == '"false"'
assert js('https://translate.aqualite', '1').startswith('no page'), 'the hidden page is still there'
assert stop(p) == 0
print('ok, pictures in', out)
