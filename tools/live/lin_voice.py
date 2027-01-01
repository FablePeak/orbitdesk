"""Row 64: voice calls, with a sound server whose devices are empty pipes, and a tone to listen for."""
import array, math
from live import *
import x11
from x11 import *

packages(*BASE, "dbus-daemon", "pulseaudio", "pulseaudio-utils")
H = {}
HOST, VIS, HOSTMIC, VISMIC = ("host", "spk.monitor"), ("vis", "spk.monitor"), ("host", "mic"), ("vis", "mic")


def pa(cmd, side=None, quiet=True):
    e = dict(os.environ)
    if side:
        e["PULSE_SERVER"] = f"unix:{WORK}/pulse-{side}/native"
    return sh(cmd, 20, e, quiet)


def sound_server(side):
    """A computer's sound: one that speaks into nothing, and a microphone that hears what is played into `micpipe`."""
    d = WORK / f"pulse-{side}"
    d.mkdir(exist_ok=True)
    d.chmod(0o700)
    H[f"pa-{side}"] = Proc(["dbus-run-session", "--", "pulseaudio", "-n", "--exit-idle-time=-1", "--use-pid-file=no", "--disable-shm=true", f"--load=module-native-protocol-unix socket={d}/native auth-anonymous=1",
                            "--load=module-null-sink sink_name=spk", "--load=module-null-sink sink_name=micpipe", "--load=module-remap-source master=micpipe.monitor source_name=mic"],
                           f"pulse-{side}", dict(os.environ, PULSE_RUNTIME_PATH=str(d), XDG_CONFIG_HOME=str(d), HOME=str(d)))
    ok = until(lambda: "mic" in pa("pactl list short sources", side)[1], 15, 0.5)
    pa("pactl set-default-sink spk; pactl set-default-source mic; pactl list short sinks; pactl list short sources", side, quiet=False)
    return ok


