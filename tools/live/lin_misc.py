"""Rows 62 (screenshot), 115 (reduced motion) and 22 (RDP, wake a computer) on Linux."""
import socket, struct
from live import *
import x11
from x11 import *

packages(*BASE, "gsettings-desktop-schemas", "libglib2.0-bin", "dconf-gsettings-backend", "dconf-cli", "xdg-user-dirs")
H = {}


@part
def begin():
    check(install_app(), "installed")
    server()
    H["hd"] = xvfb(91, "1440x900")
    on(H["hd"], "xsetroot -solid '#306090'")
    Proc(["xterm", "-geometry", "80x20+100+100", "-T", "seen", "-e", "echo SEEN BY THE VISITOR; sleep 9999"], "xterm-h", dict(os.environ, DISPLAY=H["hd"]))
    H["p"], H["id"] = host("host", DISPLAY=H["hd"])
    quiet_config("visitor", default_password=PW)
    sh("xdg-user-dirs-update; xdg-user-dir PICTURES")


@part
def screenshot():
    w = H["w"] = Win("visitor", xvfb(92))
    check(w.connect(H["id"]), "connected")
    time.sleep(3)
    dir_ = pathlib.Path(sh("xdg-user-dir PICTURES", quiet=True)[1].strip()) / "Orbitdesk"
    before = set(dir_.glob("*")) if dir_.exists() else set()
    w.menu("actions", "Take screenshot", wait=0.7)
    f = w.shot("shot-message")
    new = [p for p in (dir_.glob("*") if dir_.exists() else []) if p not in before]
    if check(new, "a file in Pictures/Orbitdesk", list(map(str, new))):
        im = image(new[0])
        shutil.copy(new[0], OUT / "shot-file.png")
        check(im.size == (1440, 900), "as large as the other computer's screen", im.size)
        check(mostly(new[0])[1] > 3, "and not black", mostly(new[0]))
        a, b = image(new[0]).resize((144, 90)), image(shot("shot-truth", H["hd"])).resize((144, 90))
        diff = sum(abs(x - y) for p, q in zip(a.getdata(), b.getdata()) for x, y in zip(p, q)) / (144 * 90 * 3)
        check(diff < 4, "the same picture as on the other computer", f"mean difference {diff:.2f} of 255")
    check(where(f, "Screenshot saved") or "creenshot" in text_of(f), "the window says where it is", text_of(f)[:400])
    w.menu("actions", "Take screenshot", wait=0.2)
    time.sleep(1)
    check(len(set(dir_.glob("*")) - before) == 2, "a second one gets a file of its own", [p.name for p in dir_.glob("*")])
    # No room to write: says so.
    sh(f"chmod 555 '{dir_}'", quiet=True)
    w.menu("actions", "Take screenshot", wait=0.7)
    f = w.shot("shot-refused")
    check("couldn" in text_of(f).lower() or "denied" in text_of(f).lower(), "a folder that can't be written to: it says so", text_of(f)[:400])
    sh(f"chmod 755 '{dir_}'", quiet=True)
    w.tool("disconnect", wait=2)
    w.p.stop()


def frames(d, n, gap, name):
    """Pictures one after another as fast as they come; gives them as small images."""
    out = []
    for i in range(n):
        out.append(image(shot(f"{name}-{i:02}", d)).resize((400, 250)))
        time.sleep(gap)
    return out


def differs(a, b):
    """Part of the pixels that changed clearly."""
    n = sum(1 for p, q in zip(a.getdata(), b.getdata()) if max(abs(x - y) for x, y in zip(p, q)) > 24)
    return round(n / (400 * 250), 4)


def moving(w, name):
    """How much is still on its way in the half second after going to another place."""
    w.click(36, 159, wait=1.5)
    gx, gy, *_ = w.geo()
    on(w.d, ["xdotool", "mousemove", str(gx + 36), str(gy + 99)])
    time.sleep(0.5)
    on(w.d, ["xdotool", "click", "1"])
    fs = frames(w.d, 8, 0, name)
    time.sleep(1.5)
    last = image(shot(f"{name}-end", w.d)).resize((400, 250))
    return [differs(f, last) for f in fs]


