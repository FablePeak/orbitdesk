"""What a visitor gets of a display that is drawn larger: whole or a part, sharp or not, and where the pointer lands. Shared by the three systems."""
import math
from live import *


def near(f, g, box=None):
    """How near two pictures are, in dB; None when their sizes differ."""
    a, b = image(f).convert("RGB"), image(g).convert("RGB")
    if box:
        b = b.crop(box)
    if a.size != b.size:
        return None
    # Small differences in the coding don't matter; a shift or another part does.
    a, b = a.resize((a.width // 4, a.height // 4)).tobytes(), b.resize((b.width // 4, b.height // 4)).tobytes()
    e = sum((x - y) ** 2 for x, y in zip(a, b)) / len(a)
    return round(99 if e == 0 else 10 * math.log10(255 * 255 / e), 1)


def seen_whole(what, hid, truth, size, box=None, name="v", scale=1):
    """The picture has the display's size and shows all of it."""
    f = OUT / (re.sub(r"[^a-z0-9]+", "-", what.lower()).strip("-") + "-visitor.png")
    f.unlink(missing_ok=True)
    v = visitor(name, hid, "--wait", "2", "--snapshot", f, log=f.stem)
    v.wait_for("frame 1:", 20)
    g = truth(f.stem.replace("-visitor", "-real"))
    v.done(30)
    if not f.exists():
        return check(False, f"{what}: a picture comes", v.text()[-300:])
    got = image(f).size
    d = near(f, g, box)
    return check(got == size and (d or 0) > 24, f"{what}: the visitor sees the whole display, in its own size", dict(picture=got, display=size, dB=d))


def pointer_lands(what, hid, places, at, name="v", off=3):
    """Each place in the picture's pixels, and where the real pointer is then (`at` gives it in the same units)."""
    out = {}
    for p in places:
        v = visitor(name, hid, "--move", f"{p[0]},{p[1]}", "--wait", "3", log="v-pointer")
        v.wait_for("connected;", 15)
        out[p] = until(lambda: (lambda q: q if q and abs(q[0] - p[0]) <= off and abs(q[1] - p[1]) <= off else None)(at()), 6, 0.1) or at()
        v.done(20)
    return check(all(q and abs(q[0] - p[0]) <= off and abs(q[1] - p[1]) <= off for p, q in out.items()), f"{what}: the pointer lands where the visitor points, also near the corners", out)
