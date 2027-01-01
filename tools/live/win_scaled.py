"""A Windows display at 125, 150 and 200 %: the whole picture, the pointer, privacy mode, and the program's own window."""
import struct
from win32 import *
from scaled import *

H = {}
STEPS = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500]


def display():
    """(adapter and number of the first display's source, as Windows wants them)."""
    n, m = C.c_uint(), C.c_uint()
    u.GetDisplayConfigBufferSizes(2, C.byref(n), C.byref(m))
    p, q = C.create_string_buffer(72 * n.value), C.create_string_buffer(64 * m.value)
    r = u.QueryDisplayConfig(2, C.byref(n), p, C.byref(m), q, None)
    if r or not n.value:
        raise RuntimeError(f"no display configuration: {r}, {n.value}")
    return p.raw[:12]


def scale(want=None):
    """Windows' own "Scale" in its settings, by the call they use; gives (now, [all there are])."""
    who = display()
    b = C.create_string_buffer(struct.pack("<iI", -3, 32) + who + b"\0" * 12, 32)
    r = u.DisplayConfigGetDeviceInfo(b)
    least, now, most = struct.unpack("<iii", b.raw[20:32])
    if r:
        raise RuntimeError(f"the scale can't be read: {r}")
    zero = -least
    if want:
        r = u.DisplayConfigSetDeviceInfo(C.create_string_buffer(struct.pack("<iI", -4, 24) + who + struct.pack("<i", STEPS.index(want) - zero), 24))
        time.sleep(3)
        return r, scale()
    return STEPS[zero + now], STEPS[:zero + most + 1]


@part
def begin():
    tesseract()
    quiet_desktop()
    server()
    try:
        note("the scale now, and those there are", scale())
    except Exception as e:
        note("scale", repr(e))
    set_resolution(1920, 1080)
    note("resolution", resolution())
    try:
        note("the scale at this size", scale())
    except Exception as e:
        note("scale", repr(e))
    for i, (x, y) in enumerate(((10, 10), (1300, 20), (20, 700), (1300, 700))):
        ps(f"Start-Process notepad", quiet=True)
        time.sleep(1.5)
        w = next((w for w in windows() if w[2] == "Notepad" and w[0] not in H.values()), None)
        if w:
            H[f"n{i}"] = w[0]
            u.SetWindowPos(w[0], None, x, y, 500, 300, 0x14)
    quiet_config("v")


@part
def each_scale():
    for want in (100, 125, 150, 175, 200):
        what = f"{want} %"
        now, all_ = scale()
        if want not in all_:
            skip(what, f"this display offers {all_}")
            continue
        r = scale(want)
        if not check(r[1][0] == want, f"{what}: Windows draws at it (the check itself works)", r):
            continue
        size = resolution()
        p, i = host("host", ORBITDESK_TEST_NO_REBOOT="1")
        u.SetCursorPos(size[0] // 2, size[1] // 2)
        seen_whole(what, i, shot, size)
        pointer_lands(what, i, [(100, 100), (size[0] - 20, 60), (60, size[1] - 20), (size[0] - 20, size[1] - 20)], cursor)
        f = OUT / f"scaled-privacy-{want}.png"
        v = visitor("v", i, "--privacy", "--wait", "7", "--snapshot", f, log=f"v-privacy-{want}")
        v.wait_for("connected;", 15)

        def covered():
            # The black window isn't in pictures of the screen; its place is what counts.
            return [w[4] for w in windows() if w[2] == "OrbitdeskPrivacy"]
        c = until(covered, 10, 0.3) or []
        check(any(x <= 0 and y <= 0 and x + w >= size[0] and y + h >= size[1] for x, y, w, h in c), f"{what}, privacy mode: the black window covers the whole display", (c, size))
        v.done(30)
        d = near(f, shot("scaled-after")) if f.exists() else None
        check((d or 0) > 24, f"{what}, privacy mode: the visitor sees the whole display", dict(picture=image(f).size if f.exists() else None, dB=d))
        p.stop()
        # The program's own window, to be looked at, and the window of a request.
        q = Win(f"page-{want}")
        time.sleep(2)
        shot(f"scaled-window-{want}")
        b = q.box() if hasattr(q, "box") else None
        note(f"{what}: the window", b)
        check(b and b[0] >= 0 and b[1] >= 0 and b[2] <= size[0] + 10 and b[3] <= size[1] + 10, f"{what}: the program's window fits on the display", (b, size))
        i2 = until(lambda: config(f"page-{want}").get("last_id"), 15)
        v = visitor("v", i2, "--wait", "6", log=f"v-card-{want}")
        v.wait_for("connected;", 15)
        time.sleep(2)
        shot(f"scaled-card-{want}")
        w = [x[4] for x in windows(q.p.pid) if "Connection" in x[3]]
        check(w and w[0][0] >= 0 and w[0][1] >= 0 and w[0][0] + w[0][2] <= size[0] + 10 and w[0][1] + w[0][3] <= size[1] + 10, f"{what}: the Connection window is whole on the display", (w, size))
        v.done(20)
        q.p.stop()
    scale(100) if 100 in scale()[1] else None


if __name__ == "__main__":
    main()
