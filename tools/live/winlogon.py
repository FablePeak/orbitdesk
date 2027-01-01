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


def spawn(session, out):
    t, d = W.HANDLE(), W.HANDLE()
    adv.OpenProcessToken(W.HANDLE(k.GetCurrentProcess()), 0xF01FF, C.byref(t))
    adv.DuplicateTokenEx(t, 0x2000000, None, 2, 1, C.byref(d))
    s = W.DWORD(session)
    a = adv.SetTokenInformation(d, 12, C.byref(s), 4)
    si, pi = STARTUP(), PROC()
    si.cb, si.desk = C.sizeof(si), "winsta0\\winlogon"
    b = adv.CreateProcessAsUserW(d, None, C.create_unicode_buffer(f'"{sys.executable}" "{__file__}" look "{out}"'), None, None, False, 0x08000000, None, None, C.byref(si), C.byref(pi))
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


if sys.argv[1] == "spawn":
    spawn(int(sys.argv[2]), sys.argv[3])
else:
    look(sys.argv[2])
