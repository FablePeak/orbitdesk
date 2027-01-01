"""What README says of the server and the app together, seen with today's app: the web client in Chrome and in Firefox, a relay of its own with a limit, the blocklist, closing a session from the console, and the server's own commands."""
import base64, io, urllib.request
import live
from live import *
import x11
from x11 import *
from admin import *

live.PARTS.clear()
packages(*BASE, "iproute2")
H = {}
KEY = "element-6066-11e4-a52e-4f735466cecf"


class Browser:
    """A real browser, told what to do over WebDriver."""

    def __init__(self, kind):
        self.kind, self.down = kind, WORK / f"down-{kind}"
        self.down.mkdir(exist_ok=True)
        port = 21951 if kind == "chrome" else 21952
        d = os.environ.get("CHROMEWEBDRIVER" if kind == "chrome" else "GECKOWEBDRIVER", "/usr/bin")
        self.p = Proc([f"{d}/{'chromedriver' if kind == 'chrome' else 'geckodriver'}", f"--port={port}"], f"driver-{kind}", dict(os.environ, DISPLAY=H["vd"]))
        self.base = f"http://127.0.0.1:{port}"
        time.sleep(2)
        if kind == "chrome":
            more = {"goog:chromeOptions": {"args": ["--no-sandbox", "--window-size=1500,950"], "prefs": {"download.default_directory": str(self.down), "profile.content_settings.exceptions.clipboard": {"*": {"setting": 1}}}}}
        else:
            more = {"moz:firefoxOptions": {"args": [], "prefs": {"browser.download.folderList": 2, "browser.download.dir": str(self.down), "browser.helperApps.neverAsk.saveToDisk": "application/octet-stream,application/zip,text/plain"}}}
        r = self.call("POST", "/session", dict(capabilities=dict(alwaysMatch=dict(browserName=kind, **more))))
        self.s = f"/session/{r['sessionId']}"
        note(f"{kind}: version", r["capabilities"].get("browserVersion"))

    def call(self, how, path, body=None):
        q = urllib.request.Request(self.base + path, json.dumps(body if body is not None else {}).encode() if how == "POST" else None, {"Content-Type": "application/json"}, method=how)
        try:
            return json.loads(urllib.request.urlopen(q, timeout=60).read())["value"]
        except urllib.error.HTTPError as e:
            raise RuntimeError(f"{path}: {e.read()[:300]}")

    def go(self, u):
        self.call("POST", self.s + "/url", dict(url=u))

    def js(self, s, *a):
        return self.call("POST", self.s + "/execute/sync", dict(script=s, args=list(a)))

    def el(self, css):
        return self.call("POST", self.s + "/element", {"using": "css selector", "value": css})[KEY]

    def click(self, css):
        self.call("POST", f"{self.s}/element/{self.el(css)}/click")

    def type(self, css, t):
        self.call("POST", f"{self.s}/element/{self.el(css)}/value", dict(text=t))

    def text(self, css):
        return self.js("const e=document.querySelector(arguments[0]);return e&&!e.hidden?e.textContent:null", css) or ""

    def keys(self, t):
        a = []
        for c in t:
            # A person holds Shift for a large letter.
            s = c.isupper() or c in ">~"
            a += [dict(type="keyDown", value="\ue008")] * s + [dict(type="keyDown", value=c), dict(type="keyUp", value=c)] + [dict(type="keyUp", value="\ue008")] * s
        self.call("POST", self.s + "/actions", dict(actions=[dict(type="key", id="k", actions=a)]))

    def press(self, css, fx, fy):
        """A click at a place of an element, in parts of its width and height."""
        r = self.js("const r=document.querySelector(arguments[0]).getBoundingClientRect();return [r.left,r.top,r.width,r.height]", css)
        x, y = int(r[0] + r[2] * fx), int(r[1] + r[3] * fy)
        self.call("POST", self.s + "/actions", dict(actions=[dict(type="pointer", id="m", parameters=dict(pointerType="mouse"), actions=[dict(type="pointerMove", duration=0, x=x, y=y), dict(type="pointerDown", button=0), dict(type="pause", duration=60), dict(type="pointerUp", button=0)])]))

    def shot(self, name):
        f = OUT / f"{name}.png"
        f.write_bytes(base64.b64decode(self.call("GET", self.s + "/screenshot")))
        return f

    def canvas(self, name):
        """The picture the page has of the other computer."""
        t = self.js("return document.getElementById('w-canvas').toDataURL('image/png')")
        f = OUT / f"{name}.png"
        f.write_bytes(base64.b64decode(t.split(",", 1)[1]))
        return f

    def end(self):
        try:
            self.call("DELETE", self.s)
        finally:
            self.p.kill()


