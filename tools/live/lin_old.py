"""What the release notes call fixed: was it so in the released 0.1.2? Everything here is a 0.1.2 computer that is controlled, and only noted, so nothing fails."""
import socket
import lin_voice as V
import live
from live import *
import x11
from x11 import *

live.PARTS.clear()
H = {}


@part
def begin():
    os.environ["LIVE_HOST_012"] = "1"
    check(install_app(), "installed")
    server()
    note("the released one says of itself", sh([old_program(), "--version"], 20, quiet=True)[1][:100])
    H["d"] = xvfb(81)
    H["new"] = app()


@part
def sound_with_gaps():
    """A tone at the host, as it is played at the visitor: 0.1.2 and this version at the host."""
    check(V.sound_server("host") and V.sound_server("vis"), "each side has sound of its own")
    V.tone("host", 440).stop()
    ps = {s: f"unix:{WORK}/pulse-{s}/native" for s in ("host", "vis")}
    for which in ("0.1.2", "this version"):
        os.environ["LIVE_HOST_012"] = "1" if which == "0.1.2" else ""
        live.APP = H["new"]
        p, i = host(f"host-{which}", DISPLAY=H["d"], PULSE_SERVER=ps["host"])
        play = Proc(["pacat", "-d", "spk", "--format=s16le", "--rate=48000", "--channels=1", "--raw", WORK / "tone440.raw"], "tone-spk", dict(os.environ, PULSE_SERVER=ps["host"]))
        live.APP = old_program() if which == "0.1.2" else H["new"]
        v = visitor("v", i, "--wait", "16", log=f"v-sound-{which}", PULSE_SERVER=ps["vis"])
        v.wait_for("connected;", 15)
        time.sleep(7)
        note(f"{which} at the host: its sound at the visitor", V.steady(("vis", "spk.monitor"), 440))
        v.kill()
        play.stop()
        p.stop()
    live.APP = H["new"]


@part
def sound_system_that_says_nothing():
    """A sound server that takes the connection and never answers: how long until the first picture."""
    path = WORK / "mute.sock"
    s = socket.socket(socket.AF_UNIX)
    s.bind(str(path))
    s.listen(8)
    kept = []
    threading.Thread(target=lambda: [kept.append(s.accept()) for _ in range(50)], daemon=True).start()
    for which in ("0.1.2", "this version"):
        os.environ["LIVE_HOST_012"] = "1" if which == "0.1.2" else ""
        p, i = host(f"host-mute-{which}", DISPLAY=H["d"], PULSE_SERVER=f"unix:{path}")
        f = OUT / f"old-mute-{which}.png"
        v = visitor("v", i, "--wait", "1", "--snapshot", f, log=f"v-mute-{which}")
        v.wait_for("connected;", 30)
        t0 = time.time()
        got = v.wait_for(r"frame 1", 40)
        note(f"{which} at the host, its sound system doesn't answer: seconds from connected to the first picture", (round(time.time() - t0, 1), bool(got), v.text()[-300:]))
        v.kill()
        p.stop()
    os.environ["LIVE_HOST_012"] = "1"


