"""python smoke.py path\\to\\aqualite.exe   Starts a test copy, opens a page and Settings, takes pictures."""
import os, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-smoke')
os.environ['AQUALITE_DATA'], os.environ['AQUALITE_EXE'] = out, sys.argv[1]
from window import *

for f in ('tabs.txt', 'settings.txt'):
    if os.path.exists(os.path.join(D, f)):
        os.remove(os.path.join(D, f))
p = start('https://example.com/')
time.sleep(6)
assert js('https://example.com', 'document.title') == '"Example Domain"'
shot(os.path.join(out, 'page.png'))
edit = children(name='Edit')[0]
for msg in (0x201, 0x202):
    u.PostMessageW(edit, msg, 0, 0x50005)  # commands only work while the address bar has the keyboard
u.SendMessageW(edit, 0xB1, 0, -1)
time.sleep(.3)
for c in '> Settings':
    u.PostMessageW(edit, 0x102, ord(c), 0)
time.sleep(.5)
key(13, edit)
time.sleep(1)
assert text(win()).startswith('Settings'), text(win())
shot(os.path.join(out, 'settings.png'))
assert stop(p) == 0
print('ok, pictures in', out)
