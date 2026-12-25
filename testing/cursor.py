"""python cursor.py path\\to\\aqualite.exe [pictures]   The chosen mouse cursor in the window and on pages, and that a page keeps what it asks for itself."""
import ctypes as C, http.server, json, os, shutil, sys, tempfile, threading, time

out = tempfile.mkdtemp(prefix='aqualite-cursor-')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1])
from window import *

PAGE = '''<!doctype html><title>t</title><style>*{margin:0}body{height:900px}.b{position:absolute;left:20px;width:200px;height:30px}
#hide{cursor:default}#hide.off{cursor:none}#film{cursor:pointer}.off #film{cursor:none}#show:not(.off) i{cursor:pointer}#show.off{cursor:none}#show i{display:block;height:30px}</style><script>customElements.define('x-y',class extends HTMLElement{connectedCallback(){
this.attachShadow({mode:'open'}).innerHTML='<style>b{cursor:pointer;display:block;height:30px}</style><b><i>in</i></b>'}})</script>
<div class=b id=none style="top:20px"></div><p class=b id=words style="top:60px">Some words</p><a class=b id=link style="top:100px" href="/x"><b>a <i>link</i></b></a>
<button class=b id=button style="top:140px">button</button><div class=b id=click style="top:180px;cursor:pointer"><span>click</span></div>
<input class=b id=field style="top:220px"><div class=b id=size style="top:260px;cursor:col-resize"></div><div class=b id=gone style="top:300px;cursor:none"></div>
<div class=b id=hide style="top:340px"></div><x-y class=b id=deep style="top:380px"></x-y><iframe class=b id=frame style="top:420px;border:0" src="/frame"></iframe>
<p class=b id=unpicked style="top:460px;user-select:none">Not to select</p>
<div id=player><div class=b id=film style="top:500px"></div></div><div class=b id=show style="top:540px"><i></i></div>'''
FRAME = '<!doctype html><body style="margin:0"><a href="/x" style="display:block;height:30px">in a frame</a>'
# what the mouse shows over the element: a, h (arrow and hand of ours) or the page's own word
SEEN = '''(()=>{let r=document,e;for(;;){const n=r.elementFromPoint(X,Y);if(!n||n==e)break;e=n;if(!e.shadowRoot)break;r=e.shadowRoot}
const c=getComputedStyle(e).cursor;return c.startsWith('url(')?c.endsWith('pointer')?'h':'a':c})()'''
WANT = dict(none='a', words='text', link='h', button='a', click='h', field='text', size='col-resize', gone='none', hide='a', deep='h', unpicked='a', film='h', show='h')
PLAIN = dict(none='auto', words='auto', link='pointer', button='default', click='pointer', field='text', size='col-resize', gone='none', hide='default', deep='pointer', unpicked='auto', film='pointer', show='pointer')


