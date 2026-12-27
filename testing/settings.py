"""python settings.py path\\to\\aqualite.exe   The Settings page: its menu, the search, narrow windows and the keyboard.
Needs a debug build (AQUALITE_MOUSE) and a desktop of its own."""
import os, shutil, sys, tempfile, time
out = os.path.join(tempfile.gettempdir(), 'aqualite-settings')
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
os.environ.update(AQUALITE_DATA=out, AQUALITE_EXE=sys.argv[1], AQUALITE_MOUSE='none')
open(os.path.join(out, 'settings.txt'), 'w').write('update\t0\nrestore\t0\nbar\t0\n')
from window import *

F6, DOWN, END, ENTER, ESC, TAB = 0x75, 0x28, 0x23, 13, 27, 9
wrong = []


def check(what, ok, *more):
    print('ok   ' if ok else 'WRONG', what, *([] if ok else more), flush=True)
    if not ok:
        wrong.append(what)


class Tool(C.Structure):
    _fields_ = [('size', W.UINT), ('flags', W.UINT), ('hwnd', C.c_void_p), ('id', C.c_size_t), ('rect', W.RECT), ('inst', C.c_void_p), ('text', C.c_void_p), ('param', C.c_void_p), ('more', C.c_void_p)]


def tip(x, y):
    """What the tooltip says with the mouse there. Windows only shows one under the real mouse, so its text is asked for, in the memory of the browser."""
    c, k, pid = C.c_void_p(win()), C.windll.kernel32, W.DWORD()
    s = u.GetDpiForWindow(c) / 96
    u.SendMessageW(c, 0x200, 0, int(y * s) << 16 | int(x * s))
    rest()
    thread = u.GetWindowThreadProcessId(c, C.byref(pid))
    k.OpenProcess.restype = k.VirtualAllocEx.restype = C.c_void_p
    p = C.c_void_p(k.OpenProcess(0x38, False, pid.value))
    at = k.VirtualAllocEx(p, None, C.c_size_t(4096), 0x3000, 4)
    tool, text, said = Tool(size=C.sizeof(Tool), hwnd=win(), id=1, text=at + 1024), C.create_unicode_buffer(500), []
    k.WriteProcessMemory(p, C.c_void_p(at), C.byref(tool), C.c_size_t(C.sizeof(tool)), None)

    def ask(h, _):
        if class_of(h) == 'tooltips_class32' and u.GetWindowThreadProcessId(C.c_void_p(h), None) == thread and u.SendMessageW(C.c_void_p(h), 0x40D, 0, 0):  # it has something to say
            u.SendMessageW(C.c_void_p(h), 0x438, 500, at)
            k.ReadProcessMemory(p, C.c_void_p(at + 1024), text, C.c_size_t(1000), None)
            said.append(text.value)
        return True
    u.EnumWindows(EACH(ask), None)
    k.VirtualFreeEx(p, C.c_void_p(at), C.c_size_t(0), 0x8000)
    k.CloseHandle(p)
    return said


def shift_tab(h):
    """Shift is only down for the browser of this test, not on the keyboard."""
    me, it, keys = C.windll.kernel32.GetCurrentThreadId(), u.GetWindowThreadProcessId(C.c_void_p(win()), None), (C.c_ubyte * 256)()
    u.AttachThreadInput(me, it, True)
    for down in (0x80, 0):
        keys[0x10] = down
        u.SetKeyboardState(keys)
        if down:
            key(TAB, h)
            rest()
    u.AttachThreadInput(me, it, False)


def menu_top():
    r, c = W.RECT(), C.c_void_p(win())
    u.GetWindowRect(C.c_void_p(page()), C.byref(r))
    u.MapWindowPoints(None, c, C.byref(r), 2)
    return int(r.top / (u.GetDpiForWindow(c) / 96)) - 124


