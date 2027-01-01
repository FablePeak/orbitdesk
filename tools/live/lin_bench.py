"""How fast the host sends and takes: the program of 8e242ae (prog-old) against the one to be released (prog), on one machine, run by run in turn.
lin_bench.py clean | delay | loss [runs]
lin_bench.py screen [runs]: only what reading the screen costs, on a real X server with two displays."""
import random, statistics
from live import *
import x11
from x11 import *

LINK = sys.argv[1]
RUNS = int(sys.argv[2]) if len(sys.argv) > 2 else 6
BENCH = str(ROOT / "tools/live/bench/target/release/bench")
SLOW = LINK in ("delay", "loss")
BEFORE = "3d88bd4" if LINK == "screen" else "8e242ae"
MB = {"clean": 500, "delay": 100, "loss": 12, "screen": 1}[LINK]
NET = {"clean": None, "screen": None, "delay": "delay 25ms limit 50000", "loss": "delay 25ms loss 1% limit 50000"}[LINK]
VER = {"old": find("orbitdesk", "prog-old"), "new": find("orbitdesk", "prog")}
PORT = {"old": 21811, "new": 21812}
SHM = pathlib.Path("/dev/shm/bench")
GOT = {}
GOT_PAINT = []

packages(*BASE, "pulseaudio", "pulseaudio-utils", "iperf3", "iproute2", "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-legacy", "feh")


def add(what, ver, v, better):
    GOT.setdefault((what, better), {}).setdefault(ver, []).append(v)
    say(f"  {ver} {what}: {v}")


def net(on_):
    sh("sudo tc qdisc del dev lo root 2>/dev/null; true", quiet=True)
    if on_ and NET:
        sh(f"sudo ip link set lo mtu 1500; sudo tc qdisc add dev lo root netem {NET}", quiet=True)


def begin_():
    SHM.mkdir(exist_ok=True)
    with open(SHM / "src.bin", "wb") as f:
        for _ in range(MB):
            f.write(os.urandom(1 << 20))
    # The libraries the program needs.
    install_app()
    server()
    if LINK == "screen":
        d = xorg(70)
        plug(d, (0, "1920x1080", "0x0"), (1, "1280x1024", "1920x0"))
    else:
        d = xvfb(70)
    sh("pulseaudio --start --exit-idle-time=-1; pactl load-module module-null-sink sink_name=spk; pactl set-default-sink spk")
    import array, math
    (WORK / "tone.raw").write_bytes(array.array("h", (int(9000 * math.sin(2 * math.pi * 440 * i / 48000)) for i in range(48000 * 4))).tobytes() * 400)
    Proc(["pacat", "-d", "spk", "--format=s16le", "--rate=48000", "--channels=1", "--raw", WORK / "tone.raw"], "tone")
    for v in VER:
        os.environ["LIVE_APP"] = VER[v]
        import live
        live.APP = None
        quiet_config(v, direct_access=True, direct_port=PORT[v])
    quiet_config("vis")
    GOT_PAINT.append(Proc([BENCH, "paint", "7200", "60"], "paint", dict(os.environ, DISPLAY=d)))
    Proc(["iperf3", "-s", "-p", "5301"], "iperf")
    say(sh("nproc; uname -r", quiet=True)[1])
    return d


def watch(v, secs, *more):
    c, out = sh([BENCH, "watch", f"127.0.0.1:{PORT[v]}", PW, str(secs), *more], secs + 40, quiet=True)
    for l in out.splitlines():
        if "slow answers" in l:
            say(v, *more, l)
    try:
        return json.loads(out.strip().splitlines()[-1])
    except Exception:
        say("watch broke:", out[-400:])
        return None


def iperf(port, *more, t=5):
    c, out = sh(["iperf3", "-c", "127.0.0.1", "-p", str(port), "-t", str(t), "-J", *more], t + 40, quiet=True)
    try:
        e = json.loads(out)["end"]
        return e
    except Exception:
        say("iperf broke:", out[-300:])
        return None


def screen(v, d):
    """Pictures a second and the host's processor time, while the screen changes all the time and while it stands still."""
    p = Proc([VER[v], "host"], f"host-{v}", env_of(v, DISPLAY=d))
    assert p.wait_for(r"one-time", 30), p.text()[-500:]
    time.sleep(1)
    painter = GOT_PAINT[0].pid
    for codec, fps in (("jpeg", 30), ("h264", 30), ("h264", 60)):
        c0 = cpu(p.pid)
        r = watch(v, 8, codec, str(fps))
        if r:
            add(f"busy screen, {codec} at {fps}: pictures a second", v, r["fps"], "more")
            add(f"busy screen, {codec} at {fps}: host's processor time a picture, ms", v, round((cpu(p.pid) - c0) * 1000 / max(1, r["fps"] * 8), 2), "less")
    os.kill(painter, 19)
    try:
        time.sleep(1)
        for fps in (30, 60):
            c0, t0 = cpu(p.pid), time.time()
            watch(v, 8, "h264", str(fps))
            add(f"still screen at {fps}: host's processor, per cent of one core", v, round((cpu(p.pid) - c0) * 100 / (time.time() - t0), 1), "less")
    finally:
        os.kill(painter, 18)
    p.stop()