class Pages(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('content-type', 'text/html')
        self.end_headers()
        self.wfile.write((FRAME if 'frame' in self.path else PAGE).encode())

    def log_message(self, *_):
        pass


bad = 0


def say(name, ok, seen=''):
    global bad
    bad += not ok
    print('ok  ' if ok else 'BAD ', name, '' if ok else seen, flush=True)


def tops():
    return json.loads(js('http', 'JSON.stringify(Object.fromEntries([...document.querySelectorAll("[id]")].map(e=>[e.id,e.getBoundingClientRect().top+12])))').strip('"').replace('\\"', '"'))


def over(name):
    y = at[name]
    js('http', f'move:30,{y}')
    return js('http', SEEN.replace('X', '30').replace('Y', str(y))).strip('"')


def window_cursor(hit=1, h=None, menu=None):
    """Whether we set the cursor there, and its size and tip."""
    h = h or win()
    here, there = C.windll.kernel32.GetCurrentThreadId(), u.GetWindowThreadProcessId(C.c_void_p(h), None)
    u.AttachThreadInput(here, there, True)
    if menu:
        # reading it puts it back to the arrow, so have the menu do something first
        key(0x28, menu)
        time.sleep(.3)
    mine = not menu and u.SendMessageW(h, 0x20, h, 0x200 << 16 | hit)
    u.GetCursor.restype = C.c_void_p
    cur = u.GetCursor()
    u.AttachThreadInput(here, there, False)

    class Info(C.Structure):
        _fields_ = [('icon', W.BOOL), ('x', W.DWORD), ('y', W.DWORD), ('mask', C.c_void_p), ('color', C.c_void_p)]
    i = Info()
    u.GetIconInfo(C.c_void_p(cur), C.byref(i))
    return mine, i.x, i.y


keep_node()
server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
with open(os.path.join(out, 'settings.txt'), 'w') as f:
    f.write('restore\t0\nhttps\t0\nupdate\t0\nahead\t0\n')
p = start(f'http://127.0.0.1:{server.server_port}/')
for _ in range(60):
    if js('http', 'location.href+document.readyState').endswith('/complete"'):  # the blank page before it is complete too
        break
    time.sleep(.15)
at = tops()


def choose(n):
    """For the next start."""
    with open(os.path.join(out, 'settings.txt'), encoding='utf8') as f:
        lines = [l for l in f.read().splitlines() if not l.startswith('cursor\t')]
    with open(os.path.join(out, 'settings.txt'), 'w', encoding='utf8') as f:
        f.write('\n'.join(lines + [f'cursor\t{n}']) + '\n')


for name, want in PLAIN.items():
    seen = over(name)
    say('like Windows: ' + name, seen == want, seen)
say('like Windows: the window', window_cursor()[0] == 0)
say('like Windows: nothing in the page', js('http', 'document.adoptedStyleSheets.length+Object.getOwnPropertySymbols(window).filter(s=>/cursor/.test(s.description)).length') == '0')
stop(p)
choose(1)
p = start(f'http://127.0.0.1:{server.server_port}/')
for _ in range(60):
    if js('http', 'location.href+document.readyState').endswith('/complete"'):  # the blank page before it is complete too
        break
    time.sleep(.15)
for name, want in WANT.items():
    seen = over(name)
    say('black: ' + name, seen == want, seen)
html = js('http', 'link.outerHTML+click.outerHTML')
say('black: no trace in the page', 'url(' not in html, html)
for name, around, back in (('hide', 'hide', 'a'), ('film', 'player', 'h'), ('show', 'show', 'h')):
    over(name)
    for word, want in (('add', 'none'), ('remove', back), ('add', 'none')):
        js('http', f'{around}.classList.{word}("off")')
        time.sleep(.15)
        seen = js('http', SEEN.replace('X', '30').replace('Y', str(at[name]))).strip('"')
        say(f'a player hides and shows the mouse: {name}, {word}', seen == want, seen)
    js('http', f'{around}.classList.remove("off")')
back = [over(n) for n in ('link', 'words', 'click', 'none')]
say('going back and forth', back == ['h', 'text', 'h', 'a'], back)
js('http', f"move:30,{at['frame']}")
seen = js('http', "(()=>{const c=frame.contentWindow.getComputedStyle(frame.contentDocument.querySelector('a')).cursor;return c.startsWith('url(')&&c.endsWith('pointer')})()")
say('in a frame', seen == 'true', seen)
seen = js('http', '''(async()=>{const u=getComputedStyle(document.documentElement).cursor.split('"')[1];const i=new Image;i.src=u;await i.decode();return i.naturalWidth})()''')
say('the engine can draw it', seen == '24', seen)
scale = u.GetDpiForWindow(C.c_void_p(win())) / 96
tip = (int(4 * int(24 * scale) / 24), int(3 * int(24 * scale) / 24))
say('in the window', window_cursor() == (1, *tip), window_cursor())
say('on the title bar', window_cursor(2)[0] == 1)
say('not on the edges to pull at', window_cursor(10)[1:] != tip, window_cursor(10))
edit = children(name='Edit')[0]
say('not over the address', u.SendMessageW(win(), 0x20, edit, 0x200 << 16 | 1) == 0)
page = [c for c in children() if class_of(c).startswith('Chrome')]
say('not in the way of pages', page and all(u.SendMessageW(win(), 0x20, c, 0x200 << 16 | 1) == 0 for c in page))


def command(words):
    for m in (0x201, 0x202):
        u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + words:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    time.sleep(.5)
    key(13, edit)
    time.sleep(.8)


def press(x):
    for m in (0x201, 0x202):
        click(x, 58, m)
        time.sleep(.05)
    time.sleep(.8)


def boxes(name):
    """The boxes of ours that are open."""
    all = []
    u.EnumWindows(EACH(lambda h, _: all.append(h) or True), None)
    return [h for h in all + children() if class_of(h) == name and u.IsWindowVisible(C.c_void_p(h))]


press(-221)  # a bookmark
for name, kind, show in (('the card under the star', 'ListBox', lambda: press(-221)), ('the volume box', 'ListBox', lambda: press(-95)), ('dark mode menu', 'Aqualite dark mode', lambda: command('Dark mode menu')), ('a card', '#32770', lambda: command('Name this window'))):
    show()
    h = (boxes(kind) or [None])[-1]
    say('in ' + name, h and u.SendMessageW(h, 0x20, h, 0x200 << 16 | 1) == 1, h)
    if h:
        key(27, h)
    time.sleep(.5)

press(-22)
seen = dialogs('#32768') and window_cursor(menu=dialogs('#32768')[0])
say('in a menu', seen and seen[1:] == tip, seen)
key(27, (dialogs('#32768') or [None])[0])
time.sleep(.5)

# in Settings each one is shown as it looks, and pages that are open get it at once
command('Settings')
find = [c for c in children(name='Edit') if u.IsWindowVisible(C.c_void_p(c))][-1]


def look_for(what):
    words = C.create_unicode_buffer(what)
    u.SendMessageW(find, 0xC, 0, C.addressof(words))
    time.sleep(.5)


look_for('mouse cursor')
rows = [c for c in children(name='ListBox') if u.IsWindowVisible(C.c_void_p(c))][0]
if len(sys.argv) > 2:
    shot(os.path.join(sys.argv[2], 'cursors.png'))


def pick(name):
    for i in range(u.SendMessageW(rows, 0x18B, 0, 0)):
        b, r = C.create_unicode_buffer(500), W.RECT()
        u.SendMessageW(rows, 0x189, i, C.addressof(b))
        u.SendMessageW(rows, 0x198, i, C.addressof(r))
        if b.value.startswith(name):
            for m in (0x200, 0x201, 0x202):
                u.PostMessageW(rows, m, m == 0x201, (r.top + r.bottom) // 2 << 16 | (r.left + r.right) // 2)
                time.sleep(.1)
            time.sleep(.6)
            return
    say('in Settings: ' + name, False, 'not there')


html = 'getComputedStyle(document.documentElement).cursor'
before = js('http', html)
pick('Ring')
seen = js('http', html)
say('another one reaches an open page', seen != before and 'url(' in seen and window_cursor()[1:] == (int(24 * scale) // 2,) * 2, (seen[:40], window_cursor()))
pick('Gold')
look_for('mouse cursor size')
pick('Huge')
look_for('mouse cursor opacity')
pick('60%')
seen = js('http', html).replace('\\"', '"')
sizes = [s.split(" width='")[1].split("'")[0] for s in seen.split('url("')[1:]]
say('a huge one, with a smaller one for the edge of the page', sizes == ['48', '32'] and "opacity='0.6'" in seen, seen[:200])
say('a huge one in the window', window_cursor()[1:] == (int(4 * int(48 * scale) / 24), int(3 * int(48 * scale) / 24)), window_cursor())
seen = js('http', """(async()=>{const i=new Image;i.src=getComputedStyle(document.documentElement).cursor.split('"')[1];await i.decode();
const c=document.createElement('canvas').getContext('2d');c.drawImage(i,0,0);return [i.naturalWidth,c.getImageData(14,16,1,1).data[3]]+''})()""").strip('"').split(',')
say('and see-through', seen[0] == '48' and 150 < int(seen[1]) < 156, seen)
look_for('mouse cursor')
pick('Like Windows')
seen = js('http', html)
say('and so does the one of Windows', seen == '"auto"' and window_cursor()[0] == 0, seen[:40])
look_for('mouse cursor size')
pick('Large')
seen = js('http', html)
say('a size takes one of ours', "width='32'" in seen, seen[:120])
assert stop(p) == 0
shutil.rmtree(out, True)
sys.exit(bad)
