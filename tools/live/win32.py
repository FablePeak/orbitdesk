"""Hands on the windows of a throwaway Windows machine."""
import ctypes as C, ctypes.wintypes as W, os, re, subprocess, sys, time

subprocess.run([sys.executable, "-m", "pip", "install", "-q", "pillow"], check=True)
from live import *

u, k, g, wts, adv = C.WinDLL("user32", use_last_error=True), C.WinDLL("kernel32", use_last_error=True), C.WinDLL("gdi32"), C.WinDLL("wtsapi32"), C.WinDLL("advapi32", use_last_error=True)
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
for f, r, a in ((u.GetWindowRect, W.BOOL, [W.HWND, C.POINTER(W.RECT)]), (u.GetWindowThreadProcessId, W.DWORD, [W.HWND, C.POINTER(W.DWORD)]), (u.IsWindowVisible, W.BOOL, [W.HWND]),
                (u.GetClassNameW, C.c_int, [W.HWND, W.LPWSTR, C.c_int]), (u.GetWindowTextW, C.c_int, [W.HWND, W.LPWSTR, C.c_int]), (u.GetWindowLongPtrW, C.c_ssize_t, [W.HWND, C.c_int]),
                (u.SetWindowPos, W.BOOL, [W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT]), (u.GetWindowDisplayAffinity, W.BOOL, [W.HWND, C.POINTER(W.DWORD)]),
                (u.SetForegroundWindow, W.BOOL, [W.HWND]), (u.PrintWindow, W.BOOL, [W.HWND, W.HDC, W.UINT]), (u.PostMessageW, W.BOOL, [W.HWND, W.UINT, W.WPARAM, W.LPARAM]),
                (u.GetForegroundWindow, W.HWND, []), (u.ClientToScreen, W.BOOL, [W.HWND, C.POINTER(W.POINT)]), (u.GetClientRect, W.BOOL, [W.HWND, C.POINTER(W.RECT)])):
    f.restype, f.argtypes = r, a


class DEVMODE(C.Structure):
    _fields_ = [("n", C.c_wchar * 32), ("v", C.c_ushort), ("dv", C.c_ushort), ("sz", C.c_ushort), ("ex", C.c_ushort), ("f", C.c_uint), ("x", C.c_int), ("y", C.c_int), ("o", C.c_uint), ("fo", C.c_uint),
                ("c", C.c_short), ("d", C.c_short), ("yr", C.c_short), ("tt", C.c_short), ("col", C.c_short), ("fn", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("df", C.c_uint), ("hz", C.c_uint)] + [(f"r{i}", C.c_uint) for i in range(8)]


def resolution():
    m = DEVMODE()
    m.sz = C.sizeof(m)
    u.EnumDisplaySettingsW(None, -1, C.byref(m))
    return m.w, m.h


def set_resolution(w, h):
    m = DEVMODE()
    m.sz = C.sizeof(m)
    u.EnumDisplaySettingsW(None, -1, C.byref(m))
    m.w, m.h, m.f = w, h, 0x180000
    r = u.ChangeDisplaySettingsExW(None, C.byref(m), None, 0, None)
    time.sleep(2)
    say("resolution", (w, h), "->", r, resolution())


def windows(pid=None, every=False):
    """[(handle, pid, class, title, (x, y, w, h), topmost)] of the visible windows."""
    out = []

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h, _):
        p = W.DWORD()
        u.GetWindowThreadProcessId(h, C.byref(p))
        if (pid is None or p.value == pid) and (every or u.IsWindowVisible(h)):
            c, t, r = C.create_unicode_buffer(200), C.create_unicode_buffer(300), W.RECT()
            u.GetClassNameW(h, c, 200)
            u.GetWindowTextW(h, t, 300)
            u.GetWindowRect(h, C.byref(r))
            out.append((h, p.value, c.value, t.value, (r.left, r.top, r.right - r.left, r.bottom - r.top), bool(u.GetWindowLongPtrW(h, -20) & 8)))
        return True

    u.EnumWindows(cb, 0)
    return out


