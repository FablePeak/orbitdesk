"""Row 66 on Linux: "Lock the computer when the session ends", however it ends, on a real X desktop with a program that locks; counted by the system's own Lock signals and seen in the picture of the screen.
Then: what quits in time, two windows, a restart in between, privacy mode up to the lock, 0.1.2 on either side, and Lock with each kind of locker."""
import getpass, signal, threading
from live import *
from x11 import *

packages(*BASE, "libpam-systemd", "lightdm", "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-input-libinput", "xserver-xorg-legacy", "i3lock", "xss-lock", "libglib2.0-bin", "ffmpeg", "iproute2", "iptables")
H = {}
ME, UID = getpass.getuser(), os.getuid()
BUS = dict(XDG_RUNTIME_DIR=f"/run/user/{UID}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{UID}/bus")
AUTO = pathlib.Path.home() / ".config/openbox/autostart"
SIGNALS = WORK / "signals.txt"
OLD = WORK / "old"
RED = (128, 32, 32)
ONLY = [a[1:] for a in sys.argv[1:] if a.startswith("+")]
sys.argv = sys.argv[:1]


def wanted(n):
    return not ONLY or n in ONLY


def sign_in(locker):
    """This account on :0, signed in by lightdm itself, with this line in its desktop's start."""
    AUTO.parent.mkdir(parents=True, exist_ok=True)
    AUTO.write_text("xsetroot -solid '#306090'\n" + locker)
    sh("sudo systemctl restart lightdm; sleep 9", 40, quiet=True)
    for l in sh("loginctl list-sessions --no-legend", quiet=True)[1].splitlines():
        if ME in l and "seat0" in l:
            return l.split()[0]


def locked():
    return bool(sh("pgrep -x i3lock", quiet=True)[1].strip())


def unlock():
    sh("pkill -x i3lock", quiet=True)
    until(lambda: not locked(), 5, 0.1)
    time.sleep(0.5)


def signals():
    """How often the system was asked to lock this session."""
    return len([l for l in SIGNALS.read_text(errors="replace").splitlines() if re.search(r"Session\.Lock\b", l)]) if SIGNALS.exists() else 0


lines = lock_lines


def env(**kv):
    return dict(BUS, DISPLAY=":0", XDG_SESSION_ID=H["s"], ORBITDESK_TEST_NO_REBOOT="1", **kv)


def the_host(kind, name="host"):
    """This computer shared by the program's window or by the command."""
    if kind == "window":
        h = H["host"] = Win(name, ":0", **{k: v for k, v in env().items() if k != "DISPLAY"})
        H["id"] = until(lambda: config(name).get("last_id"), 30, 0.5)
        H["proc"] = h.p
    else:
        H["proc"], H["id"] = host(name, **env())
        H["host"] = None
    time.sleep(1)


def begin_session(tick=True, name="visitor", d=None):
    """The visitor's window with a session, and the line ticked or not."""
    w = Win(name, d or H["vd"])
    w.connect(H["id"])
    if tick is not None:
        set_tick(w, tick)
    return w


def set_tick(w, on_):
    n = len(H["proc"].text())
    said = re.findall(r"lock at the end (on|off)", H["proc"].text().split("connected (Control)")[-1])
    if said and said[-1] == ("on" if on_ else "off"):
        return True
    for _ in range(4):
        w.tool("keyboard")
        w.shot("ends-menu")
        if not w.click_text("when the session ends", wait=1.2, t=2, must=False):
            # The bar is folded: its handle brings it back.
            w.click(w.bar_middle(w.geo()[2]), 82, wait=1)
            continue
        said = re.findall(r"lock at the end (on|off)", H["proc"].text()[n:])
        w.key("Escape")
        if H.get("old_host") or said and said[-1] == ("on" if on_ else "off"):
            return True
    raise RuntimeError(f"the line can't be set to {on_}: {H['proc'].text()[n:][-300:]}")


