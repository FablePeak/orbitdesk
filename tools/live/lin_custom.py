"""Custom clients, as our own server makes them for Linux: the downloaded package unpacked and started, for each direction, each way of showing the settings, and with each part hidden; each next to the released 0.1.2 with the same file. And the same settings arriving while the window is open."""
import base64, http.cookiejar, io, tarfile, urllib.request
import live
from live import *
import x11
from x11 import *
from admin import *

live.PARTS.clear()
H = {}
UID = os.getuid()
BUS = dict(XDG_RUNTIME_DIR=f"/run/user/{UID}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{UID}/bus")
ACCENT, MARK = (0xC0, 0x20, 0x80), (0xF0, 0xE0, 0x10)
# What an organization hides, the words that go with it, and on which page.
PHRASES = {"disable-settings": "Settings", "disable-ab": "Address book", "disable-discovery-panel": "Discovered", "disable-account": "Sign in"}


@part
def begin():
    check(install_app(), "installed")
    server(ORBITDESK_CLIENT_DIR=str(pathlib.Path(find("*-linux-x86_64.tar.gz")).parent))
    H["a"] = Admin()
    H["d"] = xvfb(90, "1300x900")
    on(H["d"], "xsetroot -solid '#306090'")
    (WORK / "012").mkdir()
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-linux-x86_64.tar.gz", WORK / "012/old.tar.gz")
    sh(f"tar xzf {WORK}/012/old.tar.gz -C {WORK}/012", quiet=True)
    H["old"] = next(p for p in (WORK / "012").rglob("orbitdesk") if p.is_file())
    from PIL import Image
    b = io.BytesIO()
    Image.new("RGB", (64, 64), MARK).save(b, "PNG")
    H["logo"] = base64.b64encode(b.getvalue()).decode()
    quiet_config("v")


def made(name, **f):
    """A custom client made on the server, downloaded and unpacked; gives its folder."""
    c = H["a"].api("/custom-clients", dict(name=name, app_name="Acme Remote", server=f"ws://{SERVER}", **f))
    b = H["a"].api(f"/custom-clients/{c['id']}/download/linux", raw=True)
    d = WORK / f"pkg-{name}"
    d.mkdir()
    with tarfile.open(fileobj=io.BytesIO(b)) as t:
        t.extractall(d, filter="data")
    d = next(d.iterdir())
    say("the package:", *(f"{p.name} {p.stat().st_size}" for p in d.iterdir()))
    return d


def opened(name, exe):
    """Started as its people start it: no settings there yet, and nothing told from outside."""
    w = Win.__new__(Win)
    w.name, w.d = name, H["d"]
    w.p = Proc([str(exe)], name, env_of(name, DISPLAY=H["d"], ORBITDESK_SERVER=None, **BUS))
    w.id = until(lambda: w.find("Acme|Orbitdesk|Other|Evil"), 30)
    if not w.id:
        raise RuntimeError("no window: " + w.p.text()[-600:])
    until(lambda: config(name).get("last_id"), 15, 0.5)
    time.sleep(4)
    return w


def title(w):
    return on(H["d"], ["xdotool", "getwindowname", w.id])[1].strip()


def says(w, name):
    return re.sub(r"\s+", " ", text_of(w.shot(name)))


def both(name, d):
    """The same file with 0.1.2 and with this program: what each window says."""
    o = d.parent / "old"
    o.mkdir()
    shutil.copy(H["old"], o / "orbitdesk")
    shutil.copy(d / "orbitdesk.cfg", o / "orbitdesk.cfg")
    w = opened(f"{name}-old", o / "orbitdesk")
    old = says(w, f"custom-{name}-012")
    w.p.kill()
    time.sleep(1)
    w = opened(name, d / "orbitdesk")
    new = says(w, f"custom-{name}")
    note(f"{name}: 0.1.2 says", old[:500])
    note(f"{name}: this one says", new[:500])
    return w, new, old


def has(t, *ws):
    return [w for w in ws if w.lower() in t.lower()]


CONNECT = ("Control Remote", "Enter Remote ID", "Recent sessions", "Address book")
OWN = ("One-time Password", "can be accessed with")


