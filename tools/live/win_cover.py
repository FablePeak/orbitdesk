"""Privacy mode when the screen changes under it, and a changed resolution after both programs are killed, on Windows."""
from win32 import *
import killed

H = {}


@part
def begin():
    set_resolution(1280, 720)
    server()
    again()
    ps("Get-CimInstance Win32_VideoController | Select Name, CurrentHorizontalResolution; Get-PnpDevice -Class Monitor | Select Status, FriendlyName")


def again():
    H["p"], H["id"] = host("host")


def virtual():
    return tuple(u.GetSystemMetrics(i) for i in (76, 77, 78, 79))


def cover():
    for w in windows():
        if w[2] == "OrbitdeskPrivacy":
            a = W.DWORD()
            u.GetWindowDisplayAffinity(w[0], C.byref(a))
            return w[4], w[5], a.value
    return None


def part_black():
    c = cover()
    if not c:
        return 0
    (x, y, w, h), (vx, vy, vw, vh) = c[0], virtual()
    ix, iy = max(0, min(x + w, vx + vw) - max(x, vx)), max(0, min(y + h, vy + vh) - max(y, vy))
    return round(100 * ix * iy / (vw * vh))


def black(what):
    time.sleep(2)
    p = part_black()
    return check(p == 100, what, f"{p} % of the screen is under the black window: window {cover()}, screen {virtual()}")


@part
def covered():
    for k, (a, b) in enumerate((((1280, 720), (1920, 1080)), ((1920, 1080), (1280, 720)), ((1024, 768), (1600, 900)))):
        set_resolution(*a)
        v = visitor("v", H["id"], "--privacy", "--wait", "16", log=f"v-cover{k}")
        if not check(until(cover, 15), f"{k + 1}. privacy mode on", v.text()[-300:]):
            continue
        black(f"{k + 1}. before, {a}: all black")
        set_resolution(*b)
        black(f"{k + 1}. the screen changes from {a} to {b}: still all black")
        v.done(40)


@part
def by_the_visitor_itself():
    set_resolution(1280, 720)
    v = visitor("v", H["id"], "--privacy", "--resolution", "1920x1080", "--wait", "10", log="v-own")
    until(cover, 15)
    until(lambda: resolution() == (1920, 1080), 10)
    black("the visitor picks a larger resolution in its own session: all black")
    v.done(40)


@part
def resolution_left():
    set_resolution(1920, 1080)
    for who in ("visitor", "host", "both"):
        v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "60", log=f"v-res-{who}")
        if not check(until(lambda: resolution() == (1280, 720), 15), f"{who} killed: the resolution was changed before", (resolution(), v.text()[-200:])):
            v.kill()
            continue
        if who in ("host", "both"):
            H["p"].kill()
        if who in ("visitor", "both"):
            v.kill()
        check(until(lambda: resolution() == (1920, 1080), 25), f"{who} killed: the resolution is put back", f"{resolution()} after 25 s")
        v.kill()
        if who != "visitor":
            again()
            check(until(lambda: resolution() == (1920, 1080), 10), f"{who} killed: put back at the host's next start", resolution())
            w = visitor("v", H["id"], "--wait", "2", log=f"v-res-{who}-next")
            w.done(40)
            time.sleep(2)
            note(f"{who} killed: after the next start and one more session", resolution())
        set_resolution(1920, 1080)


@part
def a_file_halfway():
    killed.file_halfway(H, again)


if __name__ == "__main__":
    main()