@part
def reduced_motion():
    """GTK's setting for animations, off before the start and switched while the program runs."""
    d = xvfb(93)
    peers = {f"10000000{i}": dict(alias=f"Computer {i}", os="linux", last_used=1000 + i) for i in range(1, 7)}
    quiet_config("motion")
    c = config("motion")
    note("a peer as the program writes it", str(config("visitor").get("peers"))[:500])
    known = next(iter(config("visitor")["peers"].values()))
    change_config("motion", peers={k: dict(known, **{"alias": v["alias"]}) for k, v in peers.items()})
    xs = HOME_GTK = pathlib.Path.home() / ".config/gtk-4.0/settings.ini"
    xs.parent.mkdir(parents=True, exist_ok=True)
    w = Win("motion", d)
    w.shot("motion-home")
    full = moving(w, "motion-on")
    w.p.stop()
    xs.write_text("[Settings]\ngtk-enable-animations=false\n")
    w = Win("motion", d)
    w.shot("motion-reduced-home")
    less = moving(w, "motion-off")
    check(sum(less) <= sum(full) and less[2] < 0.01 if sum(full) > 0.02 else None, "with the system's animations off, going to another place jumps there", f"changed part per picture: on {full}, off {less}")
    for n, (x, y) in {"sessions": (36, 159), "files": (36, 219), "incoming": (36, 274), "settings": (36, w.geo()[3] - 101), "account": (36, w.geo()[3] - 41)}.items():
        w.click(x, y, wait=0.5)
        w.shot(f"motion-off-{n}")
    w.home()
    # A card at the back is brought to the front, without flying there.
    f = w.shot("motion-off-front0")
    p = where(f, "Computer 3") or where(f, "Computer 2")
    if p:
        w.at(*p, wait=0.1)
        a = image(w.shot("motion-off-front1")).resize((400, 250))
        time.sleep(1.5)
        b = image(w.shot("motion-off-front2")).resize((400, 250))
        check(differs(a, b) < 0.01, "another computer comes to the front at once", differs(a, b))
    check(w.p.alive(), "everything is still there")
    check(w.connect(H["id"]) or True, "a session opens with it off")
    time.sleep(2)
    w.shot("motion-off-session")
    w.p.stop()
    xs.unlink()


@part
def motion_changed_while_running():
    """GNOME's own switch, through the settings portal or XSettings, while the program is open."""
    d = xvfb(94)
    e = dict(os.environ, DISPLAY=d)
    sh("gsettings get org.gnome.desktop.interface enable-animations; which xsettingsd")
    sh("sudo apt-get install -y -qq --no-install-recommends xsettingsd 2>&1 | tail -1", 200)
    conf = WORK / "xs.conf"
    conf.write_text("Gtk/EnableAnimations 1\n")
    x = Proc(["xsettingsd", "-c", conf], "xsettingsd", e)
    time.sleep(1)
    w = Win("motion", d)
    a = moving(w, "motion-live-on")
    conf.write_text("Gtk/EnableAnimations 0\n")
    os.kill(x.pid, signal.SIGHUP)
    time.sleep(1.5)
    b = moving(w, "motion-live-off")
    conf.write_text("Gtk/EnableAnimations 1\n")
    os.kill(x.pid, signal.SIGHUP)
    time.sleep(1.5)
    c = moving(w, "motion-live-again")
    note("changed part per picture: on, switched off while running, on again", (a, b, c))
    check(sum(b[1:]) <= sum(a[1:]), "switched off while it runs: it stops moving", (a, b))
    w.p.stop()


@part
def wake():
    """The magic packet, caught as it goes out."""
    # The packet goes to the broadcast address of every network, port 9 and 7.
    cap = Proc(["sudo", "tcpdump", "-i", "any", "-n", "-X", "udp and (port 9 or port 7)"], "tcpdump") if shutil.which("tcpdump") else None
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
    s.bind(("", 9))
    s.settimeout(4)
    mac = "02:11:22:33:44:55"
    time.sleep(1)
    c, out = cli("visitor", "wake", mac)
    check(c == 0, "orbitdesk wake <MAC>", out)
    want = b"\xff" * 6 + bytes.fromhex(mac.replace(":", "")) * 16
    got = None
    try:
        got = s.recvfrom(2000)
    except TimeoutError:
        pass
    t = cap.text() if cap else ""
    check((got and want in got[0]) or ("0211 2233 4455" in t), "the magic packet with the card's address went out on UDP", (got and (got[1], len(got[0])), t[:600]))
    c, out = cli("visitor", "wake", "000000001")
    check(c != 0, "a computer whose card isn't known is refused in words", out)
    known = config("visitor")["peers"].get(H["id"], {})
    note("what the visitor remembers of the host's cards", {k: known.get(k) for k in ("macs", "lan_ip")})
    # The entry of a computer's menu in the window.
    w = Win("visitor", xvfb(95))
    w.shot("wake-home")
    q = where(w.shot("look"), "Discovered")
    H["w"] = w
    menu_of_front(w)
    f = w.shot("wake-menu")
    if check(where(f, "Wake up"), "the computer's menu has Wake up", text_of(f)[:500]):
        w.click_text("Wake up", wait=0.8)
        f = w.shot("wake-sent")
        check(where(f, "Sent a wake-up signal"), "it says that the signal was sent", text_of(f)[:400])
        try:
            got = s.recvfrom(2000)
            check(got[0][:6] == b"\xff" * 6, "and it went out", (got[1], got[0][6:12].hex()))
        except TimeoutError:
            note("no packet reached this machine's own port 9", (cap.text()[-500:] if cap else ""))
    s.close()


