"""The clipboard between two computers: two X displays have two real clipboards."""
import hashlib
from live import *
import x11
from x11 import *

packages(*BASE)
A, B = None, None  # host, visitor


def put(d, text=None, file=None, kind=None):
    if text is not None:
        (WORK / "clip.txt").write_text(text, encoding="utf-8")
        file = WORK / "clip.txt"
    on(d, f"xclip -selection clipboard {'-t ' + kind if kind else ''} -i {file}")


def get(d, kind=None):
    r = subprocess.run(["timeout", "8", "xclip", "-selection", "clipboard", *(["-t", kind] if kind else []), "-o"], env=dict(os.environ, DISPLAY=d), capture_output=True)
    return r.stdout


def kinds(d):
    return get(d, "TARGETS").decode().split()


def comes(d, want, t=6):
    """How long until the clipboard of `d` says `want`."""
    t0 = time.time()
    ok = until(lambda: get(d).decode("utf-8", "replace") == want, t)
    return round(time.time() - t0, 1) if ok else None


@part
def begin():
    global A, B
    check(install_app(), "installed")
    server()
    da, db = xvfb(41), xvfb(42)
    put(db, "copied before connecting")
    put(da, "the host's own")
    A = Win("host", da)
    for _ in range(40):
        if config("host").get("last_id"):
            break
        time.sleep(0.5)
    hid = config("host")["last_id"]
    quiet_config("visitor", default_password=PW)
    B = Win("visitor", db)
    check(B.connect(hid), "the visitor's window connects", B.p.text()[-400:])
    time.sleep(3)
    B.shot("clip-visitor")
    A.shot("clip-host")
    check(get(da).decode() == "copied before connecting", "what the visitor copied before connecting is on the host's clipboard", get(da)[:80])


@part
def text():
    for n, t in {"plain": "hello from the host", "Vietnamese and emoji": "Xin chào, máy tính từ xa: ậ ễ ộ ữ 🖥️\nhai dòng\tvà tab", "900 KB": "dòng dài " * 90000}.items():
        put(A.d, t)
        s = comes(B.d, t)
        check(s is not None, f"text ({n}, {len(t.encode())} bytes) host to visitor", s)
        u = t[::-1] if n == "plain" else t + " (back)"
        put(B.d, u)
        s = comes(A.d, u)
        check(s is not None, f"text ({n}) visitor to host", s)
    big = "x" * 1_200_000
    put(A.d, big)
    told = says_soon(A, "clip-too-big-host", "over 1 MB")
    s = comes(B.d, big, 1)
    check(not s and told, "text of 1.2 MB copied at the host: it doesn't go, and the host's window says so", (s, told))
    big = "y" * 1_200_000
    put(B.d, big)
    told = says_soon(B, "clip-too-big-visitor", "over 1 MB")
    s = comes(A.d, big, 1)
    check(not s and told, "text of 1.2 MB copied at the visitor: it doesn't go, and the visitor's window says so", (s, told))
    put(A.d, "after the big one")
    check(comes(B.d, "after the big one") is not None, "text still goes after one that was too big")


@part
def picture():
    from PIL import Image
    im = Image.effect_mandelbrot((1400, 900), (-2, -1.2, 1, 1.2), 90).convert("RGB")
    for x in range(0, 1400, 7):
        im.putpixel((x, 450), (255, 0, 0))
    im.save(WORK / "p1.png")
    im.transpose(Image.ROTATE_180).save(WORK / "p2.png")
    for src, dst, f, n in ((A.d, B.d, "p1.png", "host to visitor"), (B.d, A.d, "p2.png", "visitor to host")):
        put(src, file=WORK / f, kind="image/png")
        t0 = time.time()
        got = until(lambda: "image/png" in kinds(dst) and get(dst, "image/png"), 12)
        ok = False
        if got:
            (WORK / "got.png").write_bytes(got)
            ok = list(image(WORK / "got.png").resize((200, 100)).getdata()) == list(image(WORK / f).resize((200, 100)).getdata()) and image(WORK / "got.png").tobytes() == image(WORK / f).tobytes()
        check(ok, f"a picture of 1400x900, {n}, every pixel the same", f"{round(time.time() - t0, 1)} s, {len(got or b'')} bytes")
        time.sleep(2)


@part
def files():
    src = WORK / "copied"
    (src / "folder" / "inner").mkdir(parents=True, exist_ok=True)
    (src / "tài liệu 1.txt").write_text("nội dung một", encoding="utf-8")
    (src / "two.bin").write_bytes(os.urandom(3_000_000))
    (src / "folder" / "inner" / "three.txt").write_text("three")
    import urllib.parse
    for s, d, n in ((A.d, B.d, "host to visitor"), (B.d, A.d, "visitor to host")):
        uris = "\r\n".join("file://" + urllib.parse.quote(str(p)) for p in (src / "tài liệu 1.txt", src / "two.bin", src / "folder")) + "\r\n"
        (WORK / "uris").write_text(uris)
        put(s, file=WORK / "uris", kind="text/uri-list")
        t0 = time.time()

        def there():
            if "text/uri-list" not in kinds(d):
                return None
            ps = [urllib.parse.unquote(u[7:].strip()) for u in get(d, "text/uri-list").decode().splitlines() if u.startswith("file://")]
            return ps if ps and str(src) not in ps[0] else None

        got = until(there, 15)
        took = round(time.time() - t0, 1)
        h = lambda p: hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
        ok = False
        if got:
            by = {pathlib.Path(p).name: pathlib.Path(p) for p in got}
            ok = set(by) == {"tài liệu 1.txt", "two.bin", "folder"} and h(by["two.bin"]) == h(src / "two.bin") and (by["folder"] / "inner" / "three.txt").read_text() == "three" and by["tài liệu 1.txt"].read_text(encoding="utf-8") == "nội dung một"
        check(ok, f"copied files and a folder, {n}, same contents", f"{took} s: {got}")
        time.sleep(1)