class Flashes:
    """Every console window that shows up, however shortly: looked for some two hundred times a second. Windows' new terminal has a class of its own."""
    CONSOLES = ("ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "PseudoConsoleWindow")

    def __init__(self):
        import threading
        self.found, self.looks, self.on = {}, 0, True
        self.known = {w[0] for w in windows() if w[2] in self.CONSOLES}
        self.t = threading.Thread(target=self.watch, daemon=True)
        self.t.start()

    def watch(self):
        name = C.create_unicode_buffer(60)

        @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
        def cb(h, _):
            if h not in self.known and h not in self.found and u.IsWindowVisible(h):
                u.GetClassNameW(h, name, 60)
                if name.value in self.CONSOLES:
                    t, p = C.create_unicode_buffer(200), W.DWORD()
                    u.GetWindowTextW(h, t, 200)
                    u.GetWindowThreadProcessId(h, C.byref(p))
                    self.found[h] = (time.strftime("%H:%M:%S"), t.value, p.value)
            return True
        while self.on:
            u.EnumWindows(cb, 0)
            self.looks += 1
            time.sleep(0.004)

    def end(self):
        self.on = False
        self.t.join(2)
        return list(self.found.values())


# --- real input ---
class KI(C.Structure):
    _fields_ = [("vk", W.WORD), ("scan", W.WORD), ("flags", W.DWORD), ("time", W.DWORD), ("extra", C.c_size_t)]


class MI(C.Structure):
    _fields_ = [("dx", W.LONG), ("dy", W.LONG), ("data", W.DWORD), ("flags", W.DWORD), ("time", W.DWORD), ("extra", C.c_size_t)]


class IN(C.Structure):
    class U(C.Union):
        _fields_ = [("ki", KI), ("mi", MI)]
    _anonymous_ = ("u",)
    _fields_ = [("type", W.DWORD), ("u", U)]


def send(*items):
    a = (IN * len(items))(*items)
    return u.SendInput(len(items), a, C.sizeof(IN))


def key_event(vk=0, scan=0, flags=0):
    i = IN(type=1)
    i.ki = KI(vk, scan, flags, 0, 0)
    return i


def mouse_event(flags):
    i = IN(type=0)
    i.mi = MI(0, 0, 0, flags, 0, 0)
    return i


def cursor():
    p = W.POINT()
    u.GetCursorPos(C.byref(p))
    return p.x, p.y


def click_at(x, y, wait=0.6, right=False):
    u.SetCursorPos(int(x), int(y))
    time.sleep(0.15)
    send(mouse_event(8 if right else 2))
    time.sleep(0.06)
    send(mouse_event(16 if right else 4))
    time.sleep(wait)


def type_text(t, wait=0.3):
    for c in t:
        send(key_event(scan=ord(c), flags=4), key_event(scan=ord(c), flags=6))
        time.sleep(0.02)
    time.sleep(wait)


VK = dict(enter=13, esc=27, tab=9, ctrl=17, shift=16, alt=18, win=91, space=32, down=40, up=38, home=36, end=35, back=8)


def keys(chord, wait=0.4):
    vs = [VK.get(c, ord(c.upper()[0])) for c in chord.split("+")]
    for v in vs:
        send(key_event(v))
        time.sleep(0.03)
    for v in reversed(vs):
        send(key_event(v, flags=2))
        time.sleep(0.03)
    time.sleep(wait)


def tesseract():
    """Reads words off pictures."""
    p = r"C:\Program Files\Tesseract-OCR"
    if not os.path.exists(p):
        sh("choco install tesseract --no-progress -y -r", 600)
    os.environ["PATH"] += ";" + p


class Win:
    """The program with its window."""
    TOOLS = ["displays", "picture", "keyboard", "call", "sound", "record", "privacy", "actions", "chat", "files", "pin", "disconnect"]

    def __init__(self, name, args=(), x=0, y=0, **env):
        self.name = name
        if not (WORK / name / "config.json").exists():
            quiet_config(name)
        self.p = Proc([app(), *args], name, env_of(name, **env))
        self.attach(x, y)

    def attach(self, x=0, y=0, pid=None):
        pid = pid or self.p.pid
        self.h = until(lambda: next((w[0] for w in windows(pid) if w[2] == "NshWindow" and w[3] == "Orbitdesk"), None), 30)
        if not self.h:
            raise RuntimeError("no window: " + (self.p.text()[-800:] if self.p else ""))
        time.sleep(2)
        self.place(x, y)
        self.front()

    def place(self, x, y):
        u.SetWindowPos(self.h, None, x, y, 0, 0, 0x5)
        time.sleep(0.4)

    def front(self):
        # A key of its own first: Windows lets only the one with the last input come forward.
        send(key_event(0x87), key_event(0x87, flags=2))
        u.SetWindowPos(self.h, W.HWND(0), 0, 0, 0, 0, 0x3)
        u.SetForegroundWindow(self.h)
        time.sleep(0.4)

    def origin(self, h=None):
        p = W.POINT(0, 0)
        u.ClientToScreen(h or self.h, C.byref(p))
        return p.x, p.y

    def size(self, h=None):
        r = W.RECT()
        u.GetClientRect(h or self.h, C.byref(r))
        return r.right, r.bottom

    def box(self, h=None):
        x, y = self.origin(h)
        w, ht = self.size(h)
        return max(x, 0), max(y, 0), x + w, y + ht

    def shot(self, name):
        return shot(name)

    def click(self, x, y, wait=0.6):
        ox, oy = self.origin()
        click_at(ox + x, oy + y, wait)

    def click_text(self, phrase, nth=0, wait=0.8, t=8, must=True, box=None):
        end = time.time() + t
        while True:
            f = shot("look")
            p = where(f, phrase, nth, box=box or self.box())
            if p:
                click_at(*p, wait=wait)
                return p
            if time.time() > end:
                break
            time.sleep(0.4)
        shot(f"no-{re.sub(r'[^a-z]+', '-', phrase.lower())}")
        if must:
            raise RuntimeError(f"{phrase!r} isn't on the screen; it says: {text_of(f)[:600]}")
        return None

    def sees(self, phrase, t=5, box=None):
        end = time.time() + t
        while True:
            if where(shot("look"), phrase, box=box or self.box()):
                return True
            if time.time() > end:
                return False
            time.sleep(0.4)

    def says(self):
        return text_of(shot("look"), box=self.box())

    def home(self):
        self.click(36, 96, wait=1)

    def connect(self, hid, t=20):
        # Another window may have been opened over it meanwhile.
        self.front()
        self.home()
        self.enter(hid)
        since = len(self.p.text())
        keys("enter", 1)
        self.password(since)
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), t):
            shot("not-connected")
            raise RuntimeError(f"no session with {hid}; the window says: {self.says()[:400]}; the log: {self.p.text()[since:][-400:]}")
        time.sleep(1.5)
        return True

    def password(self, since):
        """Answers the question for the password, when it comes."""
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), 1.5) and self.sees("Password Required", 8):
            type_text(PW)
            keys("enter", 1)

    def enter(self, hid):
        """An ID into the box on Home, in place of what is there."""
        self.click(243, 131)
        keys("ctrl+a", 0.1)
        keys("back", 0.2)
        type_text(hid)

    def more_ways(self):
        """The arrow right of Connect."""
        self.click(352, 190, wait=0.9)

    def tool(self, which, without=(), wait=0.8):
        have = [t for t in self.TOOLS if t not in without]
        w = self.size()[0]
        self.click(72 + (w - 72) / 2 + (have.index(which) - (len(have) - 1) / 2) * 46, 98, wait)

    def menu(self, tool, entry, without=(), wait=0.8):
        self.tool(tool, without)
        return self.click_text(entry, wait=wait)


def session_locked(sid=None):
    """Whether Windows says this session is locked."""
    sid = sid if sid is not None else this_session()
    buf, n = C.c_void_p(), W.DWORD()
    if not wts.WTSQuerySessionInformationW(None, sid, 25, C.byref(buf), C.byref(n)):
        return None
    flags = C.cast(buf.value + 8 + 4 + 4, C.POINTER(C.c_int))[0]
    wts.WTSFreeMemory(buf)
    return {0: True, 1: False}.get(flags)


def this_session():
    s = W.DWORD()
    k.ProcessIdToSessionId(k.GetCurrentProcessId(), C.byref(s))
    return s.value


def quiet_desktop():
    """Server Manager and the like out of the way."""
    for w in windows():
        if w[2] not in ("Shell_TrayWnd", "Progman", "WorkerW", "Button") and w[3] and w[4][2] > 200:
            say("window on the desktop:", w)
