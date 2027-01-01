"""A visitor that stops reading, in every kind of session: Disconnect, each permission taken back, the end of the session. And a tunnel whose far end stops reading."""
import socket
from live import *
import x11
from x11 import *

packages(*BASE, "pulseaudio", "pulseaudio-utils")
BENCH = str(ROOT / "tools/live/bench/target/release/bench")
H = {}
ADDR = "127.0.0.1:21801"


@part
def begin():
    check(install_app(), "installed")
    if os.environ.get("WHICH") == "old":
        os.environ["LIVE_APP"] = find("orbitdesk", "prog-old")
    server()
    sh("pulseaudio --start --exit-idle-time=-1; pactl load-module module-null-sink sink_name=spk")
    sh("sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends v4l2loopback-dkms ffmpeg 2>&1 | tail -1; sudo modprobe v4l2loopback exclusive_caps=1 card_label=made-up; sudo udevadm settle; sleep 2; sudo chmod 666 /dev/video*; ls -l /dev/video*", 400)
    Proc(["ffmpeg", "-re", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30", "-pix_fmt", "yuyv422", "-f", "v4l2", "/dev/video0"], "camera")
    H["d"] = xvfb(81)
    Proc([BENCH, "paint", "7200", "60"], "paint", dict(os.environ, DISPLAY=H["d"]))
    (WORK / "big.bin").write_bytes(os.urandom(64 << 20) * 8)
    (WORK / "in").mkdir()
    quiet_config("host", direct_access=True, direct_port=21801)
    start()


def start():
    H["w"] = Win("host", H["d"])
    time.sleep(1)


def sink_server(port, read):
    """Something to forward to: it takes the connection and reads nothing, or sends without end."""
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", port))
    s.listen(8)
    kept = []

    def run():
        while True:
            try:
                c, _ = s.accept()
            except OSError:
                return
            kept.append(c)
            if read == "sends":
                threading.Thread(target=lambda c=c: pour(c), daemon=True).start()

    def pour(c):
        try:
            while True:
                c.sendall(b"x" * 65536)
        except OSError:
            pass

    threading.Thread(target=run, daemon=True).start()
    return s, kept


KINDS = {
    "control": ["privacy-no"],
    "view": [],
    "files": [f"get={WORK}/big.bin", "after=0.2"],
    "upload": [f"put={WORK}/in"],
    "tunnel": ["open=127.0.0.1:9301"],
    "terminal": [],
    "camera": [],
}


def hang(kind, *more, name=None):
    v = Proc([BENCH, "hang", ADDR, PW, kind, *KINDS[kind], *more], name or f"hang-{kind}")
    ok = v.wait_for("stopped reading", 20)
    time.sleep(2.5)  # until every buffer on the way is full
    return v if ok else check(False, f"{kind}: a visitor that stops reading gets in", v.text()[-300:]) and None


def connection():
    w = until(lambda: H["w"].find("Connection"), 8)
    if w:
        on(H["d"], ["xdotool", "windowactivate", "--sync", w])
        time.sleep(0.4)
    return w


def place(word, nth=0):
    """Where a word of the connection window is."""
    w = connection()
    if not w:
        return None
    x, y, ww, h = H["w"].geo(w)
    f = H["w"].shot("look")
    return where(f, word, nth, box=(x, y, x + ww, y + h))


def log_len():
    return len(H["w"].p.text())


def ended(since, t=40):
    t0 = time.time()
    ok = until(lambda: re.search(r"session from .* ended", H["w"].p.text()[since:]), t, 0.05)
    return round(time.time() - t0, 2) if ok else None


@part
def disconnect():
    """The person here presses Disconnect while the visitor has stopped reading."""
    sink_server(9301, "sends")
    for kind in KINDS:
        v = hang(kind)
        if not v:
            continue
        p = place("Disconnect")
        H["w"].shot(f"hang-{kind}")
        if not check(p, f"{kind}: the connection window has Disconnect"):
            v.kill()
            continue
        since = log_len()
        H["w"].at(*p, wait=0)
        s = ended(since)
        check(s is not None and s < 2, f"Disconnect with a hung visitor, {kind}", f"ended after {s} s")
        gone = until(lambda: not H["w"].find("Connection"), 15, 0.1)
        H["w"].shot(f"hang-{kind}-after")
        check(gone, f"{kind}: and the connection window is gone")
        t = until(lambda: not v.alive() or "gone" in v.text(), 30, 0.2)
        note(f"{kind}: the hung visitor's connection was closed", "yes" if t else "not within 30 s")
        v.kill()


SWITCHES = ["Clipboard", "Sound", "File transfer", "TCP tunnel", "Recording", "Privacy mode", "Block user input", "Remote printer", "Remote restart", "Keyboard"]


@part
def each_switch():
    """Every permission of the connection window, taken back and given again with a hung visitor."""
    v = hang("control", name="hang-switches")
    connection()
    f = H["w"].shot("switches")
    say(text_of(f)[:900])
    import live
    for s in SWITCHES:
        p = place(s)
        if not p:
            note(f"no switch {s!r} on the screen")
            continue
        a = image(H["w"].shot("look"))
        t0 = time.time()
        H["w"].at(*p, wait=0.25)
        b = image(H["w"].shot("look"))
        w = H["w"].find("Connection")
        x, y, ww, h = H["w"].geo(w)
        box = (x, y + 120, x + ww, y + h)
        from PIL import ImageChops
        d = ImageChops.difference(a.crop(box).convert("L"), b.crop(box).convert("L")).getbbox()
        check(d is not None, f"switch {s!r} answers at once with a hung visitor", d)
        H["w"].at(*p, wait=0.2)
    p = place("Disconnect")
    since = log_len()
    H["w"].at(*p, wait=0)
    s = ended(since)
    check(s is not None and s < 2, "and Disconnect still works after all of them", f"{s} s")
    v.kill()


def running(what):
    return bool(sh(f"pgrep -f '{what}'", quiet=True)[1].strip())


@part
def what_a_switch_does():
    """Taking a permission back with a hung visitor ends what it allowed: blocked input, a file on its way in and out, a tunnel, sound."""
    # Files out: the host's reading of the file ends.
    import live
    held = lambda n: sh(f"ls -l /proc/{H['w'].p.pid}/fd | grep -c '{n}'", quiet=True)[1].strip() != "0"
    for kind, word, name, still in (("files", "File transfer", "sending a file", lambda: held("big.bin")), ("upload", "File transfer", "taking a file", lambda: held("hang.bin")), ("tunnel", "TCP tunnel", "a tunnel", lambda: "9301" in sh("ss -tnp state established | grep orbitdesk | grep 9301", quiet=True)[1])):
        v = hang(kind, name=f"hang-take-{kind}")
        p = place(word)
        if not v or not check(p and still(), f"{name}: under way, and its switch is there", (p, still())):
            H["w"].shot(f"no-switch-{kind}")
            if v:
                v.kill()
            continue
        t0 = time.time()
        H["w"].at(*p, wait=0)
        ok = until(lambda: not still(), 30, 0.05)
        check(ok and time.time() - t0 < 2, f"{name}: permission taken back with a hung visitor, it stops", f"after {round(time.time() - t0, 2)} s")
        v.kill()
        time.sleep(1.5)
    v = Proc([BENCH, "hang", ADDR, PW, "terminal"], "hang-take-terminal")
    v.wait_for("stopped reading", 15)
    time.sleep(2)
    check(running("[y]es live-check-flood"), "a terminal: a command runs in it")
    since = log_len()
    v.kill()
    t0 = time.time()
    ok = until(lambda: not running("[y]es live-check-flood"), 30, 0.1)
    check(ok, "the visitor's program is killed: the command in its terminal ends", f"after {round(time.time() - t0, 1)} s")


@part
def host_quits():
    """The program here is closed while a visitor doesn't read."""
    v = hang("files", name="hang-quit")
    p = H["w"].p
    t0 = time.time()
    p.p.terminate()
    ok = until(lambda: not p.alive(), 20, 0.05)
    check(ok, "the host's program is asked to quit with a hung visitor: it goes", f"after {round(time.time() - t0, 2)} s")
    p.kill()
    v.kill()
    start()


@part
def visitor_says_bye_and_hangs():
    """The visitor ends the session itself, then doesn't read."""
    since = log_len()
    v = hang("view", "after=1", name="hang-alone")
    t0 = time.time()
    s = ended(since, 150)
    note("left alone, a hung visitor is dropped after", f"{s} s" if s else "not within 150 s")
    v.kill()
    time.sleep(2)


@part
def tunnel_target_stops_reading():
    """What a tunnel goes to takes the connection and never reads."""
    srv, kept = sink_server(9302, "never")
    # Alone: how long the rest of the session stands still.
    for what in ("disconnect", "tunnel", "block"):
        v = Proc([BENCH, "stall", ADDR, PW, "127.0.0.1:9302", *(["block"] if what == "block" else [])], f"stall-{what}")
        v.wait_for("in", 15)
        time.sleep(6)  # the far end's buffers fill
        word = {"disconnect": "Disconnect", "tunnel": "TCP tunnel", "block": "Block user input"}[what]
        p = place(word)
        H["w"].shot(f"stall-{what}")
        if not check(p, f"a stuck tunnel target: {word!r} is on the screen", v.text()[-300:]):
            v.kill()
            time.sleep(2)
            continue
        since = log_len()
        n = len(v.text())
        t0 = time.time()
        H["w"].at(*p, wait=0)
        if what == "disconnect":
            s = ended(since, 40)
            check(s is not None and s < 2, "a tunnel's target has stopped reading: Disconnect ends the session at once", f"{s} s")
        elif what == "tunnel":
            ok = until(lambda: "Perms" in v.text()[n:] or "TunnelClose" in v.text()[n:], 40, 0.05)
            check(ok and time.time() - t0 < 2, "tunnels taken back: the visitor is told and the tunnel closed", f"{round(time.time() - t0, 2)} s: {v.text()[n:][:300]}")
        else:
            m = until(lambda: re.search(r"user input unblocked", H["w"].p.text()[since:]), 60, 0.05)
            note("Block input taken back while a tunnel's target has stopped reading: the input is free again after", f"{round(time.time() - t0, 2)} s" if m else "not within 60 s")
        v.kill()
        time.sleep(3)
        say(v.text()[-600:])


@part
def second_tunnel():
    """One session forwards to two places; one of them stops reading. What about the other?"""
    sink_server(9303, "never")
    s2, _ = sink_server(9304, "sends")
    quiet_config("vis")
    f = visitor("vis", ADDR, "--forward", "9401:127.0.0.1:9303", "--forward", "9402:127.0.0.1:9304", log="two-tunnels")
    f.wait_for("forwarding", 15)
    time.sleep(1)
    b = socket.create_connection(("127.0.0.1", 9402), 5)
    b.settimeout(None)
    got = [0]

    def read():
        try:
            while True:
                n = len(b.recv(65536))
                if not n:
                    return
                got[0] += n
        except OSError:
            pass

    threading.Thread(target=read, daemon=True).start()
    time.sleep(2)
    free = got[0] / 2
    a = socket.create_connection(("127.0.0.1", 9401), 5)
    a.settimeout(1)

    def push():
        try:
            while True:
                a.sendall(b"y" * 65536)
        except OSError:
            pass

    threading.Thread(target=push, daemon=True).start()
    marks = []
    for _ in range(40):
        g = got[0]
        time.sleep(1)
        marks.append(round((got[0] - g) / 1e6, 1))
    still = 0
    for m in marks:
        still = still + 1 if m == 0 else 0
    note("the other tunnel, MB in each second after the first one's far end stopped reading", f"before: {round(free / 1e6, 1)} a second; then {marks}")
    f.stop()


if __name__ == "__main__":
    main()