@part
def begin():
    check(install_app(), "installed")
    server(ORBITDESK_WEB_DIR=str(ROOT / "web"), ORBITDESK_BLOCKLIST=str(WORK / "blocked.txt"))
    H["a"] = Admin()
    H["d"], H["vd"] = xvfb(71, "1280x800"), xvfb(72, "1600x1000")
    on(H["d"], "xsetroot -solid '#306090'")
    (WORK / "home").mkdir()
    Proc(["xterm", "-geometry", "80x20+200+150", "-T", "seen"], "xterm", dict(os.environ, DISPLAY=H["d"], PS1="$ "))
    H["p"], H["id"] = host("host", DISPLAY=H["d"], HOME=str(WORK / "home"))
    (WORK / "home/for you.txt").write_text("from the other computer\n" * 2000)
    time.sleep(2)


def by(kind):
    a, b = H["a"], Browser(kind)
    b.go(a.base + "/login")
    b.type("input[name=username]", "admin")
    b.type("input[name=password]", "live-admin-pass-10" + "\ue007")
    until(lambda: "/login" not in b.js("return location.pathname"), 10)
    b.go(a.base + "/web/")
    ok = until(lambda: b.js("const e=document.getElementById('w-connect');return e&&!e.hidden"), 30, 0.5)
    b.shot(f"web-{kind}-form")
    if not check(ok, f"{kind}: the web client loads", b.text("#w-msg")):
        return b.end()
    b.type("#w-id", H["id"])
    b.type("#w-pw", "wrong-one-1\ue007")
    until(lambda: b.js("return !document.getElementById('w-session').hidden") or b.text("#w-msg"), 15)
    time.sleep(2)
    asks = b.js("return !document.getElementById('w-pwform').hidden")
    note(f"{kind}: a wrong password", (b.text("#w-msg"), b.text("#w-status"), asks))
    if asks:
        b.type("#w-pw2", PW + "\ue007")
    else:
        b.js("document.getElementById('w-pw').value=''")
        b.type("#w-pw", PW + "\ue007")
    ok = until(lambda: b.js("const c=document.getElementById('w-canvas');return !document.getElementById('w-session').hidden&&c.width==1280&&c.height==800"), 20, 0.5)
    time.sleep(2)
    b.shot(f"web-{kind}-session")
    real = image(shot("web-real", H["d"])).resize((160, 100))
    got = image(b.canvas(f"web-{kind}-canvas")).resize((160, 100))
    diff = sum(abs(x - y) for p, q in zip(real.getdata(), got.getdata()) for x, y in zip(p, q)) / (160 * 100 * 3)
    if not check(ok and diff < 6, f"{kind}: the other computer's screen, whole and right", (b.text("#w-status"), f"mean difference {diff:.1f} of 255")):
        return b.end()
    b.press("#w-canvas", 0.3, 0.3)
    m = re.search(r"x:(\d+) y:(\d+)", on(H["d"], "xdotool getmouselocation")[1])
    check(m and abs(int(m.group(1)) - 384) < 6 and abs(int(m.group(2)) - 240) < 6, f"{kind}: a click lands where it was pointed", m and m.groups())
    b.keys(f"echo Keys-{kind} > {WORK}/k-{kind}\ue007")
    check(until(lambda: (WORK / f"k-{kind}").exists() and (WORK / f"k-{kind}").read_text().strip() == f"Keys-{kind}", 8), f"{kind}: typed keys arrive, large letters too", (WORK / f"k-{kind}").read_text() if (WORK / f"k-{kind}").exists() else None)
    b.type("#w-type", f"echo Việt-{kind} > {WORK}/t-{kind}")
    b.click("#w-typeform button")
    time.sleep(1)
    b.press("#w-canvas", 0.3, 0.3)
    b.keys("\ue007")
    check(until(lambda: (WORK / f"t-{kind}").exists() and "Vi" in (WORK / f"t-{kind}").read_text(), 8), f"{kind}: \"Type it\" arrives", (WORK / f"t-{kind}").read_text() if (WORK / f"t-{kind}").exists() else None)
    # View only.
    b.click("#w-viewonly")
    b.press("#w-canvas", 0.3, 0.3)
    b.keys(f"echo no > {WORK}/n-{kind}\ue007")
    time.sleep(2)
    check(not (WORK / f"n-{kind}").exists(), f"{kind}: view only: keys don't arrive")
    b.click("#w-viewonly")
    # Chat.
    b.click("#w-chat-btn")
    b.type("#w-chat-in", f"hello from {kind}\ue007")
    check(until(lambda: f"hello from {kind}" in b.text("#w-chat-log"), 5), f"{kind}: chat is sent", b.text("#w-chat-log"))
    b.click("#w-chat-x")
    # Files.
    b.click("#w-files-btn")
    until(lambda: "/home" in b.text("#w-files-list"), 10)
    b.js("[...document.querySelectorAll('#w-files-list button')].find(e=>e.textContent.includes('/home')).click()")
    until(lambda: "for you.txt" in b.text("#w-files-list"), 10)
    b.shot(f"web-{kind}-files")
    b.js("[...document.querySelectorAll('#w-files-list button, #w-files-list a')].find(e=>/for you|Download/.test(e.textContent+e.title)&&e.closest('li').textContent.includes('for you.txt')).click()")
    got = until(lambda: next((p for p in b.down.glob("*") if p.suffix == ".txt" and p.stat().st_size == (WORK / "home/for you.txt").stat().st_size), None), 15, 0.5)
    check(got and got.read_bytes() == (WORK / "home/for you.txt").read_bytes(), f"{kind}: a file is downloaded, whole", [p.name for p in b.down.glob("*")])
    (WORK / f"from {kind}.bin").write_bytes(os.urandom(300_000))
    b.js("document.getElementById('w-files-pick').hidden=false")
    b.type("#w-files-pick", str(WORK / f"from {kind}.bin"))
    there = WORK / f"home/from {kind}.bin"
    check(until(lambda: there.exists() and there.read_bytes() == (WORK / f"from {kind}.bin").read_bytes(), 15, 0.5), f"{kind}: a file is uploaded, whole", b.text("#w-files-msg"))
    b.click("#w-files-x")
    b.click("#w-cad")
    s = a.api("/sessions")
    check("Web browser" in str(s), f"{kind}: the console names it", s)
    if kind == "chrome":
        # Ended from the console.
        i = (s[0] if isinstance(s, list) else list(s.values())[0][0])
        a.api(f"/sessions/{i.get('session') or i.get('id')}/kill", {})
        check(until(lambda: b.js("return document.getElementById('w-session').hidden"), 10), f"{kind}: disconnected from the console: the page says so", b.text("#w-msg"))
    else:
        b.click("#w-bye")
        check(until(lambda: b.js("return document.getElementById('w-session').hidden"), 10), f"{kind}: Disconnect ends it")
    b.end()


