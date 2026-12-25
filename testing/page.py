"""python page.py path\\to\\aqualite.exe   Translates whole pages in place: what is there, what comes later, links, Back, Hebrew, languages that are always translated.
Downloads small language models from Mozilla the first time. Its parts run at once, on a desktop of their own (a menu shows on the screen)."""
import atexit, http.server, json, os, re, shutil, subprocess, sys, tempfile, threading, time
PARTS = ('live', 'moves', 'hebrew', 'choice', 'always')
if len(sys.argv) < 3:
    runs = [(n, subprocess.Popen([sys.executable, '-X', 'utf8', __file__, sys.argv[1], n], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf8')) for n in PARTS]
    said = [(n, r.communicate()[0], r.returncode) for n, r in runs]
    for n, text, code in said:
        print(f'---- {n}: {"ok" if code == 0 else "FAILED"}\n{text}')
    sys.exit(any(code for *_, code in said))
part = sys.argv[2]
out = os.path.join(tempfile.gettempdir(), 'aqualite-page-' + part)
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
had = os.path.join(tempfile.gettempdir(), 'aqualite-translate', 'translate')  # from translate.py
if os.path.isdir(had):
    shutil.copytree(had, os.path.join(out, 'translate'))
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
os.environ.pop('AQUALITE_PORT', None)
from window import *

DE = '''<p id=a>Die Regierung hat gestern beschlossen, die Steuern um fünf Prozent zu senken.</p>
<p id=b>Er stand <b>früh</b> auf und ging <a id=l href="/zwei">langsam</a> durch die Straße nach Hause.</p>
<p id=e contenteditable>Mein eigener Entwurf bleibt so, wie er ist.</p><pre id=c>der Code bleibt</pre><input id=i placeholder="Hier den Namen eingeben">
<p id=v>Das <a href="/x">große</a>, <a href="/y">alte Haus</a> hat er <a href="/z">gestern</a>, wie <a href="/w">versprochen</a>, endlich <a href="/q">verkauft</a>.</p><p id=t>0</p><p id=u>https://beispiel.de/das-ist-die-adresse</p><div id=late></div><div style="height:6000px"></div><p id=far>Ganz unten steht noch ein Satz über das Wetter.</p>'''
PAGES = {'/': ('de', DE), '/zwei': ('de', '<p id=a>Das ist die zweite Seite, und auch sie wird sofort übersetzt.</p>'),
         '/en': ('en', '<p id=a>This page is in English already, so nothing at all has to happen here today.</p>'),
         '/bare': ('', '<p id=a>Diese Seite sagt nicht, in welcher Sprache sie geschrieben ist, aber man kann es lesen.</p>'),
         '/late': ('', '<p id=a></p><script>setTimeout(()=>a.textContent="Dieser Satz ist erst später auf die Seite gekommen, als sie schon da war.",400)</script><img src="/slow">')}


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        lang, body = PAGES.get(self.path, ('', ''))
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        if self.path != '/late':
            self.send_header('Content-Security-Policy', "default-src 'none'; style-src 'unsafe-inline'; require-trusted-types-for 'script'")  # as strict as pages get
        self.end_headers()
        self.wfile.write(f'<!doctype html><html lang="{lang}"><title>t</title><body>{body}'.encode())
        if self.path == '/slow':
            time.sleep(1.5)

    def log_message(self, *a):
        pass


site = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
AT = f'http://127.0.0.1:{site.server_port}'
if part == 'hebrew':
    with open(os.path.join(out, 'settings.txt'), 'w') as f:
        f.write('translate\the\n')


def ask(code, page=''):
    r = js(AT + page, code)
    return json.loads(r) if r and not r.startswith('no page') else None


def until(code, good, wait=25, page=''):
    t0 = time.time()
    while True:
        v = ask(code, page)
        if v is not None and good(v):
            print(f'{time.time() - t0:.1f} s  {code[:50]}: {v[:120]}', flush=True)
            return v
        assert time.time() - t0 < wait, (code, v)
        time.sleep(.1)


words = lambda i: f"document.getElementById('{i}').innerText"
hebrew = lambda s: re.search('[א-ת]', s) and not re.search('[a-zäöü]{3}', s)
button = lambda msg=0x201: click(BUTTON, 58, msg)
engine = lambda: js('https://translate.aqualite', '1') == '1'
p = start(AT + '/')
atexit.register(lambda: p.poll() is None and p.kill())  # a check that fails leaves nothing running
until("document.readyState", lambda v: v == 'complete')
time.sleep(1.5)
BUTTON = int(os.environ.get('BUTTON', -300))
shot(os.path.join(out, 'before.png'))
was = ask("document.body.innerHTML")
button()

if part == 'live':
    until(words('a'), lambda v: 'government' in v and 'five percent' in v)
    until(words('b'), lambda v: 'early' in v and 'home' in v)
    print(ask("document.getElementById('b').innerHTML"))
    until("document.getElementById('i').placeholder", lambda v: 'Hier' not in v)
    assert ask(words('l')).strip(), 'the link has no words left'
    until(words('v'), lambda v: 'house' in v.lower())
    print(ask("v.innerHTML"))
    assert ask("[...document.links].every(l=>l.innerText.trim())") is True, 'a link has no words left'
    assert ask(words('e')).startswith('Mein eigener') and ask(words('c')) == 'der Code bleibt' and ask(words('u')).startswith('https://beispiel.de/das')
    assert ask(words('far')).startswith('Ganz unten'), 'translated out of sight'
    shot(os.path.join(out, 'after.png'))
    # what comes later
    ask("{const x=document.createElement('section');x.append(Object.assign(document.createElement('p'),{id:'n',textContent:'Dieser Satz ist erst später gekommen.'}));late.append(x)}0")
    until(words('n'), lambda v: 'later' in v)
    ask("n.firstChild.data='Jetzt steht hier etwas ganz anderes.';0")
    until(words('n'), lambda v: 'different' in v or 'else' in v)
    ask("{const h=document.createElement('x-a');h.id='h';h.attachShadow({mode:'open'}).append(Object.assign(document.createElement('p'),{textContent:'Auch im Schatten scheint die Sonne.'}));late.append(h)}0")
    until("h.shadowRoot.textContent", lambda v: 'sun' in v)
    ask("scrollTo(0,1e6);0")
    until(words('far'), lambda v: 'weather' in v)
    # a page that puts its own words back gives up, or we do; neither may hang
    ask("window.N=0;new MutationObserver(()=>{if(a.firstChild.data!=W&&N<500){N++;a.firstChild.data=W}}).observe(a,{characterData:true,subtree:true});window.W='Die Seite will ihre eigenen Wörter behalten.';a.firstChild.data=W;0")
    time.sleep(2)
    n = ask('N')
    time.sleep(1)
    assert ask('N') == n < 60, 'for ever'
    # numbers keep nothing awake
    ask("setInterval(()=>t.textContent=+t.textContent+1,200);0")
    assert engine()
    end = time.time() + 45
    while engine():
        assert time.time() < end, 'the hidden page is still there'
        time.sleep(1)
    ask("n.firstChild.data='Und danach geht es trotzdem weiter.';scrollTo(0,0);0")
    until(words('n'), lambda v: 'Und' not in v)
elif part == 'moves':
    until(words('a'), lambda v: 'government' in v)
    button()  # the page as it was
    until("document.body.innerHTML", lambda v: v == was)
    button()
    until(words('a'), lambda v: 'government' in v)
    ask("l.click();0")
    until(words('a'), lambda v: 'second' in v, page='/zwei')
    ask("history.back();0", '/zwei')
    until(words('a'), lambda v: 'government' in v)
    ask("location='/en';0")
    until(words('a'), lambda v: 'already' in v, page='/en')
    time.sleep(1.5)
    assert ask("window[Symbol.for('aqualite.page')]===undefined", '/en') is True
    go(AT + '/')
    until(words('a'), lambda v: 'government' in v)
    # the box for selected words, while the page is being translated
    ask("{const s=Element.prototype.attachShadow;Element.prototype.attachShadow=function(){return window.S=s.call(this,{mode:'open'})};late.textContent='Guten Morgen, sagte der alte Mann, und ging nach Hause.';getSelection().selectAllChildren(c)}0")
    r = ask("(r=>Math.round(r.x+20)+','+Math.round(r.y+r.height/2))(c.getBoundingClientRect())")
    js(AT, 'right:' + r)
    time.sleep(.7)
    for _ in range(3):
        key(0x28)
        time.sleep(.05)
    key(13)
    until("window.S?.querySelector('[role=status]').textContent??''", lambda v: 'code' in v.lower() and 'der' not in v)
    until(words('late'), lambda v: 'morning' in v.lower())
elif part == 'always':
    OTHER = AT.replace('127.0.0.1', 'localhost')  # another site
    def tick():
        button(0x204), button(0x205)
        time.sleep(.7)
        shot(os.path.join(out, 'menu.png'))
        for k in [0x28] * 4 + [13]:
            key(k)
            time.sleep(.06)
    def saved():
        with open(os.path.join(out, 'settings.txt'), encoding='utf8') as f:
            return [l for l in f.read().splitlines() if l.startswith('always')]
    def visit(address, good):
        global AT
        AT = address.rsplit('/', 1)[0]
        go(address)
        until(words('a'), good, page='/' + address.rsplit('/', 1)[1])
    german = lambda v: 'zweite' in v or 'Regierung' in v
    HOME = AT
    until(words('a'), lambda v: 'government' in v)
    visit(OTHER + '/zwei', german)
    time.sleep(2)
    assert german(ask(words('a'), '/zwei')), 'translated without being asked'
    visit(HOME + '/', german)
    button()
    until(words('a'), lambda v: 'government' in v)
    tick()
    time.sleep(.5)
    assert saved() == ['always\tde'], saved()
    visit(OTHER + '/zwei', lambda v: 'second' in v)
    visit(HOME + '/bare', lambda v: 'language' in v)
    visit(OTHER + '/en', lambda v: 'already' in v)
    time.sleep(1.5)
    assert ask("window[Symbol.for('aqualite.page')]===undefined", '/en') is True
    shot(os.path.join(out, 'english.png'))
    ask("history.back();0", '/en')
    AT = HOME
    until(words('a'), lambda v: 'language' in v, page='/bare')
    # the original stays for this site in this tab, not for others
    visit(HOME + '/', lambda v: 'government' in v)
    button()
    until(words('a'), german)
    ask("l.click();0")
    until(words('a'), german, page='/zwei')
    time.sleep(2)
    assert german(ask(words('a'), '/zwei')), 'the original did not stay'
    visit(OTHER + '/zwei', lambda v: 'second' in v)
    # text that comes while the page loads
    visit(OTHER + '/late', lambda v: 'later' in v)
    assert stop(p) == 0
    AT = HOME
    p = start(HOME + '/')
    until(words('a'), lambda v: 'government' in v)
    tick()
    time.sleep(.5)
    assert saved() in ([], ['always\t']), saved()
    visit(OTHER + '/zwei', german)
    time.sleep(2)
    assert german(ask(words('a'), '/zwei')), 'still translated'
elif part == 'choice':
    def choose(row, lang):
        """In the menu of the button: 2 is the language to read it in, 3 that of the page. `lang` is its place in the list."""
        button(0x204), button(0x205)
        time.sleep(.7)
        for k in [0x28] * row + [13] + [0x28] * lang + [13]:
            key(k)
            time.sleep(.6 if k == 13 else .06)
    SCRIPT = "(p=>p?p.from+' '+p.to:'none')(window[Symbol.for('aqualite.page')])"
    until(words('a'), lambda v: 'government' in v)
    choose(2, 21)  # into German, which it is in: as it was
    until("document.body.innerHTML", lambda v: v == was)
    choose(2, 16)
    until(words('a'), lambda v: 'government' in v)
    choose(3, 15)  # it is Dutch, says the user
    until(SCRIPT, lambda v: v == 'nl en', 60)
    time.sleep(2)
    assert ask(SCRIPT) == 'nl en', 'the choice did not last'
    ask("l.click();0")
    until(SCRIPT, lambda v: v == 'nl en', page='/zwei')
else:
    until(words('a'), hebrew, 120)
    until(words('b'), hebrew)
    assert ask("getComputedStyle(a).direction+getComputedStyle(document.body).direction+getComputedStyle(e).direction") == 'rtlltrltr'
    shot(os.path.join(out, 'after.png'))
    button()
    until("document.body.innerHTML", lambda v: v == was)
assert stop(p) == 0
print('ok, pictures in', out)