def case(what, do, t=20, locks=1, line=True):
    """Ends the session in one way; the screen must be locked as often as said, and the log must have as many lines."""
    unlock()
    time.sleep(0.5)
    a, b, n, t0 = signals(), len(lines()), len(H["proc"].text()), time.time()
    do()
    if locks:
        got = until(locked, t, 0.2)
        took = round(time.time() - t0, 1)
        time.sleep(5)
    else:
        time.sleep(t)
        got, took = locked(), None
    f = shot("ends-" + re.sub(r"[^a-z0-9]+", "-", what.lower())[:60], ":0")
    red = sum(abs(x - y) for x, y in zip(mostly(f)[0], RED)) < 40
    times, more = signals() - a, lines()[b:]
    if not re.search(r"session from .* ended|going|stopp|Stopp", H["proc"].text()[n:]) and H["proc"].alive():
        check(False, f"{what}: the session ended at all", H["proc"].text()[n:][-300:])
    ok = (bool(got) and red and times == 1) if locks else (not got and not red and times == 0)
    check(ok, f"{what}: {'locked, once' if locks else 'not locked'}", (f"{took} s", f"asked {times} times", "the lock is in the picture" if red else "no lock in the picture", H["proc"].text()[n:][-400:]))
    if line:
        check(len(more) == (1 if locks else 0), f"{what}: the server's log has {'the line' if locks else 'no line'}", more)
    unlock()
    return ok


@part
def begin():
    check(install_app(), "installed")
    server()
    sh("sudo mkdir -p /etc/lightdm/lightdm.conf.d")
    (WORK / "auto.conf").write_text(f"[Seat:*]\nautologin-user={ME}\nautologin-user-timeout=0\nuser-session=openbox\nxserver-command=X -config dummy.conf -ac\n")
    sh(f"sudo cp {WORK}/auto.conf /etc/lightdm/lightdm.conf.d/50-auto.conf; sudo groupadd -f autologin; sudo gpasswd -a {ME} autologin; echo allowed_users=anybody | sudo tee /etc/X11/Xwrapper.config", quiet=True)
    xorg(50, wm=False)
    sh("sudo pkill Xorg; echo /usr/sbin/lightdm | sudo tee /etc/X11/default-display-manager", quiet=True)
    H["s"] = sign_in("xss-lock -- i3lock -n -c 802020 &\n")
    if not H["s"]:
        raise RuntimeError("nobody signed in on :0")
    f = open(SIGNALS, "w")
    H["listener"] = subprocess.Popen(["gdbus", "monitor", "--system", "--dest", "org.freedesktop.login1"], stdout=f, stderr=f)
    H["vd"] = xvfb(82, "1200x800")
    a = signals()
    sh(f"loginctl lock-session {H['s']}")
    check(until(locked, 5) and signals() - a == 1, "the check itself works: a lock is seen and counted", (locked(), signals() - a))
    unlock()
    # The released 0.1.2, as it came.
    import urllib.request
    OLD.mkdir(exist_ok=True)
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-linux-x86_64.tar.gz", OLD / "old.tar.gz")
    sh(f"tar -xzf {OLD}/old.tar.gz -C {OLD}; find {OLD} -type f | head")
    H["old"] = next(p for p in OLD.rglob("orbitdesk") if p.is_file() and os.access(p, os.X_OK))


@part
def ended_by_the_visitor():
    if not wanted("visitor"):
        return
    the_host("window")
    w = begin_session()
    case("Disconnect pressed", lambda: w.tool("disconnect", wait=1))
    w.connect(H["id"])
    n = len(H["proc"].text())
    note("the line stays ticked for the next session", re.findall(r"lock at the end (on|off)", H["proc"].text()))
    case("the visitor's window told to end (SIGTERM)", lambda: w.p.p.send_signal(signal.SIGTERM))
    w.p.kill()
    w = begin_session(None)
    case("the visitor's program killed", w.p.kill, 60)
    w = begin_session(None)
    set_tick(w, False)
    case("switched off again during the session", lambda: w.tool("disconnect", wait=1), 8, 0)
    w.connect(H["id"])
    case("never ticked in this session, visitor killed", w.p.kill, 15, 0)
    w = begin_session(True)
    w.p.p.send_signal(signal.SIGSTOP)
    case("the visitor's program hangs", lambda: None, 170)
    w.p.p.send_signal(signal.SIGCONT)
    time.sleep(8)
    f = w.shot("ends-hung-and-back")
    note("the visitor that hung and goes on", (text_of(f)[:200], w.p.text()[-300:]))
    unlock()
    w.p.kill()
    time.sleep(6)
    unlock()
    H["proc"].kill()


