"""Row 65 on Windows (privacy mode), and the way back from a changed resolution (41)."""
from win32 import *

H = {}
nt = C.WinDLL("ntdll")


@part
def begin():
    set_resolution(1280, 720)
    server()
    again()


def again():
    H["p"], H["id"] = host("host")


def virtual():
    return tuple(u.GetSystemMetrics(i) for i in (76, 77, 78, 79))


def cover():
    """The black window: (place, topmost, left out of pictures)."""
    for w in windows():
        if w[1] == H["p"].pid and w[4][2] >= 800:
            a = W.DWORD()
            u.GetWindowDisplayAffinity(w[0], C.byref(a))
            return w[4], w[5], a.value, w[2], u.GetWindowLongPtrW(w[0], -20)
    return None


def black(v, what, t=15):
    c = until(cover, t)
    return check(c and c[0] == virtual() and c[1] and c[2] == 0x11, what, f"window {c}, the screen is {virtual()}" if c else v.text()[-400:])


def back(what, t=20, must=5):
    t0 = time.time()
    ok = until(lambda: not cover(), t, 0.05)
    s = round(time.time() - t0, 1)
    return check(ok and s <= must, what, f"{s} s" if ok else f"still black after {t} s: {cover()}")


@part
def on_and_off():
    f = OUT / "priv-seen.png"
    v = visitor("v", H["id"], "--privacy", "--wait", "7", "--snapshot", f)
    black(v, "privacy mode: a black window over the whole screen, above everything, left out of pictures")
    time.sleep(2)
    c = cover()
    others = [w for w in windows() if w[5] and w[1] != H["p"].pid and w[4][2] > 100 and w[2] not in ("Shell_TrayWnd",)]
    note("other windows that are always on top while it is black", others)
    v.done(30)
    check(f.exists() and mostly(f)[1] > 3, "the visitor still sees the desktop", mostly(f) if f.exists() else v.text()[-300:])
    back("the session ended: the screen is back")


@part
def visitor_killed():
    v = visitor("v", H["id"], "--privacy", "--wait", "60")
    if black(v, "black again"):
        v.kill()
        back("the visitor's program killed: the screen is back", 30)


@part
def host_killed():
    v = visitor("v", H["id"], "--privacy", "--wait", "60")
    if black(v, "black again (2)"):
        H["p"].kill()
        check(until(lambda: not [w for w in windows() if "rivacy" in w[2] or w[1] == H["p"].pid], 10), "the host's program killed: the screen is back")
    v.kill()
    again()


@part
def bigger_screen():
    """The visitor picks a bigger size while it is black."""
    v = visitor("v", H["id"], "--privacy", "--wait", "14")
    if black(v, "black at 1280x720"):
        set_resolution(1920, 1080)
        time.sleep(1.5)
        c = cover()
        check(c and c[0] == virtual(), "the whole of a screen that became bigger is black", f"window {c and c[0]}, screen {virtual()}")
    v.done(40)
    back("after that: the screen is back")


@part
def own_resolution():
    """The visitor changes the size itself; it is put back."""
    set_resolution(1920, 1080)
    v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "5", "--privacy")
    check(until(lambda: resolution() == (1280, 720), 12), "the visitor changes the resolution", resolution())
    time.sleep(1.5)
    c = cover()
    note("privacy and a new resolution in one session", f"window {c and c[0]}, screen {virtual()}")
    v.done(40)
    check(until(lambda: resolution() == (1920, 1080), 8), "put back when the session ends", resolution())
    v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "60")
    until(lambda: resolution() == (1280, 720), 12)
    v.kill()
    check(until(lambda: resolution() == (1920, 1080), 20), "put back when the visitor's program is killed", resolution())
    v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "60")
    until(lambda: resolution() == (1280, 720), 12)
    H["p"].kill()
    check(until(lambda: resolution() == (1920, 1080), 10), "put back when the host's program is killed", resolution())
    v.kill()
    again()
    time.sleep(3)
    note("resolution after the host starts again", resolution())
    set_resolution(1920, 1080)


@part
def visitor_hangs():
    """As when the visitor's computer goes to sleep."""
    v = visitor("v", H["id"], "--privacy", "--wait", "400")
    if black(v, "black again (3)"):
        h = k.OpenProcess(0x1F0FFF, False, v.pid)
        nt.NtSuspendProcess(W.HANDLE(h))
        t0 = time.time()
        ok = until(lambda: not cover(), 200, 0.5)
        note("the visitor's program hangs: the screen is back after", f"{round(time.time() - t0)} s" if ok else "more than 200 s")
    v.kill()


if __name__ == "__main__":
    main()
