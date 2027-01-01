"""What the owner of a computer and its organization forbid, asked for by a visitor anyway. Each is first seen to work when it is allowed, so that a refusal means something; what counts is the effect at the host, not the answer. Then the proxy, and being found on the local network."""
import http.cookiejar, socket, socketserver, struct, threading, urllib.parse, urllib.request
from live import *
import x11
from x11 import *

packages(*BASE, "ffmpeg")
H = {}
N = [0]


def fresh(word):
    N[0] += 1
    return f"{word}-{N[0]}"


@part
def begin():
    check(install_app(), "installed")
    server()
    sh("sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends v4l2loopback-dkms 2>&1 | tail -1; sudo modprobe v4l2loopback exclusive_caps=1 card_label=made-up; sudo udevadm settle; sleep 2; sudo chmod 666 /dev/video*; ls -l /dev/video*", 400)
    Proc(["ffmpeg", "-re", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30", "-pix_fmt", "yuyv422", "-f", "v4l2", "/dev/video0"], "camera")
    H["d"] = xvfb(91)
    on(H["d"], "xsetroot -solid '#30a060'")
    (WORK / "typed.txt").write_text("")
    Proc(["xterm", "-geometry", "90x20+200+200", "-T", "target", "-e", f"stty -echo -icanon; cat > {WORK}/typed.txt"], "target", dict(os.environ, DISPLAY=H["d"]))
    time.sleep(1.5)
    b = WORK / "stubs"
    b.mkdir(exist_ok=True)
    for n in ("systemctl", "loginctl", "xdg-screensaver"):
        (b / n).write_text(f"#!/bin/sh\necho {n} \"$@\" >> {WORK}/asked.txt\n")
        (b / n).chmod(0o755)
    (WORK / "asked.txt").write_text("")
    (WORK / "give.txt").write_text("from the host")
    H["env"] = dict(DISPLAY=H["d"], PATH=f"{b}:{os.environ['PATH']}", ORBITDESK_TEST_NO_REBOOT="")
    H["p"], H["id"] = host("host", **H["env"])
    quiet_config("v")


def again(**kv):
    """The host with other settings."""
    H["p"].stop()
    change_config("host", **kv)
    H["p"], H["id"] = host("host", **H["env"])


def focus():
    w = on(H["d"], ["xdotool", "search", "--name", "^target$"])[1].split()
    if w:
        on(H["d"], ["xdotool", "windowactivate", "--sync", w[-1]])


def dark(f):
    im = image(f).convert("L").resize((80, 50))
    px = list(im.getdata())
    return sum(p < 25 for p in px) / len(px) > 0.95


def typed():
    w = fresh("keys")
    focus()
    v = visitor("v", H["id"], "--type", w + ".", "--wait", "2", log="v-type")
    ok = until(lambda: w in (WORK / "typed.txt").read_text(errors="replace"), 12)
    v.done(20)
    return bool(ok), v


def clipboard():
    w = fresh("clip")
    on(H["d"], f"echo -n before | timeout 2 xclip -i -selection clipboard")
    v = visitor("v", H["id"], "--clip", w, "--wait", "4", log="v-clip")
    ok = until(lambda: w in on(H["d"], "timeout 2 xclip -o -selection clipboard")[1], 9, 0.5)
    v.done(20)
    return bool(ok), v


def file_out():
    d = WORK / fresh("got")
    d.mkdir()
    v = visitor("v", H["id"], "--get", str(WORK / "give.txt"), "--into", str(d), log="v-get")
    v.done(25)
    return (d / "give.txt").exists(), v


def file_in():
    d = WORK / fresh("put")
    d.mkdir()
    v = visitor("v", H["id"], "--put", str(WORK / "give.txt"), "--into", str(d), log="v-put")
    v.done(25)
    return (d / "give.txt").exists(), v


def terminal():
    f = WORK / fresh("term")
    v = visitor("v", H["id"], "--terminal", f"echo here > {f}", log="v-term")
    v.done(25)
    return f.exists(), v


def tunnel():
    port = 9400 + N[0]
    N[0] += 1
    v = visitor("v", H["id"], "--forward", f"{port}:{SERVER}", log="v-tunnel")

    def through():
        try:
            return urllib.request.urlopen(f"http://127.0.0.1:{port}/api/health", timeout=2).status == 200
        except Exception:
            return False
    ok = until(through, 9, 0.5)
    v.stop()
    return bool(ok), v


def camera():
    f = OUT / (fresh("camera") + ".png")
    v = visitor("v", H["id"], "--camera", "--snapshot", str(f), "--wait", "2", log="v-camera")
    v.done(30)
    if not f.exists():
        return False, v
    # The made-up camera's picture is full of colours.
    im = image(f).resize((64, 36))
    return len({tuple(c // 64 for c in p) for p in im.getdata()}) > 12, v


def restart():
    (WORK / "asked.txt").write_text("")
    v = visitor("v", H["id"], "--action", "restart", "--wait", "1", log="v-restart")
    v.done(25)
    return "reboot" in (WORK / "asked.txt").read_text(), v


def privacy():
    v = visitor("v", H["id"], "--privacy", "--wait", "5", log="v-privacy")
    ok = until(lambda: dark(shot("rules-now", H["d"])), 8)
    v.done(25)
    until(lambda: not dark(shot("rules-now", H["d"])), 8)
    return bool(ok), v


def block():
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "2", log="v-block")
    v.done(25)
    return bool(re.search(r"BlockInputOn done", v.text())), v


def record():
    d = WORK / "rec-v"
    had = set(d.glob("*")) if d.exists() else set()
    v = visitor("v", H["id"], "--record", "--wait", "3", log="v-record")
    v.done(30)
    return bool(set(d.glob("*")) - had) if d.exists() else False, v


def picture():
    f = OUT / (fresh("view") + ".png")
    v = visitor("v", H["id"], "--view-only", "--snapshot", str(f), log="v-view")
    v.done(30)
    return f.exists() and not dark(f), v


WAYS = [("view", "seeing the screen", picture), ("input", "typing", typed), ("clipboard", "the clipboard", clipboard), ("file_transfer", "a file out", file_out), ("file_transfer", "a file in", file_in), ("terminal", "a terminal", terminal),
        ("tunnel", "a tunnel", tunnel), ("camera", "the camera", camera), ("actions", "a restart", restart), ("privacy", "privacy mode", privacy), ("block_input", "blocking the input", block), ("recording", "recording", record)]


def last(v):
    return v.text().strip()[-260:]


@part
def each_permission():
    """Own settings, permissions "custom": everything on, then each one off alone."""
    have = config("host").get("own_perms") or {}
    note("the permissions in the settings file", have)
    every = {k: True for k in have}
    again(access_mode="custom", own_perms=every)
    works = {}
    for k, what, f in WAYS:
        ok, v = f()
        works[what] = check(ok, f"allowed: {what} works", last(v) if not ok else "")
    for k in dict.fromkeys(w[0] for w in WAYS):
        again(own_perms={**every, k: False})
        for k2, what, f in WAYS:
            # Seeing is always part of it: there is no switch for it.
            if k2 == k and k != "view" and works[what]:
                ok, v = f()
                check(not ok, f"switched off alone: no {what}", last(v))
    again(access_mode="view", own_perms=every)
    for k, what, f in WAYS:
        if works[what]:
            ok, v = f()
            check(ok == (k == "view"), f"\"Screen share\": {what} " + ("works" if k == "view" else "doesn't"), last(v))
    again(access_mode="full")


class Admin:
    def __init__(self):
        self.b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.base = f"http://{SERVER}"
        self.post("/login", "/login", username="admin", password="live-admin-pass-9")
        self.post("/account/password", "/account/password", current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")
        self.i = int(re.search(r"/strategies/(\d+)", self.post("/strategies", "/strategies", name="rules")[0]).group(1))
        self.rule()
        self.post("/strategies/default", "/strategies", strategy=str(self.i))

    def get(self, p):
        return self.b.open(self.base + p).read().decode()

    def post(self, p, page, **f):
        csrf = re.search(r'name="csrf" value="([^"]+)"', self.get(page)).group(1)
        r = self.b.open(self.base + p, urllib.parse.urlencode(dict(f, csrf=csrf)).encode())
        return r.geturl(), r.read().decode()

    def rule(self, **f):
        t = self.post(f"/strategies/{self.i}/save", f"/strategies/{self.i}", name="rules", **f)[1]
        time.sleep(2.5)
        return t


@part
def the_organizations_rules():
    """Set in the console while the host runs; nothing is changed at the host."""
    a = H["a"] = Admin()
    ok, v = typed()
    check(ok, "no rule: typing works", last(v) if not ok else "")

    a.rule(allow_incoming="0")
    ok, v = typed()
    check(not ok and "organization" in v.text(), "incoming sessions off: nobody gets in, and is told", last(v))

    a.rule(accept_mode="approve")
    ok, v = typed()
    check(not ok, "only by a click: the right password alone doesn't let in", last(v))

    for k, what, f in WAYS:
        a.rule(limit_perms="1", **{f"p_{x}": "1" for x in {w[0] for w in WAYS} if x != k})
        ok, v = f()
        check(not ok, f"the organization takes {k} away: no {what}", last(v))
    a.rule(allow_privacy="0")
    ok, v = privacy()
    check(not ok, "the organization's own switch for privacy mode: no black screen", last(v))

    a.rule(ip_whitelist_on="1", ip_whitelist="203.0.113.0/24")
    ok, v = typed()
    check(not ok and "whitelist" in v.text(), "an address outside the whitelist: refused", last(v))
    a.rule(ip_whitelist_on="1", ip_whitelist="127.0.0.0/8")
    ok, v = typed()
    check(ok, "an address inside it: in", last(v) if not ok else "")

    a.rule(require_login="1")
    ok, v = typed()
    check(not ok and "logged in" in v.text(), "only people logged in to the server: refused without", last(v))
    c, out = cli("v", "login", "admin", ORBITDESK_PASSWORD="live-admin-pass-10")
    check(c == 0, "the visitor logs in", out[-200:])
    ok, v = typed()
    check(ok, "logged in: in", last(v) if not ok else "")
    cli("v", "logout")

    w = "organization-pass-" + str(os.getpid())
    a.rule(permanent_password=w)
    v1 = visitor("v", H["id"], "--wait", "1", log="v-oldpw")
    v1.done(20)
    v2 = visitor("v", H["id"], "--wait", "1", log="v-newpw", pw=w)
    v2.done(20)
    check("connected;" not in v1.text() and "connected;" in v2.text(), "the organization's password lets in, the own one no longer", (last(v1), last(v2)))
    a.rule(clear_password="1")
    v1 = visitor("v", H["id"], "--wait", "1", log="v-ownpw")
    v1.done(20)
    note("the organization's password is taken back: does the own one of before let in again?", ("connected;" in v1.text(), last(v1), config("host").get("permanent")))
    H["p"].stop()
    cli("host", "set-password", PW, quiet=True)
    H["p"], H["id"] = host("host", **H["env"])

    otp = lambda: re.findall(r"one-time password: *(\S*)", H["p"].text())[-1:]
    o = otp()
    v1 = visitor("v", H["id"], "--wait", "1", log="v-otp", pw=o[0] if o else "none")
    v1.done(20)
    check("connected;" in v1.text(), "a one-time password lets in", last(v1))
    a.rule(otp_length="0")
    o2 = otp()
    v1 = visitor("v", H["id"], "--wait", "1", log="v-otp0", pw=o2[0] if o2 and o2[0] else o[0])
    v1.done(20)
    check("connected;" not in v1.text(), "one-time passwords off: none lets in", last(v1))
    a.rule(otp_length="12")
    o3 = until(lambda: [x for x in otp() if len(x) == 12], 8)
    check(o3, "twelve characters asked for: the next one has twelve", [len(x) for x in otp()])
    a.rule()


@part
def limits_of_the_host():
    """The most pictures a second and the highest quality: counted and weighed at the visitor."""
    a = H.get("a") or Admin()
    Proc(["xterm", "-geometry", "120x50+700+100", "-T", "noise", "-e", "while :; do head -c 3000 /dev/urandom | base64; sleep 0.02; done"], "noise", dict(os.environ, DISPLAY=H["d"]))
    time.sleep(2)

    def measure(name):
        rx = lambda: int(re.search(r"lo: *(\d+)", open("/proc/net/dev").read()).group(1))
        v = visitor("v", H["id"], "--view-only", "--wait", "10", log=name)
        v.wait_for(r"frame 3:", 15)
        n0, b0, t0 = v.text().count("\nframe "), rx(), time.time()
        time.sleep(7)
        s = time.time() - t0
        n, b = (v.text().count("\nframe ") - n0) / s, (rx() - b0) / s
        v.done(20)
        return round(n, 1), round(b / max(n, 0.1) / 1024, 1)
    free = measure("v-free")
    a.rule(max_fps="5")
    five = measure("v-five")
    a.rule()
    # Noise can't be made smaller than it is: for the quality, a picture with soft colours.
    sh("pkill -f 'head -c 3000'; pkill -x xterm", quiet=True)
    Proc(["ffplay", "-loglevel", "error", "-noborder", "-f", "lavfi", "-i", "mandelbrot=size=1200x800:rate=12"], "mandelbrot", dict(os.environ, DISPLAY=H["d"]))
    time.sleep(4)
    free2 = measure("v-free2")
    a.rule(max_quality="10")
    poor = measure("v-poor")
    a.rule()
    check(free[0] > 9 and 2 < five[0] <= 6, "at most 5 pictures a second: that many come", dict(without=free, five=five))
    check(poor[1] < free2[1] * 0.75, "highest quality 10: each picture weighs less", dict(KB_a_picture_without=free2[1], with_it=poor[1]))
    sh("pkill -x ffplay", quiet=True)
    Proc(["xterm", "-geometry", "90x20+200+200", "-T", "target", "-e", f"stty -echo -icanon; cat > {WORK}/typed.txt"], "target", dict(os.environ, DISPLAY=H["d"]))


@part
def closed_when_idle():
    """Close inactive sessions after one minute: a still one goes, a busy one stays."""
    again(idle_minutes=1)
    v = visitor("idle", H["id"], "--wait", "120", log="v-idle")
    v.wait_for("connected;", 15)
    t0 = time.time()
    v.done(100)
    s = time.time() - t0
    check(55 < s < 90 and "without activity" in v.text() + H["p"].text(), "a session in which nobody does anything is closed after a minute", (round(s), last(v), H["p"].text()[-200:]))
    again(idle_minutes=0)


def texts(w, name):
    return text_of(w.shot(name))


@part
def rules_seen_in_the_window():
    """What the organization sets that only a window shows: asked every time, a note, settings that can't be changed, and nobody by address."""
    a = H.get("a") or Admin()
    H["a"] = a
    a.rule()
    # By address on the local network: the program's own port, without the server.
    again(direct_access=True)
    direct = lambda log: (lambda v: (v.done(20), v)[1])(visitor("v", "127.0.0.1:21801", "--wait", "1", log=log))
    v = direct("v-direct")
    check("connected;" in v.text(), "by address: in", last(v))
    a.rule(allow_direct="0")
    time.sleep(2)
    v = direct("v-direct-off")
    left = sh("ss -ltn | grep -c :21801", quiet=True)[1].strip()
    check("connected;" not in v.text() and left == "0", "by address, taken away by the organization: not in, and the port is closed", (last(v), left))
    a.rule()
    again(direct_access=False)
    H["p"].stop()

    w = Win("host", H["d"], PATH=H["env"]["PATH"])
    i = until(lambda: config("host").get("last_id"), 20)
    a.rule(always_notify="1")
    v = visitor("v", i, "--type", "x", "--wait", "3", log="v-always")
    asked = until(lambda: says_dark(shot("rules-asked", H["d"]), "Accept"), 12, 1)
    time.sleep(2)
    check(asked and "connected;" not in v.text(), "ask every time: the right password alone doesn't let in, the person at the computer is asked", (last(v), text_of(shot("rules-asked-2", H["d"]))[:300]))
    # The sentence above it has the word too; the button is the lowest.
    f = shot("rules-asked-3", H["d"])
    p = max((q for q in (where(f, "Accept", n) for n in range(4)) if q), key=lambda q: q[1], default=None)
    if p:
        w.at(*p, wait=2)
    check(until(lambda: "connected;" in v.text(), 10), "and Accept lets in", last(v))
    v.done(20)
    a.rule()
    v = visitor("v", i, "--wait", "1", log="v-always-off")
    v.done(20)
    check("connected;" in v.text(), "taken back: the password lets in again", last(v))

    # Settings that can't be changed: the same press with and without the rule.
    def press_dark():
        # Theme and language stay free on purpose: a switch that is this computer's.
        before = {k: x for k, x in config("host").items() if isinstance(x, bool)}
        w.front()
        w.click(36, w.geo()[3] - 101, wait=1.2)
        p = where(w.shot("rules-settings"), "Open each session")
        if not p:
            raise RuntimeError("the switch isn't in sight")
        w.at(886, p[1], wait=1.5)
        return {k: x for k, x in config("host").items() if isinstance(x, bool)} != before
    note("the page", texts(w, "rules-settings-first")[:200])
    w.click(36, w.geo()[3] - 101, wait=1.2)
    for word in ("Appearance", "General"):
        if w.click_text(word, must=False, t=2):
            break
    check(press_dark(), "a setting can be changed before", (config("host").get("theme"), texts(w, "rules-settings-1")[:300]))
    a.rule(lock_settings="1")
    check(not press_dark(), "settings locked by the organization: the same press changes nothing", (config("host").get("theme"), texts(w, "rules-settings-2")[:300]))
    a.rule()
    w.p.stop()

    # A note, asked for by the rule of the one who connects.
    H["p"], H["id"] = host("host", **H["env"])
    b = Win("note", xvfb(93, "1200x800"))
    time.sleep(3)
    a.rule(ask_for_note="1")
    b.connect(H["id"])
    b.tool("disconnect", wait=2)
    t = texts(b, "rules-note")
    check(re.search(r"\bnote\b", t, re.I), "a note asked for by the organization: the question comes at the end of a session", t[:300])
    b.p.stop()
    a.rule()


@part
def changing_settings_here():
    """"Change this computer's settings", the one permission that is off at first: what a visitor types into the program's own window at the host."""
    for on_ in (False, True):
        H["p"].stop()
        c = config("host")
        change_config("host", access_mode="custom", own_perms=dict(c.get("own_perms") or {}, remote_config=on_, view=True, input=True))
        w = Win("host", H["d"], PATH=H["env"]["PATH"])
        i = until(lambda: config("host").get("last_id"), 20)
        v = visitor("v", i, "--type", "77", "--wait", "14", log=f"v-change-{int(on_)}")
        v.wait_for("connected;", 15)
        time.sleep(3)
        v.done(30)
        v = visitor("v", i, "--wait", "16", log=f"v-change-{int(on_)}-stay")
        v.wait_for("connected;", 15)
        time.sleep(2)
        # The box has the focus; what comes now is the visitor's.
        w.front()
        w.click(243, 131)
        v2 = visitor("v2", i, "--type", "424242", "--wait", "2", log=f"v-change-{int(on_)}-2")
        v2.done(20)
        got = "424" in re.sub(r"\s", "", text_of(w.shot(f"rules-change-{int(on_)}")))
        note(f"permission to change the settings {'on' if on_ else 'off'}: typed into the window's box for the ID", got)
        v.kill()
        # And the settings page, by the visitor's own mouse and keys.
        w.front()
        w.click(36, w.geo()[3] - 101, wait=1.2)
        w.shot(f"rules-change-page-{int(on_)}")
        w.p.stop()
        H["p"], H["id"] = host("host", **H["env"])


@part
def only_while_the_window_is_open():
    again(only_window_open=True)
    ok, v = typed()
    check(not ok and "window is open" in v.text(), "no window: refused, and told why", last(v))
    H["p"].stop()
    w = Win("host", H["d"], PATH=H["env"]["PATH"])
    focus()
    # The window that shows who is connected comes to the front, so the pointer and not the keys tells.
    v = visitor("v", H["id"], "--move", "733,611", "--wait", "3", log="v-open")
    at = until(lambda: "733" in on(H["d"], "xdotool getmouselocation")[1] and "611" in on(H["d"], "xdotool getmouselocation")[1], 15, 0.3)
    v.done(20)
    check(at, "the window is open: in", last(v))
    w.p.stop()
    change_config("host", only_window_open=False)
    H["p"], H["id"] = host("host", **H["env"])


@part
def found_on_the_network():
    """Another copy looks for computers; this one answers or keeps quiet. One machine: the question comes back over its own network card."""
    quiet_config("looker", lan_discovery=False)
    for on_ in (True, False):
        again(lan_discovery=on_)
        time.sleep(1.5)
        c, out = cli("looker", "discover", t=30)
        found = H["id"] in re.sub(r"\s", "", out)
        check(found == on_, f"discoverable {'on: found' if on_ else 'off: not found'}", out[-300:])


# --- proxies ---------------------------------------------------------------------
class Counted:
    def __init__(self, kind, port, who=None):
        self.kind, self.who, self.seen, self.bytes, self.bad = kind, who, [], 0, 0
        s = socket.socket()
        s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        s.bind(("127.0.0.1", port))
        s.listen(32)
        self.s = s
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        while True:
            c, _ = self.s.accept()
            threading.Thread(target=self.one, args=(c,), daemon=True).start()

    def one(self, c):
        try:
            to = self.socks(c) if self.kind == "socks" else self.http(c)
            if not to:
                self.bad += 1
                return c.close()
            self.seen.append(to)
            o = socket.create_connection(to, 10)
            if self.kind == "socks":
                c.sendall(b"\x05\x00\x00\x01\0\0\0\0\0\0")
            else:
                c.sendall(b"HTTP/1.1 200 OK\r\n\r\n")
            threading.Thread(target=self.pump, args=(c, o), daemon=True).start()
            self.pump(o, c)
        except OSError:
            c.close()

    def pump(self, a, b):
        try:
            while True:
                d = a.recv(65536)
                if not d:
                    break
                self.bytes += len(d)
                b.sendall(d)
        except OSError:
            pass
        for s in (a, b):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def take(self, c, n):
        d = b""
        while len(d) < n:
            x = c.recv(n - len(d))
            if not x:
                raise OSError("gone")
            d += x
        return d

    def socks(self, c):
        _, n = self.take(c, 2)
        ways = self.take(c, n)
        if self.who:
            if 2 not in ways:
                c.sendall(b"\x05\xff")
                return None
            c.sendall(b"\x05\x02")
            self.take(c, 1)
            u = self.take(c, self.take(c, 1)[0]).decode()
            p = self.take(c, self.take(c, 1)[0]).decode()
            if (u, p) != self.who:
                c.sendall(b"\x01\x01")
                return None
            c.sendall(b"\x01\x00")
        else:
            c.sendall(b"\x05\x00")
        _, _, _, kind = self.take(c, 4)
        h = socket.inet_ntoa(self.take(c, 4)) if kind == 1 else self.take(c, self.take(c, 1)[0]).decode() if kind == 3 else socket.inet_ntop(socket.AF_INET6, self.take(c, 16))
        return h, struct.unpack(">H", self.take(c, 2))[0]

    def http(self, c):
        d = b""
        while b"\r\n\r\n" not in d:
            d += self.take(c, 1)
        t = d.decode()
        if self.who:
            import base64
            m = re.search(r"(?im)^proxy-authorization: *basic (\S+)", t)
            if not m or base64.b64decode(m.group(1)).decode() != ":".join(self.who):
                c.sendall(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\n\r\n")
                return None
        m = re.match(r"CONNECT (\S+):(\d+) ", t)
        return (m.group(1), int(m.group(2))) if m else None


@part
def through_a_proxy():
    """The visitor reaches the server and the relay through a proxy; what passes it is counted, and that nothing goes past it."""
    who = ("proxy-user", "proxy-word")
    for k, (kind, w) in enumerate((("socks", None), ("socks", who), ("http", None), ("http", who))):
        port = 9710 + k
        px = Counted(kind, port, w)
        name = f"prox{k}"
        quiet_config(name, proxy=dict(http=kind == "http", addr=f"127.0.0.1:{port}", **(dict(user=w[0], **{"pass": w[1]}) if w else {})))
        f = OUT / f"{name}.png"
        v = visitor(name, H["id"], "--snapshot", str(f), "--wait", "4", log=name)
        v.wait_for("frame 1:", 25)
        past = sh(f"ss -tnp state established '( dport = :{SERVER.split(':')[1]} )' | grep 'pid={v.pid},'", quiet=True)[1].strip()
        v.done(30)
        what = f"{'SOCKS5' if kind == 'socks' else 'HTTP'} proxy{' with a user and password' if w else ''}"
        check(f.exists() and px.seen and px.bytes > 3000 and not past, f"{what}: a session, all of it through the proxy", (px.seen[:4], px.bytes, past, last(v) if not f.exists() else ""))
        if w:
            change_config(name, proxy=dict(http=kind == "http", addr=f"127.0.0.1:{port}", user=w[0], **{"pass": "wrong"}))
            n = len(px.seen)
            v = visitor(name, H["id"], "--wait", "1", log=name + "-wrong")
            v.done(45)
            check("connected;" not in v.text() and len(px.seen) == n and px.bad > 0, f"{what}, a wrong one: no session, and nothing goes past the proxy", (px.bad, last(v)))


if __name__ == "__main__":
    main()