@part
def network_gone():
    """The visitor in a network of its own, whose cable is pulled: nobody tells the host."""
    if not wanted("network"):
        return
    the_host("window")
    port = SERVER.split(":")[-1]
    sh(f"sudo ip netns add far; sudo ip link add fa type veth peer name fb netns far; sudo ip addr add 10.77.0.1/24 dev fa; sudo ip link set fa up; sudo ip netns exec far sh -c 'ip addr add 10.77.0.2/24 dev fb; ip link set fb up; ip link set lo up'; "
       f"sudo sysctl -q -w net.ipv4.conf.fa.route_localnet=1; sudo iptables -t nat -A PREROUTING -i fa -p tcp --dport {port} -j DNAT --to 127.0.0.1:{port}; "
       # The host is told the address that the visitor uses.
       f"sudo iptables -t nat -A OUTPUT -d 10.77.0.1 -p tcp --dport {port} -j DNAT --to 127.0.0.1:{port}")
    quiet_config("far")
    e = env_of("far", DISPLAY=H["vd"], ORBITDESK_SERVER=f"ws://10.77.0.1:{port}")
    keep = " ".join(f"{k}='{v}'" for k, v in e.items() if k.startswith(("ORBITDESK", "RUST_LOG", "DISPLAY", "HOME", "PATH")))
    w = Win.__new__(Win)
    w.name, w.d = "far", H["vd"]
    w.p = Proc(["sudo", "ip", "netns", "exec", "far", "sudo", "-u", ME, "sh", "-c", f"{keep} exec {app()}"], "far")
    w.id = until(lambda: w.find("Orbitdesk"), 30)
    time.sleep(3)
    w.connect(H["id"])
    set_tick(w, True)
    case("the network between them gone", lambda: sh("sudo ip link set fa down"), 170)
    sh("sudo pkill -f 'netns exec far'; sudo ip netns pids far | xargs -r sudo kill -9; sudo ip netns del far", quiet=True)
    time.sleep(2)
    H["proc"].kill()


class Going:
    """Notes when a program is gone, whatever else is looked at meanwhile."""

    def __init__(self, p):
        self.p, self.t0, self.at = p, time.time(), None
        threading.Thread(target=self.watch, daemon=True).start()

    def watch(self):
        while self.p.p.poll() is None and time.time() - self.t0 < 200:
            time.sleep(0.05)
        self.at = time.time()

    def said(self, what, t=15):
        """The program ended by itself, in time, and without a crash."""
        until(lambda: self.at, max(0.1, t + 2 - (time.time() - self.t0)), 0.1)
        code, took = self.p.p.poll(), (self.at or time.time()) - self.t0
        check(code == 0 and took <= t and "panicked" not in self.p.text()[-3000:], f"{what}: it goes within {t} s, in order", (f"{took:.1f} s", f"code {code}", self.p.text()[-300:]))


class OldWin(Win):
    """The window of 0.1.2, which has its buttons elsewhere."""

    def tool(self, which, without=(), wait=0.8):
        have = [t for t in self.TOOLS if t not in without]
        # Its sessions have a window of their own.
        x, y, W, _ = self.geo(until(lambda: self.find("^Remote Desktop$"), 5))
        self.at(x + W / 2 + (have.index(which) - (len(have) - 1) / 2) * 38, y + 70, wait=wait)


