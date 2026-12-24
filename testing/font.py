"""python font.py path\\to\\aqualite.exe   Another font for websites leaves code alone, also the words inside it that a page
marks. Google does that while the mouse is on a source in an AI Overview: lines got shorter and the source jumped away."""
import http.server, json, os, shutil, sys, tempfile, threading, time

out = tempfile.mkdtemp(prefix='aqualite-font-')
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_THEME='light')
from window import *

PAGE = '''<title>t</title><body style="font:20px Arial;background:#fff;color:#000"><p id=p>words</p>
<code>/plugin marketplace add</code><br><pre>pre text</pre><kbd>kbd text</kbd><br><samp>samp text</samp>'''
LOOK = '''(()=>{const all=[...document.querySelectorAll('code,pre,kbd,samp')],width=()=>all.map(e=>{const r=document.createRange();r.selectNodeContents(e);return r.getBoundingClientRect().width});
const before=width();for(const e of all){const s=document.createElement('span');s.append(...e.childNodes);e.append(s)}
return{same:width().every((w,i)=>Math.abs(w-before[i])<.1),font:getComputedStyle(p).fontFamily}})()'''


class Pages(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('content-type', 'text/html')
        self.end_headers()
        self.wfile.write(PAGE.encode())

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Pages)
threading.Thread(target=server.serve_forever, daemon=True).start()
bad = 0
for name, settings, dark in (('font on all websites', 'pagefont\t3\n', {}), ('font of dark mode', 'darken\t1\n', {'theme': {'useFont': True, 'fontFamily': 'Georgia'}})):
    data = os.path.join(out, name.replace(' ', '-'))
    os.makedirs(data)
    with open(os.path.join(data, 'settings.txt'), 'w') as f:
        f.write('theme\t13\nrestore\t0\nhttps\t0\nupdate\t0\n' + settings)
    with open(os.path.join(data, 'dark.json'), 'w') as f:
        json.dump(dark, f)
    import window
    os.environ['AQUALITE_DATA'] = window.D = data
    window.PORT = free_port()
    p = start(f'http://127.0.0.1:{server.server_port}/')
    seen = ''
    for _ in range(40):
        time.sleep(.25)
        if 'Georgia' in js('http', 'getComputedStyle(p).fontFamily'):
            break
    seen = js('http', LOOK)
    ok = '"same":true' in seen and 'Georgia' in seen
    bad += not ok
    print('ok  ' if ok else 'BAD ', name, seen, flush=True)
    stop(p)
shutil.rmtree(out, True)
sys.exit(bad)
