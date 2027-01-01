"""What is really on Windows' own screen (sign-in, lock, Ctrl+Alt+Del) of a session: `spawn <session> <out>` from SYSTEM, which starts `look <out>` there."""
import ctypes as C, ctypes.wintypes as W, sys

k, adv, u = C.WinDLL("kernel32", use_last_error=True), C.WinDLL("advapi32", use_last_error=True), C.WinDLL("user32", use_last_error=True)
k.GetCurrentProcess.restype = W.HANDLE
u.OpenInputDesktop.restype = W.HANDLE
u.SetThreadDesktop.argtypes = [W.HANDLE]


class STARTUP(C.Structure):
    _fields_ = [("cb", W.DWORD), ("r", W.LPWSTR), ("desk", W.LPWSTR), ("title", W.LPWSTR)] + [(f"n{i}", W.DWORD) for i in range(8)] + [("show", W.WORD), ("r2", W.WORD), ("r3", C.c_void_p), ("i", W.HANDLE), ("o", W.HANDLE), ("e", W.HANDLE)]


class PROC(C.Structure):
    _fields_ = [("p", W.HANDLE), ("t", W.HANDLE), ("pid", W.DWORD), ("tid", W.DWORD)]


def spawn(session, out, what="look"):
    t, d = W.HANDLE(), W.HANDLE()
    adv.OpenProcessToken(W.HANDLE(k.GetCurrentProcess()), 0xF01FF, C.byref(t))
    adv.DuplicateTokenEx(t, 0x2000000, None, 2, 1, C.byref(d))
    s = W.DWORD(session)
    a = adv.SetTokenInformation(d, 12, C.byref(s), 4)
    si, pi = STARTUP(), PROC()
    si.cb, si.desk = C.sizeof(si), "winsta0\\winlogon"
    b = adv.CreateProcessAsUserW(d, None, C.create_unicode_buffer(f'"{sys.executable}" "{__file__}" {what} "{out}"'), None, None, False, 0x08000000, None, None, C.byref(si), C.byref(pi))
    open(out + ".spawn.txt", "w").write(f"{a} {b} {C.get_last_error()}")


def look(out):
    h = u.OpenInputDesktop(0, False, 0x10000000)
    name = C.create_unicode_buffer(128)
    u.GetUserObjectInformationW(W.HANDLE(h), 2, name, 256, None)
    ok = u.SetThreadDesktop(W.HANDLE(h))
    lines = [f"desktop {name.value}, moved there: {ok}"]

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(w, _):
        if u.IsWindowVisible(W.HWND(w)):
            c, t, r = C.create_unicode_buffer(200), C.create_unicode_buffer(200), W.RECT()
            u.GetClassNameW(W.HWND(w), c, 200)
            u.GetWindowTextW(W.HWND(w), t, 200)
            u.GetWindowRect(W.HWND(w), C.byref(r))
            lines.append(f"{c.value} {t.value!r} {r.left},{r.top},{r.right},{r.bottom}")
        return True

    u.EnumDesktopWindows(W.HANDLE(h), cb, 0)
    try:
        from PIL import ImageGrab
        ImageGrab.grab().save(out + ".png")
    except Exception as e:
        lines.append(repr(e))
    open(out + ".txt", "w", encoding="utf-8").write("\n".join(lines))


class KI(C.Structure):
    _fields_ = [("vk", W.WORD), ("scan", W.WORD), ("flags", W.DWORD), ("time", W.DWORD), ("x", C.c_void_p)]


class IN(C.Structure):
    class U(C.Union):
        _fields_ = [("ki", KI), ("room", C.c_byte * 32)]
    _anonymous_ = ("u",)
    _fields_ = [("type", W.DWORD), ("u", U)]


def typed(out, escape=False):
    """The words in <out>.in and Enter (or Escape alone), as keys on the screen that is there."""
    import time
    h = u.OpenInputDesktop(0, False, 0x10000000)
    u.SetThreadDesktop(W.HANDLE(h))
    n = 0
    for c in "\x1b" if escape else open(out + ".in").read() + "\r":
        v = {"\r": 13, "\x1b": 27}.get(c) or u.VkKeyScanW(ord(c))
        ks = ([0x10] if v & 0x100 else []) + [v & 0xFF]
        for x, f in [(x, 0) for x in ks] + [(x, 2) for x in reversed(ks)]:
            i = IN(type=1)
            i.ki = KI(x, u.MapVirtualKeyW(x, 0), f, 0, None)
            n += u.SendInput(1, C.byref(i), C.sizeof(IN))
        time.sleep(0.05)
    open(out + ".txt", "w").write(f"{n} key events taken, {C.get_last_error()}")


def consent_in_front():
    """Windows' question waits in the taskbar when a program behind another asks."""
    found = []

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(w, _):
        p, n = W.DWORD(), C.create_unicode_buffer(300)
        u.GetWindowThreadProcessId(W.HWND(w), C.byref(p))
        h = k.OpenProcess(0x1000, False, p.value)
        if h and u.IsWindowVisible(W.HWND(w)):
            k.QueryFullProcessImageNameW(W.HANDLE(h), 0, n, C.byref(W.DWORD(300)))
            if n.value.lower().endswith("consent.exe"):
                found.append(w)
        return True

    k.OpenProcess.restype = W.HANDLE
    u.EnumDesktopWindows(W.HANDLE(u.OpenInputDesktop(0, False, 0x10000000)), cb, 0)
    for w in found[:1]:
        u.SetForegroundWindow(W.HWND(w))
    return len(found)


def yes(out):
    """Alt+Y."""
    import time
    u.SetThreadDesktop(W.HANDLE(u.OpenInputDesktop(0, False, 0x10000000)))
    f, n = consent_in_front(), 0
    time.sleep(0.5)
    for x, flags in ((0x12, 0), (0x59, 0), (0x59, 2), (0x12, 2)):
        i = IN(type=1)
        i.ki = KI(x, u.MapVirtualKeyW(x, 0), flags, 0, None)
        n += u.SendInput(1, C.byref(i), C.sizeof(IN))
        time.sleep(0.08)
    open(out + ".txt", "w").write(f"{n} key events taken, {f} windows of the question")


if sys.argv[1] == "spawn":
    spawn(int(sys.argv[2]), sys.argv[3], *sys.argv[4:5])
elif sys.argv[1] == "type":
    typed(sys.argv[2])
elif sys.argv[1] == "no":
    u.SetThreadDesktop(W.HANDLE(u.OpenInputDesktop(0, False, 0x10000000)))
    consent_in_front()
    typed(sys.argv[2], True)
elif sys.argv[1] == "yes":
    yes(sys.argv[2])
else:
    look(sys.argv[2])