def quit_by_menu():
    """What a panel does when Quit is chosen in the icon's menu."""
    e = dict(os.environ, **BUS)
    name = re.findall(r"org\.kde\.StatusNotifierItem-%d-\d+" % H["proc"].pid, sh("gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus --method org.freedesktop.DBus.ListNames", 10, e, True)[1])
    if not name:
        raise RuntimeError("no icon in the tray")
    lay = sh(["gdbus", "call", "--session", "--dest", name[0], "--object-path", "/MenuBar", "--method", "com.canonical.dbusmenu.GetLayout", "--", "0", "-1", "[]"], 10, e)[1]
    i = re.search(r"\((\d+), \{[^}]*'label': <'Quit'>", lay)
    return sh(["gdbus", "call", "--session", "--dest", name[0], "--object-path", "/MenuBar", "--method", "com.canonical.dbusmenu.Event", i.group(1), "clicked", "<0>", "0"], 20, e)


@part
def ended_at_the_host():
    if not wanted("host"):
        return
    the_host("window")
    h = H["host"]
    w = begin_session()

    def person_disconnects():
        h.front()
        h.click(36, 274, wait=1)
        h.shot("ends-incoming")
        h.click_text("Disconnect")
    case("disconnected by the person at the host", person_disconnects)
    time.sleep(1)
    w.p.kill()
    time.sleep(3)
    w = begin_session(True)
    h.front()
    h.click(36, 274, wait=1)
    f = h.shot("ends-permissions")
    n = len(w.p.text())
    for word in ("Keyboard & mouse", "Remote restart"):
        if where(f, word):
            h.click_text(word)
    h.shot("ends-permissions-taken")
    note("the words of the page", text_of(f)[:600])
    case("the permission to type and to act taken away", lambda: w.tool("disconnect", wait=1), 8, 0)
    w.p.kill()
    unlock()
    time.sleep(3)

    w = begin_session(True)
    g = Going(H["proc"])
    case("the host's program quit from its icon's menu", quit_by_menu)
    g.said("quit from the menu with a session that is to lock", 15)
    w.p.kill()
    the_host("window")
    w = begin_session(True)
    g = Going(H["proc"])
    case("the host's window told to end (SIGTERM)", lambda: H["proc"].p.send_signal(signal.SIGTERM))
    g.said("SIGTERM with a session that is to lock", 15)
    w.p.kill()
    the_host("window")
    w = begin_session(False)
    g = Going(H["proc"])
    case("the host told to end, the line not ticked", lambda: H["proc"].p.send_signal(signal.SIGTERM), 6, 0)
    g.said("SIGTERM with a session that isn't to lock", 7)
    w.p.kill()
    for what, sig in (("SIGTERM", signal.SIGTERM), ("Ctrl+C", signal.SIGINT)):
        for kind in ("window", "command"):
            the_host(kind)
            g = Going(H["proc"])
            H["proc"].p.send_signal(sig)
            g.said(f"{what} to the host's {kind} without any session", 5)
    the_host("window")
    g = Going(H["proc"])
    quit_by_menu()
    g.said("quit from the menu without any session", 5)
    for what, sig in (("SIGTERM", signal.SIGTERM), ("Ctrl+C", signal.SIGINT)):
        the_host("command")
        w = begin_session(True)
        g = Going(H["proc"])
        case(f"the command orbitdesk host ended by {what}", lambda: H["proc"].p.send_signal(sig))
        g.said(f"{what} to the command with a session that is to lock", 15)
        w.p.kill()


