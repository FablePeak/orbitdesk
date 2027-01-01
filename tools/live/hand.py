"""Hands for a second session of a throwaway Windows machine; win_ends.py starts it there.
quit <pid>: Quit in the icon's menu. click <pid> <words>...: these words in the program's window, one after the other. black <seconds> <file>: is the screen black, is it locked, looked at all the time."""
import live, pathlib, sys
live.OUT = pathlib.Path(r"C:\two\pics")
live.OUT.mkdir(parents=True, exist_ok=True)
what, rest = sys.argv[1], sys.argv[2:]
from win32 import *


class ICON(C.Structure):
    _fields_ = [("n", W.DWORD), ("h", W.HWND), ("id", W.UINT), ("g", C.c_byte * 16)]


def icon(pid):
    for w in windows(pid, every=True):
        i, at = ICON(C.sizeof(ICON), w[0], 1), W.RECT()
        if C.windll.shell32.Shell_NotifyIconGetRect(C.byref(i), C.byref(at)) >= 0:
            return w[0], (at.left + at.right) // 2, (at.top + at.bottom) // 2


def quit_by_menu(pid):
    h, x, y = icon(pid)
    u.SetCursorPos(600, 400)
    u.AllowSetForegroundWindow(pid)
    u.PostMessageW(W.HWND(h), 0x8006, (400 << 16) | 600, (1 << 16) | 0x7B)
    m = until(lambda: [w for w in windows() if w[2] == "#32768"], 6, 0.1)
    f = live.shot("menu")
    print("menu", m, flush=True)
    keys("up", 0.3)
    live.shot("menu-chosen")
    t = time.time()
    keys("enter", 0.1)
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