@part
def in_chrome():
    by("chrome")


@part
def in_firefox():
    by("firefox")


@part
def a_relay_of_its_own():
    a = H["a"]
    r = a.api("/relays", dict(name="near", url="ws://127.0.0.1:21860", session_mbps=0))
    note("the relay", {k: v for k, v in r.items() if k != "key" and k != "env"})
    i, k = r.get("id") or r["relay"]["id"], r.get("key")
    p = Proc([find("orbitdeskd"), "relay"], "relay", dict(os.environ, ORBITDESK_SERVER=f"http://{SERVER}", ORBITDESK_RELAY_KEY=k, ORBITDESK_BIND="127.0.0.1:21860", ORBITDESK_STUN_BIND="off"))
    check(until(lambda: "'online': True" in str(a.api(f"/relays/{i}")), 25, 1), "the relay node comes online", a.api(f"/relays/{i}"))
    f = WORK / "big.bin"
    f.write_bytes(os.urandom(6_000_000))

    def send(name):
        t0 = time.time()
        v = visitor("v", H["id"], "--put", f, "--into", str(WORK / "home"), log=f"v-relay-{name}")
        c = v.done(120)
        got = WORK / "home/big.bin"
        ok = got.exists() and got.read_bytes() == f.read_bytes()
        got.unlink(missing_ok=True)
        return ok, round(time.time() - t0, 1), v.text()[-200:] if not ok else c
    ok = send("free")
    check(ok[0] and "paired" in p.text(), "a session goes through it, a file arrives whole", (ok, p.text()[-200:]))
    a.api(f"/relays/{i}", dict(session_mbps=8))
    time.sleep(12)
    slow = send("limited")
    check(slow[0] and slow[1] > 5, "8 Mbit/s a session: 6 MB take 6 s or more, and arrive whole", (ok, slow))
    a.api(f"/relays/{i}", dict(session_mbps=0))
    # It dies: the next session goes another way.
    p.kill()
    time.sleep(33)
    ok = send("dead")
    check(ok[0], "the relay died half a minute ago: a session goes by the server itself", ok)