def command(name):
    edit = children(name='Edit')[0]
    for m in (0x201, 0x202):
        u.PostMessageW(edit, m, 0, 0x50005)
    time.sleep(.2)
    u.SendMessageW(edit, 0xB1, 0, -1)
    for c in '> ' + name:
        u.PostMessageW(edit, 0x102, ord(c), 0)
    rest()
    key(ENTER, edit)
    rest()


def shown(h):
    return bool(u.IsWindowVisible(C.c_void_p(h)))


def page():
    return next(c for c in children(name='ListBox') if text(c) not in ('Suggestions', 'Sound'))


def find():
    return [c for c in children(name='Edit') if shown(c)][-1]


def rows():
    l, out = page(), []
    if shown(l):
        for i in range(u.SendMessageW(l, 0x18B, 0, 0)):
            b = C.create_unicode_buffer(2000)
            u.SendMessageW(l, 0x189, i, C.addressof(b))
            out.append(b.value)
    return out


def heads():
    return [r[:-9] for r in rows() if r.endswith(', heading')]


def look_for(words):
    b = C.create_unicode_buffer(words)
    u.SendMessageW(find(), 0xC, 0, C.addressof(b))
    rest()


def focus():
    class Info(C.Structure):
        _fields_ = [('size', W.DWORD), ('flags', W.DWORD)] + [(n, C.c_void_p) for n in ('active', 'focus', 'capture', 'menu', 'move', 'caret')] + [('r', W.RECT)]
    i = Info(size=C.sizeof(Info))
    u.GetGUIThreadInfo(u.GetWindowThreadProcessId(C.c_void_p(win()), None), C.byref(i))
    return i.focus


def scrolled():
    bar = next(c for c in children(name='ScrollBar'))
    return u.GetScrollPos(C.c_void_p(bar), 2)


def size(w, h):
    u.SetWindowPos(C.c_void_p(win()), None, -5000, 100, w, h, 0x14)
    rest()


p = start()
rest()
command('Settings')
first = rows()
check('it opens at the start', heads() == ['Set up', 'Start and home page'], first)

# every section, and nothing in two of them
each = {}
for name in SECTIONS:
    section(name)
    each[name] = rows()
check('each section has its own rows', len({tuple(r) for r in each.values()}) == 13 and all(r and r[0].endswith(', heading') for r in each.values()), each)
titles = [r.split(', ')[0] for rs in each.values() for r in rs if r.endswith((', button', ', switch, on', ', switch, off'))]
check('no setting is there twice', len(titles) == len(set(titles)) > 110, len(titles), sorted(t for t in titles if titles.count(t) > 1))

# the search looks through all of them
section('Tabs')
look_for('mouse')
found = heads()
check('found settings are under their sections', found[0] == 'Appearance' and 'New tabs' not in found, found)
check('from more than one section', {'Tabs', 'System'} <= set(found), found)
key(ESC, find())
rest()
check('without the words the same section is back', rows() == each['Tabs'] and not text(find()), rows()[:3])
look_for('xyzzy')
check('nothing found, nothing listed', rows() == [])
section('Memory')
check('a section ends the search', rows() == each['Memory'] and not text(find()), text(find()), rows()[:3])

# a setting that is asked for by name
command('memory limit')
check('a setting from the address bar', text(find()) == 'Memory limit' and rows()[0] == 'Memory, heading', rows())
key(ESC, find())
rest()
check('and then the rest of its section', rows() == each['Memory'], rows()[:3])

# scrolling moves the list alone, and another section starts at its top
section('Appearance')
r = W.RECT()
u.GetWindowRect(C.c_void_p(page()), C.byref(r))
for _ in range(5):
    u.PostMessageW(page(), 0x20A, (-120 & 0xffff) << 16, ((r.top + 99) & 0xffff) << 16 | ((r.left + 99) & 0xffff))
time.sleep(.5)
rest()
check('the wheel scrolls', scrolled() > 200, scrolled())
section('Tabs')
check('the next one starts at its top', scrolled() == 0 and rows() == each['Tabs'], scrolled())

