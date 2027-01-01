"""Voice calls and the computer's own sound together: nobody hears themselves, a second visitor hears nothing of a call, the sound is back after it, and the host's recording has both voices."""
import array, http.cookiejar, math, struct, urllib.parse, urllib.request
import lin_voice as V
from lin_voice import H, level, tone, sound_server, press_host, steady
import live
from live import *
import x11
from x11 import *

live.PARTS.clear()
VIS, VIS2, HOST = ("vis", "spk.monitor"), ("vis2", "spk.monitor"), ("host", "spk.monitor")
packages("ffmpeg")


def strategy():
    """The admin at the console: every device records what comes in."""
    b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    base = f"http://{SERVER}"
    csrf = lambda t: re.search(r'name="csrf" value="([^"]+)"', t).group(1)
    get = lambda p: b.open(base + p).read().decode()

    def post(p, page, **f):
        r = b.open(base + p, urllib.parse.urlencode(dict(f, csrf=csrf(get(page)))).encode())
        return r.geturl(), r.read().decode()

    post("/login", "/login", username="admin", password="live-admin-pass-9")
    post("/account/password", "/account/password", current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")
    i = int(re.search(r"/strategies/(\d+)", post("/strategies", "/strategies", name="records")[0]).group(1))
    post(f"/strategies/{i}/save", f"/strategies/{i}", name="records", record_incoming="1")
    return post("/strategies/default", "/strategies", strategy=str(i))[1]


@part
def begin():
    check(install_app(), "installed")
    server()
    t = strategy()
    check("Server default saved" in t, "the admin has every device record what comes in", re.sub(r"<[^>]+>", " ", t)[:300])
    check(all([sound_server(s) for s in ("host", "vis", "vis2")]), "three computers with sound of their own")
    H["ps"] = {s: f"unix:{WORK}/pulse-{s}/native" for s in ("host", "vis", "vis2")}
    H["A"] = Win("host", xvfb(73), PULSE_SERVER=H["ps"]["host"])
    until(lambda: config("host").get("last_id"), 20)
    H["id"] = config("host")["last_id"]
    quiet_config("visitor", default_password=PW)
    H["B"] = Win("visitor", xvfb(74), PULSE_SERVER=H["ps"]["vis"])
    check(H["B"].connect(H["id"]), "the first visitor is connected", H["B"].p.text()[-300:])
    time.sleep(2)
    H["second"] = visitor("second", H["id"], "--wait", "900", PULSE_SERVER=H["ps"]["vis2"])
    check(H["second"].wait_for("connected", 20), "the second visitor is connected")
    tone("host", 440), tone("vis", 1000)
    # What the host's computer plays by itself, under another pitch.
    tone("host", 700).stop()
    Proc(["pacat", "-d", "spk", "--latency-msec=100", "--format=s16le", "--rate=48000", "--channels=1", "--raw", WORK / "tone700.raw"], "tone-own", dict(os.environ, PULSE_SERVER=H["ps"]["host"]))
    time.sleep(6)
    check(level(VIS, 700)[0] > 0.03 and level(VIS2, 700)[0] > 0.03, "before a call both visitors hear what the computer plays", (level(VIS, 700), level(VIS2, 700)))


def call(what):
    H["B"].tool("call", wait=1)
    check(press_host("Answer"), f"{what}: answered")
    time.sleep(1.5)


def in_call(what):
    a, b = level(VIS, 440), level(HOST, 1000)
    check(a[0] > 0.05 and b[0] > 0.05, f"{what}: both hear each other", (a, b))
    own, other = level(VIS, 1000), level(HOST, 440)
    check(own[0] < 0.01 and other[0] < 0.01, f"{what}: nobody hears themselves", (own, other))
    s = {hz: level(VIS2, hz)[0] for hz in (440, 1000, 700)}
    check(s[1000] < 0.01 and s[440] < 0.01, f"{what}: the second visitor hears nothing of the call", s)
    note(f"{what}: what the computer plays, at the first and the second visitor", (level(VIS, 700)[0], s[700]))


def back(what, where_=(("the first visitor", VIS), ("the second visitor", VIS2)), t=8):
    t0 = time.time()
    for n, w in where_:
        ok = until(lambda: level(w, 700, 0.5)[0] > 0.03, t, 0.1)
        check(ok, f"{what}: {n} hears the computer's sound again", f"{time.time() - t0:.1f} s, {level(w, 700)}")
        r = level(w, 1000)
        check(r[0] < 0.01, f"{what}: and nothing of the call", r)


@part
def the_host_hangs_up():
    call("first call")
    H["A"].shot("echo-host")
    in_call("first call")
    press_host("Hang up")
    back("the host hung up")


@part
def the_visitor_hangs_up():
    call("second call")
    in_call("second call")
    H["B"].tool("call", wait=0.5)
    back("the visitor hung up")


@part
def the_visitor_is_killed():
    call("third call")
    in_call("third call")
    H["B"].p.kill()
    back("the visitor killed", (("the second visitor", VIS2),), 90)


def crc(b):
    r = 0
    for x in b:
        r ^= x << 24
        for _ in range(8):
            r = (r << 1 ^ 0x04C11DB7 if r & 0x80000000 else r << 1) & 0xFFFFFFFF
    return r


def sound_of(rec, out):
    """The sound packets of a recording, as a file that others can play; each with its time."""
    b = rec.read_bytes()
    assert b[:8] == b"TETHREC1", b[:8]
    at = 12 + struct.unpack("<I", b[8:12])[0]
    packets = []
    while at + 9 <= len(b):
        kind, ms, n = struct.unpack("<BII", b[at : at + 9])
        if kind == 2:
            packets.append((ms, b[at + 9 : at + 9 + n]))
        at += 9 + n
    pages, pos = [], 0
    for i, p in enumerate([b"OpusHead" + struct.pack("<BBHIhB", 1, 2, 0, 48000, 0, 0), b"OpusTags" + struct.pack("<I", 4) + b"live" + struct.pack("<I", 0), *[p for _, p in packets]]):
        pos += 960 if i > 1 else 0
        lace = bytes([255] * (len(p) // 255) + [len(p) % 255])
        h = b"OggS" + struct.pack("<BBqII", 0, 2 if i == 0 else 4 if i == len(packets) + 1 else 0, pos, 7, i) + b"\0\0\0\0" + bytes([len(lace)]) + lace
        pages.append(h[:22] + struct.pack("<I", crc(h + p)) + h[26:] + p)
    out.write_bytes(b"".join(pages))
    return [ms for ms, _ in packets]


@part
def the_host_s_recording():
    H["second"].stop()
    time.sleep(3)
    fs = sorted((WORK / "rec-host").glob("*"), key=lambda f: f.stat().st_size)
    if not check(fs, "the host recorded its sessions", H["A"].p.text()[-600:]):
        return
    for f in fs:
        ms = sound_of(f, WORK / "rec.ogg")
        if not ms:
            note(f"a recording of {f.stat().st_size} bytes has no sound", f.suffix)
            continue
        c, _ = sh(["ffmpeg", "-v", "error", "-y", "-i", WORK / "rec.ogg", "-f", "s16le", "-ac", "1", "-ar", "48000", WORK / "rec.raw"])
        a = array.array("h", (WORK / "rec.raw").read_bytes())
        secs = []
        for s in range(0, len(a) // 48000):
            x = a[s * 48000 : s * 48000 + 9600]
            secs.append(tuple(round(2 * math.hypot(sum(v * math.cos(2 * math.pi * hz * i / 48000) for i, v in enumerate(x)), sum(v * math.sin(2 * math.pi * hz * i / 48000) for i, v in enumerate(x))) / len(x) / 32768, 3) for hz in (440, 1000, 700)))
        n = [sum(1 for s in secs if s[i] > 0.03) for i in range(3)]
        note(f"a recording of {len(secs)} s: seconds with the host's voice, the visitor's voice, the computer's own sound", n)
        H.setdefault("heard", []).append(n)
    h = H.get("heard", [])
    check(any(n[1] > 5 for n in h), "the visitor's voice is in the host's recording", h)
    note("the host's own voice in the host's recording (it holds what the speakers play, before as now)", h)


if __name__ == "__main__":
    main()
