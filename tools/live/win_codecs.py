"""What leans on C code on Windows, after the C runtime became another one: H.264 and JPEG both ways of one computer, recordings of each and their export.
Sound can't be had here (no sound device), pictures on the clipboard are in win-two, printing in win-service, a call without a microphone in win-misc."""
import struct
from win32 import *

H = {}


def like(a, b):
    """How far two pictures are apart, 0 to 255, looked at small: a moving clock doesn't count."""
    from PIL import ImageChops, ImageStat
    x, y = (image(f).resize((160, 90)) for f in (a, b))
    return round(sum(ImageStat.Stat(ImageChops.difference(x, y)).mean) / 3, 1)


@part
def begin():
    server()
    set_resolution(1920, 1080)
    (WORK / "colours.py").write_text("""
import tkinter as t
r = t.Tk(); r.overrideredirect(1); r.geometry('1920x1000+0+0'); r.attributes('-topmost', 1)
c = t.Canvas(r, width=1920, height=1000, highlightthickness=0); c.pack()
for i, k in enumerate(('#c02020', '#20a040', '#2040c0', '#e0c020', '#804090', '#f0f0f0')):
    c.create_rectangle(i * 320, 0, i * 320 + 320, 1000, fill=k, width=0)
c.create_text(960, 500, text='Orbitdesk 0123', font=('Arial', 90), fill='black')
m = c.create_rectangle(0, 900, 60, 960, fill='black')
def go(x=0):
    c.coords(m, x, 900, x + 60, 960); r.after(40, go, (x + 20) % 1860)
go(); r.mainloop()
""")
    H["w"] = Proc([sys.executable, WORK / "colours.py"], "colours")
    time.sleep(3)
    H["p"], H["id"] = host("host")
    H["truth"] = shot("codec-truth")


@part
def sessions():
    for c in ("h264", "jpeg", "auto"):
        n = f"vis-{c}"
        quiet_config(n, codec=c)
        # A recording holds JPEG pictures, so a session that is recorded isn't sent as H.264: first one that isn't.
        f = OUT / f"codec-{c}-not-recorded.png"
        v = visitor(n, H["id"], "--snapshot", f, "--wait", "6", log=f"{n}-not-recorded")
        r = v.done(90)
        d = like(H["truth"], f) if f.exists() else None
        frames = re.findall(r"^frame \d+: .* full=(true|false)", v.text(), re.M)
        # From H.264 each picture comes out whole, JPEG sends what has changed.
        whole = frames.count("true") / max(1, len(frames))
        check(r == 0 and d is not None and d < 12 and (whole < 0.5 if c == "jpeg" else whole == 1), f"{c}, not recorded: the visitor sees what is on the screen, sent that way", (r, d, len(frames), whole))
        f = OUT / f"codec-{c}.png"
        rec = WORK / f"rec-{c}"
        rec.mkdir()
        v = visitor(n, H["id"], "--record", "--snapshot", f, "--wait", "8", ORBITDESK_RECORDINGS_DIR=str(rec))
        r = v.done(90)
        d = like(H["truth"], f) if f.exists() else None
        check(r == 0 and d is not None and d < 12, f"{c}, recorded: the visitor sees what is on the screen", (r, d, v.text()[-300:]))
        note(f"{c}: pictures in all", len(re.findall(r"^frame", v.text(), re.M)))
        files = list(rec.glob("*.orbitdesk-rec"))
        if not check(files and files[0].stat().st_size > 20000, f"{c}: a recording", [(x.name, x.stat().st_size) for x in rec.glob("*")]):
            continue
        out = OUT / f"codec-{c}.avi"
        r, t = cli(n, "recordings", "export", files[0], out)
        b = out.read_bytes() if out.exists() else b""
        check(r == 0 and b[:4] == b"RIFF" and b[8:12] == b"AVI " and struct.unpack("<I", b[4:8])[0] <= len(b), f"{c}: its export is an AVI", (r, len(b), t[-200:]))
        # The pictures in it, as they are.
        pics = [b[m.start() + 8:m.start() + 8 + struct.unpack("<I", b[m.start() + 4:m.start() + 8])[0]] for m in re.finditer(rb"00d[bc]", b)]
        pics = [x for x in pics if x[:2] == b"\xff\xd8"]
        if check(len(pics) > 10, f"{c}: it has pictures", len(pics)):
            g = OUT / f"codec-{c}-recorded.png"
            (WORK / "x.jpg").write_bytes(pics[len(pics) // 2])
            image(WORK / "x.jpg").save(g)
            check(like(H["truth"], g) < 12, f"{c}: and they are what was on the screen", like(H["truth"], g))
    check(H["p"].alive(), "the host is still there", H["p"].text()[-300:])


if __name__ == "__main__":
    main()