def toggle_on_host():
    """The clipboard switch of the session in the host's connection window."""
    w = A.find("Connection")
    assert w, "no connection window"
    on(A.d, ["xdotool", "windowactivate", "--sync", w])
    gx, gy, *_ = A.geo(w)
    A.at(gx + 99, gy + 207)
    return A.shot("clip-host-switch")


@part
def off_on_host():
    put(A.d, "before off")
    comes(B.d, "before off")
    toggle_on_host()
    time.sleep(1)
    c = A.p.text()[-600:]
    put(A.d, "said on the host while off")
    check(comes(B.d, "said on the host while off", 4) is None, "switched off on the host: what is copied there stays there", get(B.d)[:60])
    put(B.d, "said by the visitor while off")
    check(comes(A.d, "said by the visitor while off", 4) is None, "switched off on the host: what the visitor copies stays there", get(A.d)[:60])
    B.shot("clip-visitor-off")
    toggle_on_host()
    time.sleep(1)
    check(get(B.d).decode() == "said by the visitor while off", "switching it on again sends nothing by itself to the visitor", get(B.d)[:60])
    put(A.d, "on again")
    check(comes(B.d, "on again") is not None, "switched on again: it goes again")


@part
def off_on_visitor():
    B.front()
    B.menu("keyboard", "Turn off clipboard sharing")
    put(A.d, "host, visitor's side off")
    check(comes(B.d, "host, visitor's side off", 4) is None, "turned off by the visitor: nothing comes in", get(B.d)[:60])
    put(B.d, "visitor, own side off")
    check(comes(A.d, "visitor, own side off", 4) is None, "turned off by the visitor: nothing goes out", get(A.d)[:60])
    B.menu("keyboard", "Turn off clipboard sharing")
    put(B.d, "visitor on again")
    check(comes(A.d, "visitor on again") is not None, "turned on again by the visitor: it goes again")


@part
def copied_in_other_programs():
    """xclip hands over up to 1 MB at once; programs with windows give a longer text or picture in pieces."""
    from PIL import Image
    packages("python3-gi", "gir1.2-gtk-3.0", "python3-pyqt5")
    im = Image.frombytes("RGB", (900, 600), os.urandom(900 * 600 * 3))
    im.save(WORK / "noise.png")
    note("the picture's size, bytes", (WORK / "noise.png").stat().st_size)
    for kit in ("gtk", "qt"):
        for src, dst, way in ((A, B, "host to visitor"), (B, A, "visitor to host")):
            for size in (100_000, 300_000, 900_000, 1_200_000):
                t = f"{kit} {way} {size} " + "abcdefghi " * (size // 10)
                (WORK / "long.txt").write_text(t, encoding="utf-8")
                p = Proc(["/usr/bin/python3", ROOT / "tools/live/owner.py", kit, "text", WORK / "long.txt"], "owner", dict(os.environ, DISPLAY=src.d))
                p.wait_for("copied", 10)
                told = says_soon(src, f"clip-{kit}-{src.name}", "over 1 MB") if size > 1_048_576 else None
                here = len(get(src.d))
                s = comes(dst.d, t, 1 if size > 1_048_576 else 12)
                if size > 1_048_576:
                    check(not s and told, f"{kit}: a text of {len(t)} bytes, {way}: not sent, and said", (s, told, here))
                else:
                    check(s is not None, f"{kit}: a text of {len(t)} bytes, {way}", (s, f"another program reads {here}"))
                p.stop()
            p = Proc(["/usr/bin/python3", ROOT / "tools/live/owner.py", kit, "image", WORK / "noise.png"], "owner", dict(os.environ, DISPLAY=src.d))
            p.wait_for("copied", 10)
            t0 = time.time()
            here = get(src.d, "image/png")

            def same():
                b = get(dst.d, "image/png") if "image/png" in kinds(dst.d) else b""
                if not b:
                    return False
                (WORK / "got.png").write_bytes(b)
                return image(WORK / "got.png").convert("RGB").tobytes() == im.tobytes()

            check(until(same, 15, 1), f"{kit}: a picture of {len(here)} bytes, {way}", round(time.time() - t0, 1))
            p.stop()


@part
def after_the_end():
    B.front()
    B.tool("disconnect", wait=2)
    put(A.d, "after the end")
    check(comes(B.d, "after the end", 4) is None, "after the session nothing goes over")
    check(get(A.d).decode() == "after the end", "and the host's clipboard still works")


if __name__ == "__main__":
    main()