def one(v, d):
    if LINK == "screen":
        return screen(v, d)
    p = Proc([VER[v], "host"], f"host-{v}", env_of(v, DISPLAY=d))
    assert p.wait_for(r"one-time", 30), p.text()[-500:]
    time.sleep(1)
    to = f"127.0.0.1:{PORT[v]}"
    # The visitor is the same program for both.
    run = lambda *a, t=400: sh([VER["new"], "connect", to, "--password", PW, *a], t, env_of("vis"), True)
    cpu0 = cpu(p.pid)
    for what, a in (("download, MB/s", ["--get", str(SHM / "src.bin"), "--into", str(SHM / "down")]), ("upload, MB/s", ["--put", str(SHM / "src.bin"), "--into", str(SHM / "up")])):
        shutil.rmtree(SHM / a[-1].split("/")[-1], ignore_errors=True)
        (SHM / a[-1].split("/")[-1]).mkdir()
        t0 = time.time()
        c, out = run(*a)
        s = time.time() - t0
        ok = (pathlib.Path(a[-1]) / "src.bin").exists() and (pathlib.Path(a[-1]) / "src.bin").stat().st_size == MB << 20
        if c == 0 and ok:
            add(what, v, round(MB * 1.048576 / s, 2), "more")
        else:
            say("transfer broke", c, out[-400:])
        shutil.rmtree(a[-1], ignore_errors=True)
    add("host's processor time for both files, s", v, round(cpu(p.pid) - cpu0, 2), "less")
    f = Proc([VER["new"], "connect", to, "--password", PW, "--forward", f"{PORT[v] + 100}:127.0.0.1:5301"], f"fwd-{v}", env_of("vis"))
    f.wait_for("forwarding", 20)
    t = 10 if SLOW else 4
    for what, a in (("tunnel to the host, Mbit/s", []), ("tunnel from the host, Mbit/s", ["-R"])):
        e = iperf(PORT[v] + 100, *a, t=t)
        if e:
            add(what, v, round(e["sum_received"]["bits_per_second"] / 1e6, 1), "more")
    e = iperf(PORT[v] + 100, "--bidir", t=t)
    if e:
        add("tunnel both ways at once: to the host, Mbit/s", v, round(e["sum_received"]["bits_per_second"] / 1e6, 1), "more")
        add("tunnel both ways at once: from the host, Mbit/s", v, round(e["sum_received_bidir_reverse"]["bits_per_second"] / 1e6, 1), "more")
    f.stop()
    s = 12 if SLOW else 7
    for codec, fps in (("jpeg", 30), ("h264", 30), ("h264", 60)):
        r = watch(v, s, codec, str(fps))
        if r:
            n = f"busy screen, {codec} at {fps}"
            add(f"{n}: pictures a second", v, r["fps"], "more")
            if codec == "jpeg":
                add(f"{n}: age of a picture, median ms", v, r["age50"], "less")
                add(f"{n}: age of a picture, 95 %, ms", v, r["age95"], "less")
            add(f"{n}: answer to a ping, median ms", v, r["rtt50"], "less")
            add(f"{n}: answer to a ping, 99 %, ms", v, r["rtt99"], "less")
    for n, more in (("sound alone", ["sound"]), ("sound during a download", ["sound", f"get={SHM}/src.bin"]), ("a download without sound", [f"get={SHM}/src.bin"])):
        r = watch(v, s, "jpeg", "30", *more)
        if r:
            if "sound" in more:
                add(f"{n}: packets a second (50 wanted)", v, round(r["audio"] / s, 2), "more")
                add(f"{n}: packets lost", v, r["audio_lost"], "less")
                add(f"{n}: longest gap, ms", v, r["gap_max"], "less")
                add(f"{n}: gap, 99 %, ms", v, r["gap99"], "less")
            if len(more) > 1 or "sound" not in more:
                add(f"{n}: file, MB/s", v, r["file_mb_s"], "more")
                add(f"{n}: pictures a second", v, r["fps"], "more")
                add(f"{n}: answer to a ping, median ms", v, r["rtt50"], "less")
                add(f"{n}: answer to a ping, 99 %, ms", v, r["rtt99"], "less")
    p.stop()


def cpu(pid):
    a = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(a[11]) + int(a[12])) / os.sysconf("SC_CLK_TCK")


def table(final=False):
    lines = [f"| what | {BEFORE}: median (lowest–highest) | new: median (lowest–highest) | change | beyond the noise? |", "|---|---|---|---|---|"]
    for (what, better), g in GOT.items():
        a, b = g.get("old", []), g.get("new", [])
        if not a or not b:
            continue
        ma, mb = statistics.median(a), statistics.median(b)
        ch = (mb - ma) / ma * 100 if ma else 0
        worse = ch < 0 if better == "more" else ch > 0
        # How often a run of the new one is worse than a run of the old one: 0.5 is no difference.
        u = sum((y < x if better == "more" else y > x) + 0.5 * (x == y) for x in a for y in b) / (len(a) * len(b))
        says = ("slower" if u >= 0.85 else "faster" if u <= 0.15 else "no") + f" ({u:.2f})"
        lines.append(f"| {what} | {ma:g} ({min(a):g}–{max(a):g}) | {mb:g} ({min(b):g}–{max(b):g}) | {ch:+.1f} % | {says} |")
    t = "\n".join(lines)
    print("\n===== RESULTS " + LINK + f", {len(next(iter(GOT.values()))['old']) if GOT else 0} runs\n" + t + "\n===== 0 pass", flush=True)
    (OUT / f"bench-{LINK}.md").write_text(t, encoding="utf-8")
    (OUT / f"bench-{LINK}.json").write_text(json.dumps({k[0]: v for k, v in GOT.items()}, indent=1), encoding="utf-8")
    if final and os.environ.get("GITHUB_STEP_SUMMARY"):
        open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8").write(t + "\n")


if __name__ == "__main__":
    d = begin_()
    net(True)
    t0 = time.time()
    try:
        for r in range(RUNS):
            say(f"==== run {r + 1} of {RUNS}, {round(time.time() - t0)} s")
            for v in (("old", "new") if r % 2 == 0 else ("new", "old")):
                one(v, d)
            table()
            if time.time() - t0 > 40 * 60:
                break
    finally:
        net(False)
        table(True)
        Proc.end_all()