@part
def the_visitor_hangs():
    """Disconnect in 0.1.2's own window while the visitor's program stands still."""
    quiet_config("host-win")
    live.APP = old_program()
    w = Win("host-win", H["d"])
    i = until(lambda: config("host-win").get("last_id"), 20)
    live.APP = H["new"]
    time.sleep(3)
    w.shot("old-window")
    (WORK / "big.bin").write_bytes(os.urandom(64 << 20) * 8)
    (WORK / "got").mkdir()
    for hangs, what in ((False, ""), (True, ""), (False, "file"), (True, "file")):
        Proc(["xterm", "-e", "while :; do head -c 3000 /dev/urandom | base64; done"], "busy", dict(os.environ, DISPLAY=H["d"]))
        v = visitor("v", i, "--wait", "90", *(["--get", WORK / "big.bin", "--into", WORK / "got"] if what else []), log=f"v-hangs-{hangs}{what}")
        v.wait_for("connected;", 20)
        time.sleep(0.4 if what else 3)
        if hangs:
            os.kill(v.pid, signal.SIGSTOP)
            time.sleep(6)
        c = w.find("Connection")
        if c:
            on(H["d"], ["xdotool", "windowactivate", "--sync", c])
        f = w.shot(f"old-connection-{hangs}{what}")
        part = [(x.name, x.stat().st_size) for x in (WORK / "got").iterdir()]
        n, t0 = len(w.p.text()), time.time()
        # White words on red aren't read: the button is the red field low in the window for connections.
        ok = False
        from PIL import Image
        im = Image.open(f).convert("RGB")
        px = im.load()
        red = [(x, y) for y in range(0, im.height, 3) for x in range(0, im.width, 3) if px[x, y][0] > 150 and px[x, y][1] < 60 and px[x, y][2] < 60]
        if red:
            x, y = (sum(p[i] for p in red) // len(red) for i in (0, 1))
            ok = (x, y)
            w.at(x, y)
        end = until(lambda: re.search(r"session from .* ended", w.p.text()[n:]), 60, 0.1)
        took = round(time.time() - t0, 1)
        w.shot(f"old-disconnected-{hangs}{what}")
        note(f"0.1.2, Disconnect in its window, the visitor {'stands still' if hangs else 'is well'}{', a large file on its way' if what else ''}: seconds until the session has ended", (took if end else f"not in {took}", "pressed" if ok else "the button wasn't found", part, v.text()[-200:]))
        shutil.rmtree(WORK / "got")
        (WORK / "got").mkdir()
        if hangs:
            os.kill(v.pid, signal.SIGCONT)
        v.kill()
        sh("pkill xterm", quiet=True)
        time.sleep(3)
    w.p.kill()


@part
def its_window_is_closed():
    """A 0.1.2 visitor that is to lock at the end: its window is closed, the program is told to end. What is the host asked?"""
    p, i = host("host-l", DISPLAY=H["d"], ORBITDESK_TEST_NO_REBOOT="1")
    for how in ("window closed", "told to end"):
        name = "old-v-" + how.split()[0]
        quiet_config(name, default_password=PW)
        c = config(name)
        c["peers"] = {i: {"view": {"lock_after": True}}}
        (WORK / name / "config.json").write_text(json.dumps(c))
        live.APP = old_program()
        vd = xvfb(91 if how == "told to end" else 92)
        w = Win(name, vd)
        live.APP, v = H["new"], w.p
        time.sleep(3)
        ok = w.connect(i)
        time.sleep(4)
        w.shot(f"{name}-session")
        n = len(p.text())
        if how == "told to end":
            v.p.terminate()
        else:
            # As a person does: both of its windows, one after the other.
            for t in ("^Remote Desktop$", "Orbitdesk"):
                h = w.find(t)
                if h:
                    on(vd, ["xdotool", "windowactivate", "--sync", h])
                    on(vd, "xdotool key alt+F4")
                    time.sleep(1.5)
        until(lambda: "ended" in p.text()[n:], 20)
        note(f"a 0.1.2 visitor, {how}: connected, asked the host to lock, the program is gone", (bool(ok), "lock" in p.text()[n:].lower(), v.p.poll() is not None, p.text()[n:][-300:]))
        v.kill()
    p.stop()


@part
def its_package_is_removed():
    """Last: it takes the program away. 0.1.2's own .deb, its service on, then apt-get remove."""
    import urllib.request
    deb = WORK / "old.deb"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk_0.1.2_amd64.deb", deb)
    me = sh("id -un", quiet=True)[1].strip()
    sh("sudo apt-get remove -y -qq orbitdesk 2>&1 | tail -1")
    sh(f"sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq {deb} 2>&1 | tail -2; dpkg-query -W orbitdesk; cp /usr/bin/orbitdesk {WORK}/keep")
    sh(f"sudo env ORBITDESK_SERVER=ws://{SERVER} orbitdesk service install --system --user {me}; sleep 4; systemctl is-active orbitdesk")
    before = sh("systemctl is-active orbitdesk; systemctl is-enabled orbitdesk; pgrep -ax orbitdesk", quiet=True)[1]
    sh("sudo apt-get remove -y -qq orbitdesk 2>&1 | tail -3; sleep 5")
    after = sh("systemctl is-active orbitdesk; systemctl is-enabled orbitdesk; pgrep -ax orbitdesk; ls /etc/systemd/system/orbitdesk.service", quiet=True)[1]
    note("0.1.2's .deb with its service on: before and after apt-get remove", (before.split("\n"), after.split("\n")))


if __name__ == "__main__":
    main()