@part
def the_service_stopped():
    """The system's service, which has no session of its own to lock: it asks for the one in front."""
    if not wanted("service"):
        return
    cfg = pathlib.Path.home() / ".config/orbitdesk"
    e = dict(os.environ, **BUS)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    own = lambda *a: sh([app(), *a], 60, e)
    own("set-password", PW)
    c = json.loads((cfg / "config.json").read_text())
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
    (cfg / "config.json").write_text(json.dumps(c))
    log = lambda: sh("sudo journalctl -u orbitdesk -o cat --no-pager", quiet=True)[1]

    class Journal:
        pid = 0

        def text(self):
            return re.sub(r"\x1b\[[0-9;]*m", "", log())
    for system in (True, False):
        what = "the system's service" if system else "the user's service"
        if system:
            c, out = sh(["sudo", app(), "service", "install", "--system", "--user", ME], 60)
            sh("sudo sed -i '/\\[Service\\]/a Environment=ORBITDESK_TEST_NO_REBOOT=1' /etc/systemd/system/orbitdesk.service; sudo systemctl daemon-reload; sudo systemctl restart orbitdesk", quiet=True)
        else:
            sh(["systemctl", "--user", "set-environment", "DISPLAY=:0"], 20, e)
            c, out = own("service", "install")
        if not check(c == 0, f"{what} installed", out):
            continue
        H["proc"] = Journal()
        if not system:
            H["proc"].text = lambda: re.sub(r"\x1b\[[0-9;]*m", "", sh("journalctl --user -u orbitdesk -o cat --no-pager", 20, e, True)[1])
        H["id"] = until(lambda: json.loads((cfg / "config.json").read_text()).get("last_id"), 30, 1)
        time.sleep(4)
        w = begin_session(True)
        stop = "sudo systemctl stop orbitdesk" if system else "systemctl --user stop orbitdesk"
        t0, took = time.time(), []

        def do():
            sh(stop, 120, e)
            took.append(time.time() - t0)
        case(f"{what} stopped", do)
        check(took and took[0] < 20, f"{what}: stopping takes no longer than it says", took)
        w.p.kill()
        sh((["sudo", app()] if system else [app()]) + ["service", "uninstall"] + (["--system"] if system else []), 60, e)


@part
def two_windows_of_one_visitor():
    """One visitor with two sessions to this computer: only the last one that ends locks."""
    if not wanted("two"):
        return
    the_host("command")
    w = begin_session(True)
    # The same copy's identity in a second program: its command line.
    second = visitor("visitor", H["id"], "--wait", "25", log="second")
    check(second.wait_for("connected;", 20), "a second session of the same visitor", second.text()[-300:])
    time.sleep(1)
    case("the window with the line closed while the other session goes on", lambda: w.tool("disconnect", wait=1), 6, 0)
    case("the other one ends too", lambda: second.done(40), 30)
    w.p.kill()
    # A session of somebody else doesn't keep it open.
    w = begin_session(None)
    set_tick(w, True) if "lock at the end on" not in H["proc"].text()[-1500:] else None
    other = visitor("v", H["id"], "--wait", "40", log="other")
    other.wait_for("connected;", 20)
    case("closed while somebody else is connected", lambda: w.tool("disconnect", wait=1))
    other.kill()
    w.p.kill()
    H["proc"].stop()