# the tab remembers it, a new one doesn't
command('Downloads')
command('Settings')
check('back at the Settings tab', rows() == each['Tabs'], rows()[:3])
command('Close tab')
command('Settings')
check('opened again at the start', rows() == first, rows()[:3])

# keyboard only
turns = 0
while turns < 9:
    key(F6, focus())
    rest()
    turns += 1
    if focus() == find():
        break
for _ in range(turns - 1):  # the menu comes right before the page
    key(F6, focus())
    rest()
key(END, win())
key(ENTER, win())
rest()
check('F6 reaches the menu', rows() == each['About Aqualite'], rows()[:3])
key(0x24, win())
for _ in range(3):
    key(DOWN, win())
key(ENTER, win())
rest()
check('Down and Enter', rows() == each['Tabs'], rows()[:3])
key(TAB, win())
rest()
check('Tab goes on to the search box', focus() == find())
key(TAB, find())
rest()
check('and to the rows', focus() == page() and u.SendMessageW(page(), 0x188, 0, 0) == 1)

for m in (0x201, 0x202):
    u.PostMessageW(find(), m, 0, 0x50005)
rest()
shift_tab(find())
check('Shift+Tab in the search box goes to the menu', focus() == win())
key(DOWN, win())
key(ENTER, win())
rest()
check('to the section that is open, Down goes on from there', rows() == each['Blocking'], rows()[:3])
section('Tabs')
rest()

# what a screen reader is told, and that it can choose a section
CODE = r'''Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$w=[Windows.Automation.AutomationElement]::FromHandle([IntPtr]%d); $p=[Windows.Automation.SelectionItemPattern]::Pattern
$t=$w.FindAll('Children',(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::TabItem)))
foreach($e in $t){ '{0}|{1}' -f $e.Current.Name,$e.GetCurrentPattern($p).Current.IsSelected }
foreach($e in $t){ if($e.Current.Name -eq 'Memory'){ $e.GetCurrentPattern($p).Select() } }'''
told = subprocess.run(['powershell', '-NoProfile', '-Command', CODE % win()], capture_output=True, text=True).stdout.split('\n')
told = [t.split('|') for t in told if '|' in t]
check('a screen reader finds every section', [n for n, _ in told[:13]] == SECTIONS, told)
check('and which one is open', [n for n, on in told if on == 'True' and n in SECTIONS] == ['Tabs'], told)
rest()
check('and can open one', rows() == each['Memory'], rows()[:3])

check('the names need no tooltip', tip(60, menu_top() + 95) == [], tip(60, menu_top() + 95))

# a small window: only icons, in as many columns as it takes, and all of them can be reached
for w, h in ((700, 860), (480, 320)):
    size(w, h)
    l, area, c = W.RECT(), W.RECT(), C.c_void_p(win())
    u.GetClientRect(c, C.byref(area))
    u.GetWindowRect(C.c_void_p(page()), C.byref(l))
    u.MapWindowPoints(None, c, C.byref(l), 2)
    s = u.GetDpiForWindow(c) / 96
    top = menu_top()
    lines = max(1, min(13, int((area.bottom / s - top - 8) // 38)))
    columns = -(-13 // lines)
    check(f'{w} x {h}: the rows are beside the icons', l.left / s >= 8 + 38 * columns and l.right <= area.right and l.right - l.left > 200 * s, l.left, l.right, columns)
    said = [tip(8 + 38 * (i // lines) + 18, top + 8 + 38 * (i % lines) + 18) for i in range(13)]
    check(f'{w} x {h}: every icon has its name as a tooltip', said == [[n] for n in SECTIONS], said)
    for name in SECTIONS:
        i = SECTIONS.index(name)
        click(8 + 38 * (i // lines) + 18, top + 8 + 38 * (i % lines) + 18)
        rest()
        if rows() != each[name] and name != 'About Aqualite':
            check(f'{w} x {h}: {name}', False, rows()[:3])
    check(f'{w} x {h}: every icon opens its section', rows() == each['About Aqualite'], rows()[:3])

check('it ends well', stop(p) == 0)
sys.exit(len(wrong))