def level(where_, hz, secs=2.0):
    """How loud a tone of `hz` is on a source, and everything together (0 to 1)."""
    f = WORK / "heard.raw"
    side, source = where_
    pa(f"timeout {secs + 0.5} parec -d {source} --latency-msec=50 --format=s16le --rate=48000 --channels=1 --raw > {f}", side)
    a = array.array("h", f.read_bytes()[: int(secs * 48000) * 2 // 2 * 2])
    if len(a) < 4800:
        return 0.0, 0.0
    n = len(a)
    w = 2 * math.pi * hz / 48000
    re_, im = sum(v * math.cos(w * i) for i, v in enumerate(a)), sum(v * math.sin(w * i) for i, v in enumerate(a))
    return round(2 * math.hypot(re_, im) / n / 32768, 4), round(math.sqrt(sum(v * v for v in a) / n) / 32768, 4)


def steady(where_, hz, secs=6.0):
    """A tone that should never stop: how much of the time it is there, the longest hole in ms, how many holes."""
    f = WORK / "steady.raw"
    side, source = where_
    pa(f"timeout {secs + 0.5} parec -d {source} --latency-msec=50 --format=s16le --rate=48000 --channels=1 --raw > {f}", side)
    a = array.array("h", f.read_bytes()[: int(secs * 48000) * 2])
    w = [math.sqrt(sum(v * v for v in a[i : i + 480]) / 480) / 32768 for i in range(0, len(a) - 480, 480)]
    on_ = [v > 0.1 for v in w]
    holes, run = [], 0
    for v in on_ + [True]:
        if v and run:
            holes.append(run * 10)
        run = 0 if v else run + 1
    say(source, "".join("#" if v else "." for v in on_))
    return dict(there_percent=round(100 * sum(on_) / max(len(on_), 1)), longest_hole_ms=max(holes, default=0), holes=len(holes))


def late(frm, to, hz):
    """How long the start of a tone takes from one computer to the other, in ms."""
    fs = {}
    for n, (side, source) in (("a", frm), ("b", to)):
        fs[n] = WORK / f"late-{n}.raw"
        e = dict(os.environ, PULSE_SERVER=f"unix:{WORK}/pulse-{side}/native")
        subprocess.Popen(f"exec timeout 7 parec -d {source} --latency-msec=20 --format=s16le --rate=48000 --channels=1 --raw > {fs[n]}", shell=True, env=e)
    time.sleep(2)
    t = tone(frm[0], hz)
    time.sleep(6)
    t.stop()
    at = {}
    for n, f in fs.items():
        a = array.array("h", f.read_bytes()[: 7 * 96000])
        at[n] = next((i / 48 for i in range(0, len(a) - 240, 240) if max(a[i : i + 240]) > 3000), None)
    return None if None in at.values() else round(at["b"] - at["a"])


def tone(side, hz):
    """A tone that goes on until it is stopped."""
    f = WORK / f"tone{hz}.raw"
    if not f.exists():
        a = array.array("h", (int(9000 * math.sin(2 * math.pi * hz * i / 48000)) for i in range(48000 * 4)))
        f.write_bytes(a.tobytes() * 60)
    return Proc(["pacat", "-d", "micpipe", "--latency-msec=100", "--format=s16le", "--rate=48000", "--channels=1", "--raw", f], f"tone-{side}", dict(os.environ, PULSE_SERVER=f"unix:{WORK}/pulse-{side}/native"))


@part
def begin():
    check(install_app(), "installed")
    server()
    check(sound_server("host") and sound_server("vis"), "each side has sound of its own")
    da, db = xvfb(71), xvfb(72)
    H["ps"] = {s: f"unix:{WORK}/pulse-{s}/native" for s in ("host", "vis")}
    H["A"] = Win("host", da, PULSE_SERVER=H["ps"]["host"])
    until(lambda: config("host").get("last_id"), 20)
    H["id"] = config("host")["last_id"]
    quiet_config("visitor", default_password=PW)
    H["B"] = Win("visitor", db, PULSE_SERVER=H["ps"]["vis"])
    check(H["B"].connect(H["id"]), "connected", H["B"].p.text()[-300:])
    time.sleep(3)
    # The computer's own sound first: what the host plays is heard at the visitor.
    f = WORK / "tone440.raw"
    tone("host", 440).stop()
    play = Proc(["pacat", "-d", "spk", "--latency-msec=100", "--format=s16le", "--rate=48000", "--channels=1", "--raw", f], "tone-spk", dict(os.environ, PULSE_SERVER=H["ps"]["host"]))
    time.sleep(6)
    s = steady(VIS, 440)
    check(s["there_percent"] >= 97, "the host's own sound is whole at the visitor", s)
    play.stop()
    time.sleep(3)
    H["tones"] = [tone("host", 440), tone("vis", 1000)]
    time.sleep(1)
    note("what the microphones hear", (level(HOSTMIC, 440), level(VISMIC, 1000)))


def streams(side):
    """Open streams: [out, in], without this script's own."""
    return pa("pactl list short sink-inputs | wc -l; pactl list short source-outputs | wc -l", side)[1].split()


def connection():
    w = H["A"].find("Connection")
    if w:
        on(H["A"].d, ["xdotool", "windowactivate", "--sync", w])
    return w


def press_host(word, t=6):
    connection()
    return H["A"].click_text(word, t=t, must=False)


@part
def refused():
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    B.shot("voice-calling")
    check(B.sees("Calling", 4), "the visitor sees that it is calling")
    connection()
    check(A.sees("Wants a", 5), "the person at the host is asked")
    A.shot("voice-asked")
    m = level(VIS, 440)
    check(m[0] < 0.003, "nothing of the host's microphone is heard before they answer", m)
    check(press_host("Decline"), "declined")
    check(B.sees("Voice call ended", 5) or not B.sees("Calling", 1), "the visitor is told", text_of(B.shot("voice-declined"))[:300])
    m = level(VIS, 440)
    check(m[0] < 0.003, "and nothing is heard", m)


@part
def both_ways():
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    A.shot("voice-on-host")
    B.shot("voice-on-visitor")
    a, b = level(VIS, 440), level(HOST, 1000)
    note("streams open during the call (out, in)", dict(host=streams("host"), visitor=streams("vis")))
    check(a[0] > 0.05, "the host's tone (440 Hz) comes out at the visitor", a)
    check(b[0] > 0.05, "the visitor's tone (1000 Hz) comes out at the host", b)
    x, y = level(VIS, 1000), level(HOST, 440)
    for n, s, hz in (("the host's voice at the visitor", VIS, 440), ("the visitor's voice at the host", HOST, 1000)):
        r = steady(s, hz)
        check(r["there_percent"] >= 97, f"{n} is whole", r)
    # The visitor's tone stops and starts again: how long it takes to the other side.
    H["tones"][1].stop()
    time.sleep(3)
    note("how late the visitor's voice is at the host, ms", late(VISMIC, HOST, 1000))
    H["tones"][1] = tone("vis", 1000)
    time.sleep(3)
    if level(VIS, 1000)[0] > 0.02:
        for t in H["tones"][:2]:
            t.stop()
        time.sleep(3)
        note("how late the visitor's own voice comes back to them, ms", late(VISMIC, VIS, 1000))
        H["tones"][0] = tone("host", 440)
    else:
        H["tones"][1].stop()
        time.sleep(1)
    H["tones"][1] = tone("vis", 1000)
    time.sleep(3)
    check(x[0] < 0.02 and y[0] < 0.02, "nobody hears themselves", (x, y))
    press_host("Hang up")
    time.sleep(1.5)
    a, b = level(VIS, 440), level(HOST, 1000)
    check(a[0] < 0.003 and b[0] < 0.003, "the host hangs up: silence on both sides", (a, b))
    check(B.sees("Voice call ended", 3) or not B.sees("End voice call", 1), "and the visitor sees it")
    note("streams open after the call (out, in)", dict(host=streams("host"), visitor=streams("vis")))


@part
def visitor_hangs_up():
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    a = level(VIS, 440)
    check(a[0] > 0.05, "a second call works", a)
    B.tool("call", wait=1.5)
    a, b = level(VIS, 440), level(HOST, 1000)
    check(a[0] < 0.003 and b[0] < 0.003, "the visitor hangs up: silence on both sides", (a, b))
    connection()
    check(not A.sees("Hang up", 1.5), "the host's window no longer has the call")


@part
def calls_back_before_answer():
    """The visitor gives up before anyone answers."""
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    connection()
    A.sees("Wants a", 5)
    B.tool("call", wait=1.5)
    connection()
    check(not A.sees("Wants a", 1.5), "the visitor gives up: the question at the host goes away", text_of(A.shot("voice-gave-up"))[:200])


@part
def switched_off_midway():
    """The host's person takes sound away during a call."""
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    connection()
    p = A.click_text("Hear sound", must=False, t=2) or A.click_text("Audio", must=False, t=2) or A.click_text("Sound", must=False, t=2)
    if not p:
        # The switch of sound in the connection window's grid: second of the first row.
        w = connection()
        gx, gy, *_ = A.geo(w)
        A.at(gx + 224, gy + 207)
    A.shot("voice-off-midway")
    time.sleep(1.5)
    a, b = level(VIS, 440), level(HOST, 1000)
    check(a[0] < 0.003 and b[0] < 0.003, "sound switched off at the host: the call ends, silence on both sides", (a, b))
    B.shot("voice-off-midway-visitor")
    say(A.p.text()[-800:])


@part
def end_of_session():
    A, B = H["A"], H["B"]
    # Ends with the program: with sound off the bar has other buttons.
    B.p.stop()
    time.sleep(2)
    B = H["B"] = Win("visitor", B.d, PULSE_SERVER=H["ps"]["vis"])
    # Somebody else is in already, and their page is in front at the host.
    first = visitor("first", H["id"], "--wait", "600")
    first.wait_for("connected", 20)
    time.sleep(2)
    check(B.connect(H["id"]), "connected, as the second visitor")
    time.sleep(3)
    connection()
    A.shot("voice-second-before")
    B.tool("chat", wait=1)
    B.type("written by the second visitor")
    B.key("Return", wait=1.5)
    B.shot("voice-second-visitor-writes")
    connection()
    f = A.shot("voice-second-writes-host")
    check(where(f, "second visitor"), "the second visitor writes while the first one's page is in front: the host's window shows it")
    # In again, so that the first one's page is in front for the call too.
    B.p.stop()
    time.sleep(3)
    B = H["B"] = Win("visitor", B.d, PULSE_SERVER=H["ps"]["vis"])
    check(B.connect(H["id"]), "connected, as the second visitor once more")
    time.sleep(3)
    connection()
    A.shot("voice-second-before-call")
    B.tool("call", wait=1.5)
    B.shot("voice-second-visitor-calls")
    w = connection()
    f = A.shot("voice-second-calls-host")
    check(where(f, "Answer"), "the second visitor calls while the first one's page is in front: the host's window shows it")
    first.stop()
    time.sleep(2)
    B.p.stop()
    time.sleep(2)
    B = H["B"] = Win("visitor", B.d, PULSE_SERVER=H["ps"]["vis"])
    check(B.connect(H["id"]), "connected again")
    time.sleep(3)
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    check(level(VIS, 440)[0] > 0.05, "a call in the new session")
    B.p.kill()
    time.sleep(20)
    # "1": the made-up microphone listens to its own source by a stream.
    until(lambda: int(streams("host")[1]) <= 1, 120, 2)
    check(int(streams("host")[1]) <= 1, "the visitor's program killed: the host's microphone is closed again", streams("host"))


@part
def no_devices():
    """A computer with no microphone and no speakers."""
    for p in H["tones"]:
        p.kill()
    A = H["A"]
    sh("pkill -x pulseaudio", quiet=True)
    time.sleep(1)
    B = H["B"] = Win("visitor", H["B"].d, PULSE_SERVER="unix:/nowhere")
    check(B.connect(H["id"]), "connected")
    time.sleep(3)
    B.tool("call", wait=1)
    press_host("Answer")
    for i in range(6):
        B.shot(f"voice-no-devices-{i}")
        time.sleep(0.4)
    B.shot("voice-no-devices")
    A.shot("voice-no-devices-host")
    note("no sound server on either side: what is said", (text_of(B.shot("look"))[:400], B.p.text()[-300:], A.p.text()[-300:]))


if __name__ == "__main__":
    main()