@part
def a_restart_in_between():
    """Restart asked by the visitor: the host goes and comes back. No lock in between, and the wish holds for the session after it."""
    if not wanted("restart"):
        return
    the_host("window")
    w = begin_session(True)
    a, b = signals(), len(lines())
    w.menu("actions", "Restart remote device")
    time.sleep(1)
    f = w.shot("ends-restart-question")
    ws = [x for x in words(f) if x[0].strip() == "Restart"]
    x = max(ws, key=lambda x: x[2])
    w.at(x[1] + x[3] // 2, x[2] + x[4] // 2, wait=1)
    until(lambda: "restarting this computer" in H["proc"].text() or "asks: restart" in H["proc"].text(), 10)
    note("the host's words", H["proc"].text()[-400:])
    time.sleep(2)
    # The system ends every program, this one with SIGTERM first.
    H["proc"].p.send_signal(signal.SIGTERM)
    H["proc"].done(15)
    time.sleep(12)
    check(signals() == a and not locked(), "the computer goes down for the restart: no lock", (signals() - a, lines()[b:]))
    n = len(w.p.text())
    the_host("window")
    back = until(lambda: "lock at the end on" in H["proc"].text(), 90, 0.5)
    check(back, "it is back: the session comes again by itself and brings the wish", (H["proc"].text()[-400:], text_of(w.shot("ends-after-restart"))[:200]))
    check(signals() == a and not locked(), "still no lock", signals() - a)
    case("and that session ends", lambda: w.tool("disconnect", wait=1))
    w.p.kill()
    H["proc"].kill()


@part
def black_until_it_is_locked():
    """Privacy mode and the lock at the end: the desktop isn't shown between the black and the lock. Thirty pictures a second."""
    if not wanted("privacy"):
        return
    the_host("window")
    for what, end in (("Disconnect", lambda w: w.tool("disconnect", wait=1)), ("the visitor killed", lambda w: w.p.kill()), ("the host told to end", lambda w: H["proc"].p.send_signal(signal.SIGTERM))):
        w = begin_session(None)
        if "lock at the end on" not in H["proc"].text()[-1200:]:
            set_tick(w, True)
        n = len(H["proc"].text())
        w.tool("privacy", wait=3)
        f = shot("ends-black-" + what.split()[-1], ":0")
        if not check(sum(mostly(f)[0]) < 8, f"{what}: black before", mostly(f)):
            w.shot("ends-no-black")
            w.p.kill()
            continue
        v = OUT / f"ends-{re.sub(r'[^a-z]+', '-', what.lower())}.mkv"
        rec = Proc(["ffmpeg", "-y", "-f", "x11grab", "-framerate", "30", "-video_size", "1920x1080", "-draw_mouse", "0", "-i", ":0", "-vf", "scale=96:54:flags=area", "-t", "20", "-c:v", "ffv1", str(v)], "rec")
        time.sleep(1.5)
        end(w)
        until(locked, 20, 0.1)
        time.sleep(3)
        rec.done(40)
        raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(v), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE).stdout
        size, kinds = 96 * 54 * 3, []
        for i in range(0, len(raw) - size + 1, size):
            fr = raw[i:i + size]
            px = [(fr[j], fr[j + 1], fr[j + 2]) for j in range(0, size, 30)]
            black = sum(sum(p) < 30 for p in px) / len(px)
            red = sum(abs(p[0] - 128) < 30 and p[1] < 70 and p[2] < 70 for p in px) / len(px)
            kinds.append("black" if black > 0.8 else "lock" if red > 0.8 else "open")
        runs = [(k, len(list(g))) for k, g in __import__("itertools").groupby(kinds)]
        check(kinds and "lock" in kinds and "open" not in kinds, f"{what}: from black to the lock, the desktop never shown", runs)
        unlock()
        if not H["proc"].alive():
            the_host("window")
        w.p.kill()
    H["proc"].kill()


@part
def with_012():
    """0.1.2 on either side: as it was there, and the session stays."""
    if not wanted("old"):
        return
    new = os.environ["LIVE_APP"]

    def use(p):
        import live
        live.APP = str(p)
    # A 0.1.2 host and today's visitor.
    use(H["old"])
    H["old_host"] = True
    the_host("command", "host-old")
    note("the host", sh([str(H["old"]), "--version"], 20, quiet=True)[1].strip()[:100])
    use(new)
    w = begin_session(True)
    time.sleep(8)
    w.tool("keyboard")
    w.shot("ends-old-host-ticked")
    w.key("Escape")
    check("ended" not in H["proc"].text()[-600:] and w.p.alive(), "a 0.1.2 host: the session stays up with the line ticked", H["proc"].text()[-400:])
    case("a 0.1.2 host, Disconnect pressed", lambda: w.tool("disconnect", wait=1), line=False)
    w.connect(H["id"])
    case("a 0.1.2 host, the visitor killed (as in 0.1.2)", w.p.kill, 15, 0, line=False)
    H["proc"].stop()
    H["old_host"] = False
    # Today's host and a 0.1.2 visitor.
    the_host("window")
    use(H["old"])
    w = OldWin("old-visitor", H["vd"])
    w.connect(H["id"])
    w.tool("keyboard")
    w.shot("ends-old-visitor-menu")
    # The words run past what the reader of words takes for one line: by its place under the button.
    x, y, W, _ = w.geo(until(lambda: w.find("^Remote Desktop$"), 5))
    w.at(x + W / 2 - 133 + 190, y + 314, wait=1)
    w.key("Escape")
    w.shot("ends-old-visitor-ticked")
    time.sleep(8)
    check("ended" not in H["proc"].text()[-600:] and w.p.alive(), "a 0.1.2 visitor: the session stays up with the line ticked", H["proc"].text()[-400:])
    case("a 0.1.2 visitor, Disconnect pressed", lambda: w.tool("disconnect", wait=1))
    w.connect(H["id"])
    case("a 0.1.2 visitor killed (as in 0.1.2)", w.p.kill, 15, 0)
    use(new)
    H["proc"].kill()


