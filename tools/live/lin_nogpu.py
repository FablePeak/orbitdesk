"""Linux computers without a graphics card: does the visitor see the other screen, how many pictures a second, at what load, and where do clicks land?"""
import ctypes as C
from live import *
from x11 import *

packages(*BASE, "libvulkan1", "libegl1", "libgles2")
H = {}
MARK = (255, 0, 255)
AT = (700, 420)
NO_VK = dict(VK_ICD_FILENAMES="/nowhere.json", VK_DRIVER_FILES="/nowhere.json")
KINDS = {
    "software Vulkan (lavapipe)": {},
    "no Vulkan, software OpenGL": dict(NO_VK, LIBGL_ALWAYS_SOFTWARE="1"),
    "no Vulkan, OpenGL 2.1 only": dict(NO_VK, LIBGL_ALWAYS_SOFTWARE="1", MESA_GL_VERSION_OVERRIDE="2.1", MESA_GLES_VERSION_OVERRIDE="2.0"),
    "no Vulkan and no OpenGL": dict(NO_VK, __EGL_VENDOR_LIBRARY_FILENAMES="/nowhere.json", LIBGL_DRIVERS_PATH="/nowhere", __GLX_VENDOR_LIBRARY_NAME="nowhere"),
}


@part
def begin():
    check(install_app(), "installed")
    server()
    sh("cargo build -q --release --manifest-path tools/live/bench/Cargo.toml 2>&1 | tail -3", 600)
    d = H["hd"] = xvfb(91, "1280x800", wm=False)
    from PIL import Image, ImageDraw
    im = Image.new("RGB", (1280, 800), (48, 96, 144))
    ImageDraw.Draw(im).rectangle((AT[0] - 15, AT[1] - 15, AT[0] + 15, AT[1] + 15), fill=MARK)
    im.save(WORK / "root.png")
    on(d, f"display -window root {WORK}/root.png")
    H["p"], H["id"] = host("host", DISPLAY=d)


def paint(on_):
    """A part of the host's screen that changes 60 times a second, or not: its colours are like the square's now and then."""
    if H.get("paint"):
        H["paint"].stop()
    H["paint"] = Proc([ROOT / "tools/live/bench/target/release/bench", "paint", "3600", "60"], "paint", dict(os.environ, DISPLAY=H["hd"])) if on_ else None
    time.sleep(1.5)


def find_mark(f, box):
    """The middle of the square: where such pixels lie thickest."""
    im = image(f).crop(tuple(map(int, box)))
    px = im.load()
    pts = [(x, y) for y in range(0, im.height, 2) for x in range(0, im.width, 2) if all(abs(a - b) < 60 for a, b in zip(px[x, y], MARK))]
    if len(pts) < 6:
        return None
    near = lambda p, r: [q for q in pts if abs(q[0] - p[0]) <= r and abs(q[1] - p[1]) <= r]
    best = near(max(pts[:: max(1, len(pts) // 400)], key=lambda p: len(near(p, 8))), 24)
    return box[0] + sum(p[0] for p in best) / len(best), box[1] + sum(p[1] for p in best) / len(best)


def cpu(pid):
    a = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(a[11]) + int(a[12])) / os.sysconf("SC_CLK_TCK")


def rate(d, x, y, secs=6.0):
    """How often a small piece of the screen changes in a second, looked at some 300 times a second."""
    X = C.CDLL("libX11.so.6")
    X.XOpenDisplay.restype = X.XGetImage.restype = C.c_void_p
    X.XDefaultRootWindow.argtypes, X.XDefaultRootWindow.restype = [C.c_void_p], C.c_ulong
    X.XGetImage.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_int, C.c_uint, C.c_uint, C.c_ulong, C.c_int]
    X.XDestroyImage.argtypes = X.XCloseDisplay.argtypes = [C.c_void_p]
    dp = X.XOpenDisplay(d.encode())
    root = X.XDefaultRootWindow(dp)
    n, last, looks, end = 0, None, 0, time.time() + secs
    while time.time() < end:
        im = X.XGetImage(dp, root, int(x), int(y), 32, 32, 0xFFFFFFFF, 2)
        data, line = C.c_void_p.from_address(im + 16).value, C.c_int.from_address(im + 44).value
        b = C.string_at(data, line * 32)
        X.XDestroyImage(im)
        looks += 1
        if last is not None and b != last:
            n += 1
        last = b
        time.sleep(0.002)
    X.XCloseDisplay(dp)
    return round(n / secs, 1), round(looks / secs)


def styles(w, what):
    for s in ("Original size", "Stretch to fit", "Shrink to fit"):
        w.tool("picture")
        if not w.click_text(s, must=False, wait=1.5):
            w.key("Escape")
            check(False, f"{what}: the menu has {s}")
            continue
        x, y, W_, H_ = w.geo()
        f = w.shot(f"nogpu-{re.sub(r'[^a-z]+', '-', (what + ' ' + s).lower())}")
        p = find_mark(f, (max(x, 0) + 72, y, x + W_, y + H_))
        if not check(p, f"{what}, {s}: the picture shows its square"):
            continue
        w.at(*p, wait=0.8)
        m = re.search(r"x:(-?\d+) y:(-?\d+)", on(H["hd"], ["xdotool", "getmouselocation"])[1])
        got = tuple(map(int, m.groups()))
        check(abs(got[0] - AT[0]) < 5 and abs(got[1] - AT[1]) < 5, f"{what}, {s}: a click lands where it was aimed", f"wanted {AT}, got {got}")


def one(what, env, n):
    paint(True)
    quiet_config(f"vis{n}", default_password=PW)
    w = Win(f"vis{n}", xvfb(92 + n), **env)
    w.shot(f"nogpu-home-{n}")
    ok = w.connect(H["id"])
    time.sleep(4)
    x, y, W_, H_ = w.geo()
    f = w.shot(f"nogpu-session-{n}")
    m = mostly(f, (x + 90, y + 190, x + W_ - 20, y + H_ - 20))
    say("\n".join(l for l in w.p.text().splitlines() if re.search(r"GPU|adapter|shaders", l))[:1500])
    if check(ok and m[1] > 3, f"{what}: the other computer's screen is shown", m):
        a, b, t = cpu(w.p.pid), cpu(H["p"].pid), time.time()
        r = rate(w.d, x + 72 + (W_ - 72) * 0.3, y + 62 + (H_ - 62) * 0.5)
        t = time.time() - t
        note(f"{what}: pictures a second (looks a second), processor in per cent of one core: visitor, host", (r, round(100 * (cpu(w.p.pid) - a) / t), round(100 * (cpu(H["p"].pid) - b) / t)))
        paint(False)
        styles(w, what)
    w.p.stop()


def kind(n, what, env):
    f = lambda: one(what, env, n)
    f.__name__, f.__doc__ = f"kind_{n}", what
    part(f)


for n_, (what_, env_) in enumerate(KINDS.items()):
    kind(n_, what_, env_)


if __name__ == "__main__":
    main()