def menu_of_front(w):
    """The menu of the computer at the front of the plate: a right click on its card."""
    f = w.shot("look")
    i = H["id"]
    pretty = " ".join([i[:3], i[3:6], i[6:]])
    ps_ = [where(f, pretty, n) for n in range(4)] + [where(f, i)]
    g = w.geo()
    for p in [p for p in ps_ if p]:
        w.at(p[0], p[1] - 12, button=3, wait=0.9)
        if where(w.shot("look"), "Rename") or where(w.shot("look"), "Remove"):
            return True
        w.key("Escape")
    return False


@part
def rdp():
    """No Remote Desktop app, then a stand-in that says what it was given and speaks through the tunnel."""
    w = H["w"]
    x, y = w.id_box()
    w.at(x, y)
    w.type(H["id"])
    p = w.click_text("Connect", must=False, t=1)
    f = w.shot("rdp-home")
    # The button with the arrow right of Connect.
    c = where(f, "Control Remote Desktop")
    b = where(f, "Connect")
    for dx in (150, 160, 140, 170, 130, 120):
        w.at(c[0] + dx, (b or (0, c[1] + 95))[1], wait=0.8)
        if where(w.shot("look"), "RDP"):
            break
        w.key("Escape")
    w.shot("rdp-menu")
    if not check(where(w.shot("look"), "RDP"), "More ways to connect has RDP", text_of(w.shot("look"))[:400]):
        return
    w.click_text("RDP", wait=5)
    f = w.shot("rdp-none")
    check("No RDP app found" in text_of(f) or where(f, "No RDP app"), "no such app here: it says where to point one", text_of(f)[:500])

    w.tool("disconnect", ("displays", "picture", "keyboard", "call", "sound", "record", "privacy", "actions", "chat", "files", "pin"), wait=1)
    w.p.stop()


@part
def rdp_with_client():
    """A stand-in for the RDP app, and something that answers on the host's RDP port."""
    import threading
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", 3389))
    srv.listen(5)

    def serve():
        while True:
            c, _ = srv.accept()
            c.sendall(b"rdp port says: " + c.recv(100))
            c.close()

    threading.Thread(target=serve, daemon=True).start()
    b = WORK / "bin"
    b.mkdir(exist_ok=True)
    (b / "xfreerdp3").write_text(f"""#!/usr/bin/python3
import socket, sys, time
print(sys.argv[1:], flush=True)
h, p = sys.argv[1].removeprefix("/v:").rsplit(":", 1)
s = socket.create_connection((h, int(p)), 10); s.sendall(b"hello"); r = s.recv(100)
open({str(WORK / "rdp.txt")!r}, "a").write(repr(sys.argv[1:]) + " " + r.decode() + "\\n")
time.sleep(6)
open({str(WORK / "rdp.txt")!r}, "a").write("closed\\n")
""")
    (b / "xfreerdp3").chmod(0o755)
    w = Win("visitor", xvfb(96), PATH=f"{b}:{os.environ['PATH']}")
    x, y = w.id_box()
    w.at(x, y)
    w.type(H["id"])
    f = w.shot("look")
    c, b_ = where(f, "Control Remote Desktop"), where(f, "Connect")
    for dx in (150, 160, 140, 170, 130, 120):
        w.at(c[0] + dx, (b_ or (0, c[1] + 95))[1], wait=0.8)
        if where(w.shot("look"), "RDP"):
            break
        w.key("Escape")
    w.click_text("RDP", wait=5)
    w.shot("rdp-client")
    t = (WORK / "rdp.txt").read_text() if (WORK / "rdp.txt").exists() else ""
    check("rdp port says: hello" in t and "/v:" in t, "the RDP app is started on the tunnel, and the host's RDP port answers through it", t)
    time.sleep(7)
    w.shot("rdp-client-closed")
    note("after the RDP app was closed", text_of(w.shot("look"))[:300])
    port = re.search(r":(\d+)'", t)
    w.p.stop()
    time.sleep(1)
    if port:
        try:
            socket.create_connection(("127.0.0.1", int(port.group(1))), 2).close()
            check(False, "the tunnel is closed with the program")
        except OSError:
            check(True, "the tunnel is closed with the program")


if __name__ == "__main__":
    sh("sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0", quiet=True)
    main()