@part
def both_ways_with_its_brand():
    a = H["a"]
    g, s = a.api("/device-groups", dict(name="Shop")), a.api("/strategies", dict(name="Shop rules", settings=dict(max_fps=25)))
    d = made("brand", accent="#c02080", logo_base64=H["logo"], password=PW, device_group=g["id"], strategy=s["id"])
    w, new, old = both("brand", d)
    check("Acme Remote" in title(w), "brand: the window bears the name", title(w))
    im = image(OUT / "custom-brand.png")
    px = list(im.resize((im.width // 2, im.height // 2)).getdata())
    near = lambda c: sum(all(abs(a - b) < 26 for a, b in zip(p, c)) for p in px)
    check(near(ACCENT) > 300, "brand: its colour is on the button", near(ACCENT))
    check(near(MARK) > 60, "brand: its logo is shown", near(MARK))
    check("orbitdesk" not in new.lower(), "brand: the product's own name isn't on Home", new[:300])
    i = config("brand").get("last_id")
    v = visitor("v", i, "--wait", "1", log="v-brand")
    v.done(20)
    check("connected;" in v.text(), "brand: the password it was made with lets in", v.text()[-200:])
    dev = a.api(f"/devices/{i}")
    check(dev.get("group") == g["id"], "brand: the device is in its group", dev)
    check("brand" in re.sub(r"<[^>]+>", " ", a.get(f"/devices/{i}")) + re.sub(r"<[^>]+>", " ", a.get("/devices")), "brand: the console names the custom client")
    st = a.api(f"/devices/{i}/strategy")
    check("25" in str(st), "brand: the device has its strategy", st)
    check("Name=Acme Remote" in (d / "acme-remote.desktop").read_text(), "brand: the entry for the menu has the name")
    w.p.kill()


@part
def incoming_only():
    w, new, old = both("incoming", made("incoming", direction="incoming", password=PW))
    check(not has(old, *CONNECT), "incoming only, 0.1.2: nothing to connect with", has(old, *CONNECT))
    check(not has(new, *CONNECT), "incoming only: nothing to connect with", has(new, *CONNECT))
    check(has(new, *OWN), "incoming only: its ID and password are shown", new[:200])
    check(not has(new, "Files", "Sessions"), "incoming only: no Sessions and Files beside it", has(new, "Files", "Sessions"))
    i = config("incoming").get("last_id")
    v = visitor("v", i, "--wait", "1", log="v-incoming")
    v.done(20)
    check("connected;" in v.text(), "incoming only: others get in", v.text()[-200:])
    w.p.kill()
    H["p"], other = host("other", DISPLAY=H["d"])
    old, live.APP = live.APP, str(WORK / "pkg-incoming/acme-remote/orbitdesk")
    c, out = cli("incoming", "connect", other, "--password", PW, "--wait", "1", ORBITDESK_SERVER=None)
    live.APP = old
    check("connected;" not in out, "incoming only: it connects to nobody", out[-200:])


@part
def outgoing_only():
    w, new, old = both("outgoing", made("outgoing", direction="outgoing"))
    check(not has(old, *OWN), "outgoing only, 0.1.2: no ID and password", has(old, *OWN))
    check(not has(new, *OWN), "outgoing only: no ID and password", has(new, *OWN))
    check(has(new, "Control Remote") and has(new, "Recent sessions"), "outgoing only: it can connect", new[:200])
    check(not has(new, "Incoming"), "outgoing only: no Incoming beside it", new[:200])
    v = visitor("v", config("outgoing").get("last_id") or "000", "--wait", "1", log="v-outgoing")
    v.done(20)
    check("connected;" not in v.text(), "outgoing only: nobody gets in", v.text()[-200:])
    w.p.kill()


def settings_of(w, name, section=None):
    w.home()
    w.click(36, w.geo()[3] - 101, wait=1.5)
    if section:
        w.click_text(section, wait=1.5, must=False, t=3)
    return says(w, name)


@part
def settings_locked_and_hidden():
    w, new, old = both("locked", made("locked", settings="locked"))
    t = settings_of(w, "custom-locked-settings")
    check("locked" in t.lower() and "Theme" in t, "settings locked: they are there and say so", t[:300])
    w.p.kill()
    w, new, old = both("hidden", made("hidden", settings="hidden"))
    check("Settings" not in new, "settings hidden: no Settings beside Home", has(new, "Settings"))
    t = settings_of(w, "custom-hidden-settings")
    check("Theme" not in t and "Language" not in t, "settings hidden: none are shown", t[:300])
    w.p.kill()


@part
def parts_hidden_at_the_start():
    for f, p in PHRASES.items():
        w, new, old = both(f, made(f, overrides={f: "Y"}))
        if f != "disable-settings":
            check(p not in old and "Not logged in" not in old if f == "disable-account" else p not in old, f"{f} at the start, 0.1.2: no \"{p}\" on Home", old[:200])
        check(p not in new, f"{f} at the start: no \"{p}\" on Home", has(new, p))
        w.p.kill()


@part
def the_rest_at_the_start():
    """What shows in other places: a dark window, its language, its name on the server, what Security offers."""
    d = made("defaults", defaults={"theme": "dark", "lang": "de", "enable-open-new-connections-in-tabs": "N", "codec-preference": "h264"}, overrides={"preset-device-name": "till-7", "preset-device-username": "cashier"})
    w, new, old = both("defaults", d)
    c = config("defaults")
    check(c.get("theme") == "dark" and c.get("language") == "de" and c.get("new_window") is True and "264" in str(c.get("codec")), "defaults: theme, language, windows and codec are in the settings", {k: c.get(k) for k in ("theme", "language", "new_window", "codec")})
    check(has(new, "Einstellungen", "Verbinden"), "defaults: it speaks German", new[:200])
    dev = H["a"].api(f"/devices/{c.get('last_id')}")
    check("till-7" in str(dev) and "cashier" in str(dev), "preset-device-name and -username: the server has them", dev)
    w.p.kill()
    change_config("defaults", theme="light", language="en")
    w = opened("defaults", d / "orbitdesk")
    c = config("defaults")
    check(c.get("theme") == "light" and c.get("language") == "en", "defaults: what the person chose stays at the next start", (c.get("theme"), c.get("language")))
    w.p.kill()
    w, new, old = both("security", made("security", overrides={"disable-change-permanent-password": "Y", "disable-unlock-pin": "Y", "theme": "dark"}))
    t = settings_of(w, "custom-security", "Security")
    check("PIN" not in t, "disable-unlock-pin: no PIN under Security", t[:400])
    note("disable-change-permanent-password: Security says", t[:600])
    check(config("security").get("theme") == "dark", "an override: the theme is the organization's", config("security").get("theme"))
    w.p.kill()
    H["p"], other = (H["p"], config("other")["last_id"]) if H.get("p") else host("other", DISPLAY=H["d"])
    for f in (None, "Y"):
        n = f"cards-{f or 'none'}"
        w = opened(n, made(n, **(dict(overrides={"hide-username-on-card": f}) if f else {})) / "orbitdesk")
        w.home()
        w.enter(other)
        k = len(w.p.text())
        w.key("Return", wait=1)
        w.password(k)
        until(lambda: "connected to" in w.p.text()[k:], 20)
        time.sleep(1)
        w.p.kill()
        time.sleep(0.5)
        w = opened(n, WORK / f"pkg-{n}/acme-remote/orbitdesk")
        # The list has the user's name beside the computer's.
        w.click_text(config(n)["peers"][other]["hostname"][:12], wait=1, must=False, t=3)
        H[n] = says(w, f"custom-{n}")
        w.p.kill()
    me = config("cards-none")["peers"][other]["username"]
    check(f"{me}@" in H["cards-none"] and f"{me}@" not in H["cards-Y"], "hide-username-on-card: the user's name is there without it and gone with it", (me, H["cards-none"][:300], H["cards-Y"][:300]))


@part
def who_signed_it():
    """A changed file and one of another server: only the first server's own counts."""
    d = made("signed", password=PW, settings="locked")
    good = (d / "orbitdesk.cfg").read_text()
    j = json.loads(good)
    body = json.loads(base64.urlsafe_b64decode(j["config"] + "=" * (-len(j["config"]) % 4)))
    body["app_name"] = "Evil Remote"
    j["config"] = base64.urlsafe_b64encode(json.dumps(body).encode()).decode().rstrip("=")
    (d / "orbitdesk.cfg").write_text(json.dumps(j))
    w = opened("changed", d / "orbitdesk")
    t, c = says(w, "custom-changed"), config("changed")
    check("Evil" not in title(w) + t and not c.get("permanent"), "a file that was changed: no name and no password from it", (title(w), t[:200], c.get("server"), w.p.text()[-300:]))
    w.p.kill()
    (d / "orbitdesk.cfg").write_text(good)
    w = opened("first", d / "orbitdesk")
    check(config("first").get("provision_key"), "the right one: its key is kept")
    w.p.kill()
    (WORK / "srv2").mkdir(exist_ok=True)
    p = Proc([find("orbitdeskd")], "server2", dict(os.environ, ORBITDESK_DATA=str(WORK / "srv2"), ORBITDESK_BIND="127.0.0.1:21899", ORBITDESK_STUN_BIND="off", ORBITDESK_ADMIN_PASSWORD="live-admin-pass-9"))
    p.wait_for("listening", 15)
    b = Admin("127.0.0.1:21899")
    c = b.api("/custom-clients", dict(name="other", app_name="Other Remote", server="ws://127.0.0.1:21899"))
    (d / "orbitdesk.cfg").write_bytes(b.api(f"/custom-clients/{c['id']}/provision", raw=True))
    w = opened("first", d / "orbitdesk")
    check("Other" not in title(w) and config("first").get("server", "").endswith(SERVER), "one of another server afterwards: refused", (title(w), config("first").get("server"), [l for l in w.p.text().splitlines() if "signed" in l][-1:]))
    w.p.kill()


@part
def arriving_while_it_is_open():
    """The organization sets it while Home is shown: at once, after going elsewhere and back, and at the next start."""
    w = Win("live", H["d"], **BUS)
    for f, p in PHRASES.items():
        got = []
        w.home()
        got.append(p in says(w, f"custom-live-{f}-before"))
        H["a"].rule(options=f"{f}=Y")
        time.sleep(1)
        got.append(p in says(w, f"custom-live-{f}-at-once"))
        w.click(36, 275, wait=1)
        w.home()
        got.append(p in says(w, f"custom-live-{f}-back"))
        w.p.kill()
        time.sleep(0.5)
        w = Win("live", H["d"], **BUS)
        got.append(p in says(w, f"custom-live-{f}-next-start"))
        H["a"].rule()
        time.sleep(1)
        w.click(36, 275, wait=1)
        w.home()
        got.append(p in says(w, f"custom-live-{f}-taken-back"))
        check(got == [True, False, False, False, True], f"{f} arriving: \"{p}\" is there before, at once, after another page, at the next start, taken back", got)


if __name__ == "__main__":
    main()