@part
def blocked_address():
    c = lambda: cli("v2", "whoami")
    quiet_config("v2")
    (WORK / "blocked.txt").write_text("# the other one\n127.0.0.0/8\n")
    time.sleep(12)
    v = visitor("v", H["id"], "--wait", "1", log="v-blocked")
    v.done(40)
    check("connected;" not in v.text(), "an address on the blocklist isn't served", v.text()[-200:])
    (WORK / "blocked.txt").write_text("")
    time.sleep(12)
    ok = until(lambda: (lambda v: (v.done(30), "connected;" in v.text())[1])(visitor("v", H["id"], "--wait", "1", log="v-unblocked")), 60, 3)
    check(ok, "taken off it again: served, and the host is back by itself")


@part
def the_servers_own_commands():
    e = dict(os.environ, ORBITDESK_DATA=str(WORK / "srv"), ORBITDESK_BIND=SERVER)
    run = lambda *a: sh([find("orbitdeskd"), *a], 60, e)
    c, out = run("doctor")
    note("doctor", (c, out))
    check(run("health")[0] == 0, "health: 0 while it runs")
    c, out = run("genkeypair")
    check(c == 0 and len(out.split()) > 3, "genkeypair", out[-200:])
    check(run("validatekeypair")[0] == 0, "validatekeypair: the stored one is good")
    c, out = run("set-password", "admin", "Another-admin-pass-3")
    check(c == 0, "set-password", out)
    try:
        H["a"].get("/devices")
        still = "Sign in" not in H["a"].get("/devices") and "password" not in H["a"].b.open(H["a"].base + "/devices").geturl()
    except Exception:
        still = False
    at = H["a"].b.open(H["a"].base + "/devices").geturl()
    check("/login" in at, "set-password: the console's sessions have ended", at)


if __name__ == "__main__":
    main()
