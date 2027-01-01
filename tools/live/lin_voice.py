"""Row 64: voice calls, with a sound server whose devices are empty pipes, and a tone to listen for."""
import array, math
from live import *
import x11
from x11 import *

packages(*BASE, "pulseaudio", "pulseaudio-utils")
H = {}


def pa(cmd, **kw):
    return sh(cmd, 20, quiet=kw.get("quiet", True))


def level(source, hz, secs=2.0):
    """How loud a tone of `hz` is on a source, and everything together (0 to 1)."""
    f = WORK / "heard.raw"
    sh(f"timeout {secs + 0.5} parec -d {source} --format=s16le --rate=48000 --channels=1 --raw > {f}", quiet=True)
    a = array.array("h", f.read_bytes()[: int(secs * 48000) * 2 // 2 * 2])
    if len(a) < 4800:
        return 0.0, 0.0
    n = len(a)
    w = 2 * math.pi * hz / 48000
    re_, im = sum(v * math.cos(w * i) for i, v in enumerate(a)), sum(v * math.sin(w * i) for i, v in enumerate(a))
    return round(2 * math.hypot(re_, im) / n / 32768, 4), round(math.sqrt(sum(v * v for v in a) / n) / 32768, 4)


def tone(sink, hz):
    """A tone that goes on until it is stopped."""
    f = WORK / f"tone{hz}.raw"
    if not f.exists():
        a = array.array("h", (int(9000 * math.sin(2 * math.pi * hz * i / 48000)) for i in range(48000 * 4)))
        f.write_bytes(a.tobytes() * 60)
    return Proc(["pacat", "-d", sink, "--format=s16le", "--rate=48000", "--channels=1", "--raw", f], f"tone-{sink}")


@part
def begin():
    check(install_app(), "installed")
    server()
    pa("pulseaudio --start --exit-idle-time=-1", quiet=False)
    for s in ("hostmic", "hostspk", "vismic", "visspk"):
        pa(f"pactl load-module module-null-sink sink_name={s} sink_properties=device.description={s}", quiet=False)
    for s in ("host", "vis"):
        pa(f"pactl load-module module-remap-source master={s}mic.monitor source_name={s}in source_properties=device.description={s}in", quiet=False)
    pa("pactl list short sinks; pactl list short sources", quiet=False)
    da, db = xvfb(71), xvfb(72)
    # Each window takes the devices that are the default when a call starts.
    H["A"] = Win("host", da)
    until(lambda: config("host").get("last_id"), 20)
    H["id"] = config("host")["last_id"]
    quiet_config("visitor", default_password=PW)
    H["B"] = Win("visitor", db)
    check(H["B"].connect(H["id"]), "connected", H["B"].p.text()[-300:])
    time.sleep(3)
    H["tones"] = [tone("hostmic", 440), tone("vismic", 1000)]
    time.sleep(1)
    note("what the microphones hear", (level("hostin", 440), level("visin", 1000)))


def use(side):
    """Both programs use the system's default devices: on one machine they are moved apart by hand."""
    pa(f"pactl set-default-sink {side}spk; pactl set-default-source {side}in")


def apart():
    """Each program's own streams on its own devices, as on two computers."""
    out = pa("pactl list sink-inputs")[1]
    for block in out.split("Sink Input #")[1:]:
        n = block.split()[0]
        pid = re.search(r'application.process.id = "(\d+)"', block)
        for w, s in ((H["A"], "host"), (H["B"], "vis")):
            if pid and int(pid.group(1)) == w.p.pid:
                pa(f"pactl move-sink-input {n} {s}spk")
    out = pa("pactl list source-outputs")[1]
    for block in out.split("Source Output #")[1:]:
        n = block.split()[0]
        pid = re.search(r'application.process.id = "(\d+)"', block)
        for w, s in ((H["A"], "host"), (H["B"], "vis")):
            if pid and int(pid.group(1)) == w.p.pid:
                pa(f"pactl move-source-output {n} {s}in")
    time.sleep(1)
    pa("pactl list short sink-inputs; pactl list short source-outputs", quiet=False)


def streams():
    return pa("pactl list short sink-inputs | grep -v pacat | wc -l; pactl list short source-outputs | wc -l")[1].split()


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
    use("vis")
    B.tool("call", wait=1)
    B.shot("voice-calling")
    check(B.sees("Calling", 4), "the visitor sees that it is calling")
    connection()
    check(A.sees("Wants a voice call", 5), "the person at the host is asked")
    A.shot("voice-asked")
    m = level("visspk.monitor", 440)
    check(m[0] < 0.003, "nothing of the host's microphone is heard before they answer", m)
    check(press_host("Decline"), "declined")
    check(B.sees("Voice call ended", 5) or not B.sees("Calling", 1), "the visitor is told", text_of(B.shot("voice-declined"))[:300])
    m = level("visspk.monitor", 440)
    check(m[0] < 0.003, "and nothing is heard", m)


@part
def both_ways():
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    apart()
    A.shot("voice-on-host")
    B.shot("voice-on-visitor")
    a, b = level("visspk.monitor", 440), level("hostspk.monitor", 1000)
    check(a[0] > 0.05, "the host's tone (440 Hz) comes out at the visitor", a)
    check(b[0] > 0.05, "the visitor's tone (1000 Hz) comes out at the host", b)
    x, y = level("visspk.monitor", 1000), level("hostspk.monitor", 440)
    check(x[0] < 0.02 and y[0] < 0.02, "nobody hears themselves", (x, y))
    press_host("Hang up")
    time.sleep(1.5)
    a, b = level("visspk.monitor", 440), level("hostspk.monitor", 1000)
    check(a[0] < 0.003 and b[0] < 0.003, "the host hangs up: silence on both sides", (a, b))
    check(B.sees("Voice call ended", 3) or not B.sees("End voice call", 1), "and the visitor sees it")
    note("streams left open after the call", streams())


@part
def visitor_hangs_up():
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    apart()
    a = level("visspk.monitor", 440)
    check(a[0] > 0.05, "a second call works", a)
    B.tool("call", wait=1.5)
    a, b = level("visspk.monitor", 440), level("hostspk.monitor", 1000)
    check(a[0] < 0.003 and b[0] < 0.003, "the visitor hangs up: silence on both sides", (a, b))
    connection()
    check(not A.sees("Hang up", 1.5), "the host's window no longer has the call")


@part
def calls_back_before_answer():
    """The visitor gives up before anyone answers."""
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    connection()
    A.sees("Wants a voice call", 5)
    B.tool("call", wait=1.5)
    connection()
    check(not A.sees("Wants a voice call", 1.5), "the visitor gives up: the question at the host goes away", text_of(A.shot("voice-gave-up"))[:200])


@part
def switched_off_midway():
    """The host's person takes sound away during a call."""
    A, B = H["A"], H["B"]
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    apart()
    connection()
    p = A.click_text("Hear sound", must=False, t=2) or A.click_text("Audio", must=False, t=2) or A.click_text("Sound", must=False, t=2)
    if not p:
        # The switch of sound in the connection window's grid: second of the first row.
        w = connection()
        gx, gy, *_ = A.geo(w)
        A.at(gx + 224, gy + 207)
    A.shot("voice-off-midway")
    time.sleep(1.5)
    a, b = level("visspk.monitor", 440), level("hostspk.monitor", 1000)
    check(a[0] < 0.003 and b[0] < 0.003, "sound switched off at the host: the call ends, silence on both sides", (a, b))
    B.shot("voice-off-midway-visitor")
    say(A.p.text()[-800:])


@part
def end_of_session():
    A, B = H["A"], H["B"]
    B.tool("disconnect", wait=2)
    check(B.connect(H["id"]), "connected again")
    time.sleep(3)
    B.tool("call", wait=1)
    check(press_host("Answer"), "answered")
    time.sleep(2)
    apart()
    check(level("visspk.monitor", 440)[0] > 0.05, "a call in the new session")
    B.p.kill()
    time.sleep(20)
    out = pa("pactl list source-outputs")[1]
    check(f'"{A.p.pid}"' not in out, "the visitor's program killed: the host's microphone is closed again", out[:500])


@part
def no_devices():
    """A computer with no microphone and no speakers."""
    for p in H["tones"]:
        p.kill()
    A = H["A"]
    change = lambda: pa("pulseaudio --kill")
    change()
    time.sleep(1)
    B = H["B"] = Win("visitor", H["B"].d, PULSE_SERVER="unix:/nowhere")
    check(B.connect(H["id"]), "connected")
    time.sleep(3)
    B.tool("call", wait=1)
    press_host("Answer")
    time.sleep(3)
    B.shot("voice-no-devices")
    A.shot("voice-no-devices-host")
    note("no sound server on either side: what is said", (text_of(B.shot("look"))[:400], B.p.text()[-300:], A.p.text()[-300:]))


if __name__ == "__main__":
    main()
