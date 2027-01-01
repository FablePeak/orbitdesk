"""Hands for a second session of a throwaway Windows machine; win_ends.py starts it there.
quit <pid>: Quit in the icon's menu. click <pid> <words>...: these words in the program's window, one after the other. black <seconds> <file>: is the screen black, is it locked, looked at all the time."""
import live, pathlib, sys
live.OUT = pathlib.Path(r"C:\two\pics")
live.OUT.mkdir(parents=True, exist_ok=True)
what, rest = sys.argv[1], sys.argv[2:]
from win32 import *

os.environ["PATH"] += r";C:\Program Files\Tesseract-OCR"


class ICON(C.Structure):
    _fields_ = [("n", W.DWORD), ("h", W.HWND), ("id", W.UINT), ("g", C.c_byte * 16)]


def icon(pid):
    for w in windows(pid, every=True):
        i, at = ICON(C.sizeof(ICON), w[0], 1), W.RECT()
        if C.windll.shell32.Shell_NotifyIconGetRect(C.byref(i), C.byref(at)) >= 0:
            return w[0], (at.left + at.right) // 2, (at.top + at.bottom) // 2


def quit_by_menu(pid):
    """As a person does it: the arrow beside the clock, the icon with the right button, Quit."""
    h, x, y = icon(pid)
    print("icon at", x, y, flush=True)
    there = lambda: [w for w in windows() if w[2] == "#32768"]
    bar = u.FindWindowW("Shell_TrayWnd", None)
    more = u.FindWindowExW(W.HWND(u.FindWindowExW(W.HWND(bar), None, "TrayNotifyWnd", None)), None, "Button", None)
    r = W.RECT()
    u.GetWindowRect(W.HWND(more), C.byref(r))
    if r.left <= x <= r.right and r.top <= y <= r.bottom:
        click_at(x, y, 1.5)
        h, x, y = icon(pid)
        print("behind the arrow, at", x, y, flush=True)
    live.shot("menu-before")
    u.SetCursorPos(x, y)
    time.sleep(0.5)
    send(mouse_event(0x8), mouse_event(0x10))
    m = until(there, 6, 0.1)
    live.shot("menu")
    if not m:
        # What Windows tells the program then.
        print("no menu by the mouse", flush=True)
        u.PostMessageW(W.HWND(h), 0x8006, (400 << 16) | 600, (1 << 16) | 0x7B)
        m = until(there, 6, 0.1)
        live.shot("menu-told")
    print("menu", m, flush=True)
    if not m:
        return
    x, y, w, high = m[0][4]
    # Quit is its last line.
    u.SetCursorPos(x + w // 2, y + high - 14)
    time.sleep(0.4)
    live.shot("menu-chosen")
    t = time.time()
    click_at(x + w // 2, y + high - 14, 0.1)
    print("chosen at", t, flush=True)


if what == "quit":
    quit_by_menu(int(rest[0]))
elif what == "click":
    w = Win.__new__(Win)
    w.name, w.p = "there", None
    w.attach(pid=int(rest[0]))
    for t in rest[1:]:
        if t == "Incoming":
            w.click(36, 275, 1)
            live.shot("incoming")
        else:
            print(t, w.click_text(t, must=False, t=4), flush=True)
    live.shot("clicked")
    print(live.text_of(live.shot("there"))[:500])
elif what == "black":
    end, last, out = time.time() + float(rest[0]), None, open(rest[1], "w")
    while time.time() < end:
        h = u.FindWindowW("OrbitdeskPrivacy", None)
        now = ("black" if h and u.IsWindowVisible(h) else "open", "locked" if session_locked() else "unlocked")
        if now != last:
            print(round(time.time(), 3), *now, file=out, flush=True)
            last = now
        time.sleep(0.004)
    print(round(time.time(), 3), "end", file=out, flush=True)
