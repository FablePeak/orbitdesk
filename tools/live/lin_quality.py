"""What the image quality does: how much a picture weighs and how near it is to the real screen, by the visitor's choice and by the organization's limit, for each way of coding."""
import math
import lin_rules as R
import live
from live import *
import x11
from x11 import *

live.PARTS.clear()
packages("ffmpeg", "xterm")
H = {}
rx = lambda: int(re.search(r"lo: *(\d+)", open("/proc/net/dev").read()).group(1))


@part
def begin():
    check(install_app(), "installed")
    server()
    H["a"] = R.Admin()
    H["d"] = xvfb(91, "1600x1000")
    on(H["d"], "xsetroot -solid '#30a060'")
    from PIL import Image, ImageFilter, ImageDraw
    im = Image.effect_noise((1200, 800), 90).convert("RGB").filter(ImageFilter.GaussianBlur(3))
    b = Image.merge("RGB", [Image.linear_gradient("L").resize((1200, 800)), Image.radial_gradient("L").resize((1200, 800)), Image.linear_gradient("L").rotate(90).resize((1200, 800))])
    im = Image.blend(im, b, 0.5)
    g = ImageDraw.Draw(im)
    for i in range(30):
        g.text((20 + i * 7, 20 + i * 25), "The quick brown fox jumps over the lazy dog 0123456789", fill=(250, 250, 250) if i % 2 else (5, 5, 5))
    im.save(WORK / "photo.png")
    # The same eight seconds over and over, each measure as long as they are: what is compared shows the same pictures.
    check(sh(f"ffmpeg -loglevel error -y -f lavfi -i mandelbrot=size=1200x800:rate=12 -t 8 -c:v ffv1 {WORK}/film.mkv", 120)[0] == 0, "a film of eight seconds is there")
    H["p"], H["id"] = host("host", DISPLAY=H["d"])


SCENES = {
    "a film": ["ffplay", "-loglevel", "error", "-noborder", "-left", "100", "-top", "50", "-loop", "0", str(WORK / "film.mkv")],
    "text that runs": ["xterm", "-geometry", "160x55+60+40", "-e", "i=0; while :; do i=$((i+1)); echo \"line $i of a long list with words in it, as a build writes them: $((i*7919%10007))\"; sleep 0.06; done"],
    "a still picture": ["ffplay", "-loglevel", "error", "-noborder", "-left", "100", "-top", "50", "-loop", "0", str(WORK / "photo.png")],
}


def near(f, g):
    """PSNR of two pictures of the same size."""
    a, b = image(f).convert("RGB"), image(g).convert("RGB")
    if a.size != b.size:
        return None
    a, b = a.tobytes(), b.tobytes()
    e = sum((x - y) ** 2 for x, y in zip(a[::7], b[::7])) / len(a[::7])
    return round(99 if e == 0 else 10 * math.log10(255 * 255 / e), 1)


def weigh(scene, name, codec):
    change_config("v", codec=codec)
    f = OUT / f"q-{name}.png"
    v = visitor("v", H["id"], "--view-only", "--wait", "12", "--snapshot", f, log=f"q-{name}")
    v.wait_for(r"frame 1:", 15)
    if scene == "a still picture":
        time.sleep(1.5)
        v.done(25)
        return dict(dB=near(f, shot(f"q-{name}-truth", H["d"])))
    time.sleep(2)
    n0, b0, t0 = v.text().count("\nframe "), rx(), time.time()
    time.sleep(8)
    s = time.time() - t0
    n, b = (v.text().count("\nframe ") - n0) / s, (rx() - b0) / s
    v.done(20)
    return dict(pictures=round(n, 1), KB=round(b / max(n, 0.1) / 1024, 1))


@part
def by_the_organization():
    quiet_config("v")
    a = H["a"]
    got = {}
    for scene, cmd in SCENES.items():
        p = Proc(cmd, "scene-" + scene.split()[1], dict(os.environ, DISPLAY=H["d"]))
        time.sleep(4)
        for codec in ("h264", "jpeg"):
            for cap in (None, 40, 10):
                a.rule(**({"max_quality": str(cap)} if cap else {}))
                name = f"{scene.split()[1]}-{codec}-{cap or 'none'}"
                got[scene, codec, cap] = weigh(scene, name, codec)
        sh(["pkill", "-x", cmd[0]], quiet=True)
        time.sleep(1)
        for codec in ("h264", "jpeg"):
            x, y = got[scene, codec, None], got[scene, codec, 10]
            row = {str(c): got[scene, codec, c] for c in (None, 40, 10)}
            if scene == "a still picture":
                check((y["dB"] or 99) < (x["dB"] or 0) - 2, f"{scene}, {codec}: highest quality 10 is further from the real screen", row)
            elif codec == "h264" and scene.startswith("text"):
                # Below what the lowest quality allows a second: nothing has to weigh less.
                note(f"{scene}, {codec}", row)
            else:
                check(y["KB"] < x["KB"] * 0.75, f"{scene}, {codec}: highest quality 10: each picture weighs less", row)
    a.rule()


@part
def by_the_visitor():
    """The visitor's own choice in the window: the same film."""
    Proc(SCENES["a film"], "scene-film", dict(os.environ, DISPLAY=H["d"]))
    time.sleep(3)
    got = {}
    for q in ("fast", "balanced", "best"):
        quiet_config(f"w-{q}", default_password=PW, quality=q)
        w = Win(f"w-{q}", xvfb(92, "1200x800") if not H.get("vd") else H["vd"])
        H["vd"] = w.d
        w.connect(H["id"])
        time.sleep(2)
        b0, t0 = rx(), time.time()
        time.sleep(8)
        got[q] = round((rx() - b0) / (time.time() - t0) / 1024)
        w.shot(f"q-window-{q}")
        w.p.kill()
        time.sleep(1)
    check(got["fast"] < got["balanced"] * 0.9 and got["balanced"] < got["best"] * 0.95, "Fast, Balanced, Best: KB a second of the same film", got)


if __name__ == "__main__":
    main()