@part
def each_kind_of_locker():
    """Lock itself: with a locker that says so, with one that doesn't, and with none."""
    if not wanted("locker"):
        return
    silent = WORK / "silent-locker.sh"
    silent.write_text("#!/bin/sh\n# Locks when asked, and doesn't tell the system that it did, as several do.\ngdbus monitor --system --dest org.freedesktop.login1 | grep --line-buffered 'Session.Lock ' | while read l; do i3lock -c 802020; done\n")
    silent.chmod(0o755)
    for what, line, locks in (("a locker that says so", "xss-lock -- i3lock -n -c 802020 &\n", True), ("a locker that doesn't say so", f"{silent} &\n", True), ("no locker", "", False)):
        unlock()
        sh(f"pkill -f {silent}", quiet=True)
        H["s"] = sign_in(line)
        p, i = host(f"host-{what.split()[-1]}-{len(what)}", **env())
        v = visitor("v", i, "--action", "lock", "--wait", "14", log=f"v-{re.sub(r'[^a-z]+', '-', what)}")
        v.done(50)
        said = [l for l in v.text().splitlines() if "LockScreen" in l]
        hint = sh(f"loginctl show-session {H['s']} -p LockedHint --value", quiet=True)[1].strip()
        f = shot("ends-locker-" + re.sub(r"[^a-z]+", "-", what), ":0")
        red = sum(abs(x - y) for x, y in zip(mostly(f)[0], RED)) < 40
        check(red == locks, f"{what}: the screen is {'locked' if locks else 'not locked'}", (locked(), hint))
        if what.endswith("says so") or "that says" in what:
            check(any("done" in l for l in said), f"{what}: Lock says done", said)
        else:
            check(said and not any("done" in l for l in said) and any("doesn't say whether" in l for l in said), f"{what}: Lock says that it was asked, not that it is locked", said)
        # The same in the window: the words a person reads.
        unlock()
        H["proc"], H["id"] = p, i
        w = Win("visitor", H["vd"])
        w.connect(i)
        for menu in ("keyboard", "actions"):
            w.tool(menu)
            g = w.shot("ends-actions")
            if where(g, "Insert Lock"):
                break
            w.key("Escape")
        if where(g, "Insert Lock"):
            w.click_text("Insert Lock", wait=0.2)
            hit = None
            for k in range(14):
                g = w.shot(f"ends-said-{what.split()[-1]}-{len(what)}-{k}")
                if says_dark(g, "asked to lock"):
                    hit = g
                    break
                time.sleep(0.6)
            check(bool(hit) == (not what.startswith("a locker that says")), f"{what}: the window {'says that it was asked to lock but not whether it did' if not what.startswith('a locker that says') else 'complains of nothing'}", text_of(g)[:300])
        else:
            check(False, "Lock is in the menu of actions", text_of(g)[:400])
        w.p.kill()
        p.stop()
    unlock()


if __name__ == "__main__":
    main()
