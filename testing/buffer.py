"""Checks that a website's player may keep enough video: python testing/buffer.py aqualite.exe
Twitch keeps up to a minute, about 60 MB in 1080p. With less room the engine refuses a part, and the video stops at the hole."""
import os, sys, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, HTTPServer

os.environ.setdefault('AQUALITE_DATA', tempfile.mkdtemp(prefix='aqualite-buffer-'))
os.environ['AQUALITE_EXE'] = sys.argv[1]
with open(os.path.join(os.environ['AQUALITE_DATA'], 'settings.txt'), 'w') as f:
    f.write('update\t0\nrestore\t0\n')
from window import *

NEED = 100  # MB; the engine allows 150

# records a second of noise, then hands it to a player again and again, each time a bit later in the video
PAGE = '''<!doctype html><title>buffer</title><canvas width=1280 height=720></canvas><video muted></video><script>
window.said = '';
(async () => {
  const c = document.querySelector('canvas'), x = c.getContext('2d'), kind = 'video/webm;codecs=vp8';
  const draw = setInterval(() => {
    const d = x.createImageData(1280, 720), w = new Uint32Array(d.data.buffer);
    for (let i = 0; i < w.length; i++) w[i] = Math.random() * 2 ** 32 | 0xff000000;
    x.putImageData(d, 0, 0);
  }, 40);
  const r = new MediaRecorder(c.captureStream(25), { mimeType: kind, videoBitsPerSecond: 5e7 }), parts = [];
  r.ondataavailable = e => parts.push(e.data);
  r.start();
  await new Promise(f => setTimeout(f, 1500));
  await new Promise(f => { r.onstop = f; r.stop(); });
  clearInterval(draw);
  const part = await new Blob(parts).arrayBuffer(), m = new MediaSource, v = document.querySelector('video');
  v.src = URL.createObjectURL(m);
  await new Promise(f => m.onsourceopen = f);
  const b = m.addSourceBuffer(kind);
  let all = 0, end = 0;
  try {
    while (all < NEED * 1048576) {
      b.timestampOffset = end;
      b.appendBuffer(part);
      await new Promise(f => b.onupdateend = f);
      if (v.error) throw v.error;
      end = b.buffered.end(b.buffered.length - 1);
      all += part.byteLength;
    }
    said = 'ok';
  } catch (e) { said = e.name || e.message; }
  said += ' ' + Math.round(all / 1048576) + ' MB in ' + Math.round(end) + ' s of video, ' + Math.round(part.byteLength / 1024) + ' KB each';
})().catch(e => said = 'failed: ' + e);
</script>'''.replace('NEED', str(NEED))


class Site(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(PAGE.encode())

    def log_message(self, *_):
        pass


site = HTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
address = f'http://127.0.0.1:{site.server_port}/'
p = start(address)
said, end = '', time.time() + 45
while time.time() < end and not said.strip('"').startswith(('ok', 'Quota', 'failed', 'Invalid', 'Media')):
    time.sleep(.5)
    said = js(address, 'said')
print(said)
stop(p)
ok = said.startswith('"ok')
print('ok  ' if ok else 'FAIL', f'a player may keep {NEED} MB of video')
sys.exit(not ok)
