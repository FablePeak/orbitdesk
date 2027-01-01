"""Row 107: the update banner, installing it, installing by itself; against a GitHub of our own on this machine."""
import http.server, ssl
from live import *
from win32 import *

NEXT, REPO = "0.9.90", "/FablePeak/orbitdesk"
D = {p.name: p for p in (ROOT / "prog").iterdir()} if (ROOT / "prog").exists() else {}
NOW = (D["prog-windows"] / "version").read_text().strip()
if os.environ.get("LIVE_REAL"):
    # Not a made-up higher number: the version as it will be released.
    NEXT, D["prog-windows-next"] = NOW, D["prog-windows"]
# LIVE_PUBLIC: the release as it is on GitHub, with nothing of ours between; the version is the one that is there.
PUBLIC = os.environ.get("LIVE_PUBLIC")
NEXT = PUBLIC or NEXT
S = {"mode": "newer", "asked": []}
HOSTS = pathlib.Path(r"C:\Windows\System32\drivers\etc\hosts")
SETTINGS = pathlib.Path(os.environ["APPDATA"]) / "orbitdesk"
MINE = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Orbitdesk" / "orbitdesk.exe"
ALL = pathlib.Path(r"C:\Program Files\Orbitdesk\orbitdesk.exe")
DIST = WORK / "dist"
CERT = WORK / "ca.pem"


class GitHub(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def give(self, data, kind="application/octet-stream"):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(data)
        self.close_connection = True

    def go(self, to):
        self.send_response(302)
        self.send_header("Location", to)
        self.send_header("Content-Length", "0")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True

    def do_GET(self):
        host, mode = self.headers.get("Host", ""), S["mode"]
        S["asked"].append(f"{host}{self.path} {self.headers.get('User-Agent')}")
        v = S.get("version", NEXT)
        if "latest" in self.path:
            time.sleep(S.get("wait", 0))
        if self.path.split("?")[0].endswith("-setup.exe") and host.startswith("release-assets"):
            time.sleep(S.get("slow", 0))
        name = self.path.rsplit("/", 1)[-1]
        if mode == "404":
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()
        elif host == "api.github.com":
            files = [dict(name=p.name, browser_download_url=f"https://github.com{REPO}/releases/download/v{v}/{p.name}") for p in DIST.iterdir()]
            self.give(json.dumps(dict(tag_name=f"v{v}", html_url=f"https://github.com{REPO}/releases/tag/v{v}", assets=files)).encode(), "application/json")
        elif host == "github.com" and self.path.startswith(f"{REPO}/releases/latest/download/"):
            self.go(f"https://github.com{REPO}/releases/download/v{v}/{name}")
        elif host == "github.com" and self.path.startswith(f"{REPO}/releases/download/"):
            self.go(f"https://release-assets.githubusercontent.com/files/{name}?sig=1")
        elif host == "release-assets.githubusercontent.com":
            name = name.split("?")[0]
            data = (DIST / name).read_bytes()
            if name == "latest.json" and mode in ("same", "older"):
                data = data.replace(NEXT.encode(), {"same": NOW, "older": "0.0.9"}[mode].encode())
            if name == "latest.json" and mode == "checksum":
                j = json.loads(data)
                for x in j["platforms"].values():
                    x["sha256"] = "0" * 64
                data = json.dumps(j).encode()
            if name.endswith("-setup.exe") and mode == "damaged":
                data = data[:5000] + b"\0\1\2\3" * 64 + data[5256:]
            self.give(data)
        else:
            self.send_error(404)


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    DIST.mkdir()
    if PUBLIC:
        return as_published()
    for f in (D["prog-windows-next"] / "dist").iterdir():
        shutil.copy(f, DIST)
    for end in ("macos-aarch64.zip", "macos-x86_64.zip", "linux-x86_64.tar.gz"):
        (DIST / f"orbitdesk-{NEXT}-{end}").write_bytes(b"stand-in for " + end.encode())
    code, out = sh([D["prog-windows-next"] / "xtask.exe", "latest-json", NEXT, DIST])
    check(code == 0, "cargo xtask latest-json writes the list of a release", (DIST / "latest.json").read_text()[:900])
    sums = "\n".join(f"{__import__('hashlib').sha256(p.read_bytes()).hexdigest()}  {p.name}" for p in sorted(DIST.iterdir()))
    (DIST / "SHA256SUMS.txt").write_text(sums + "\n")
    o = r"C:\Program Files\Git\usr\bin\openssl.exe"
    (WORK / "ext").write_text("subjectAltName=DNS:github.com,DNS:api.github.com,DNS:release-assets.githubusercontent.com\nbasicConstraints=CA:FALSE\n")
    sh([o, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", WORK / "ca.key", "-out", CERT, "-days", "2", "-subj", "/CN=Live check CA"], quiet=True)
    sh([o, "req", "-newkey", "rsa:2048", "-nodes", "-keyout", WORK / "s.key", "-out", WORK / "s.csr", "-subj", "/CN=github.com"], quiet=True)
    sh([o, "x509", "-req", "-in", WORK / "s.csr", "-CA", CERT, "-CAkey", WORK / "ca.key", "-CAcreateserial", "-out", WORK / "s.pem", "-days", "2", "-extfile", WORK / "ext"], quiet=True)
    S["released"] = WORK / "released-0.1.2-setup.exe"
    import urllib.request
    urllib.request.urlretrieve(f"https://github.com{REPO}/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", S["released"])
    HOSTS.write_text(HOSTS.read_text() + "\n127.0.0.1 github.com api.github.com release-assets.githubusercontent.com\n")
    sh("ipconfig /flushdns", quiet=True)
    net(True)


def as_published():
    """The released 0.1.2, and what the public release holds: its files, their sums, and the answer that 0.1.2 asks for."""
    import hashlib, urllib.request
    at = f"https://github.com{REPO}/releases/download/"
    S["released"] = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve(f"{at}v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", S["released"])
    check("github.com" not in HOSTS.read_text(), "GitHub is GitHub on this machine (the check itself works)")
    try:
        j = json.load(urllib.request.urlopen(f"https://api.github.com/repos{REPO}/releases/latest", timeout=30))
        check(j["tag_name"] == f"v{PUBLIC}" and not j["draft"] and not j["prerelease"], "GitHub's latest release is this one", (j["tag_name"], sorted(a["name"] for a in j["assets"])))
    except Exception as e:
        note("GitHub's list of releases, as 0.1.2 asks for it", repr(e))
    names = [f"orbitdesk-{PUBLIC}-windows-x86_64-setup.exe", "SHA256SUMS.txt"]
    for n in names:
        urllib.request.urlretrieve(f"{at}v{PUBLIC}/{n}", DIST / n)
    sum_ = hashlib.sha256((DIST / names[0]).read_bytes()).hexdigest()
    check(sum_ in (DIST / names[1]).read_text(), "the installer is the one in SHA256SUMS.txt", sum_)


def net(on_):
    if PUBLIC:
        return

    if on_ and not S.get("srv"):
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(WORK / "s.pem", WORK / "s.key")
        http.server.ThreadingHTTPServer.allow_reuse_address = True
        s = http.server.ThreadingHTTPServer(("127.0.0.1", 443), GitHub)
        s.socket = ctx.wrap_socket(s.socket, server_side=True)
        threading.Thread(target=s.serve_forever, daemon=True).start()
        S["srv"] = s
    elif not on_ and S.get("srv"):
        S["srv"].shutdown()
        S["srv"].server_close()
        S["srv"] = None


def version(exe):
    return ps(f"(Get-Item '{exe}').VersionInfo.ProductVersion", quiet=True)[1].strip() if exe.exists() else None


def running():
    out = ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | % { \"$($_.ProcessId)|$($_.ExecutablePath)|$($_.CommandLine)\" }", quiet=True)[1]
    return [l.split("|") for l in out.splitlines() if l.count("|") >= 2]


def stop_all():
    sh("taskkill /F /IM orbitdesk.exe", quiet=True)
    time.sleep(1)


def env():
    e = dict(os.environ, **({} if PUBLIC else {"SSL_CERT_FILE": str(CERT)}), ORBITDESK_SERVER=f"ws://{SERVER}", RUST_LOG="info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn")
    e.pop("ORBITDESK_CONFIG_DIR", None)
    return e


def settings(**kv):
    f = SETTINGS / "config.json"
    c = json.loads(f.read_text(encoding="utf-8"))
    c.update(kv)
    f.write_text(json.dumps(c), encoding="utf-8")


def setup(exe, *args, result=True):
    # Without /RESULT an installer that fails waits behind a box, also a silent one.
    f = WORK / "setup-result.txt"
    f.unlink(missing_ok=True)
    try:
        r = subprocess.run([str(exe), "/S", *args, *([f"/RESULT={f}"] if result else [])], env=env(), timeout=240)
    except subprocess.TimeoutExpired:
        say("the installer doesn't end:", [w[3] for w in windows() if w[3]])
        return None
    time.sleep(1)
    if f.exists():
        say("the installer says:", f.read_text(encoding="utf-8", errors="replace"))
    return r.returncode


def start(exe, log):
    w = Win.__new__(Win)
    w.name, w.p = log, Proc([exe], log, env())
    w.attach(40, 40)
    time.sleep(3)
    return w


@part
def install_this_version():
    c = setup(next((D["prog-windows"] / "dist").glob("*-setup.exe")), "/CURRENTUSER", "/NORUN")
    check(c == 0 and version(MINE) == NOW, f"this version ({NOW}) is installed for this user", (c, version(MINE)))
    sh([MINE, "set-password", PW], env=env())
    settings(lan_discovery=False, direct_access=False, language="en", theme="light", check_updates=True, auto_update=False)


@part
def nothing_newer():
    for mode, what in (("same", "the same version"), ("older", "an older version"), ("404", "no release with a list")):
        S["mode"], S["asked"] = mode, []
        w = start(MINE, f"upd-{mode}")
        f = shot(f"upd-{mode}")
        check(S["asked"] and not where(f, "is available", box=w.box()), f"{what} out there: no banner", S["asked"][:3])
        if mode == "same":
            said = ask(w)
            b = w.box()
            b = (b[0] + 350, b[3] - 80, b[2] - 100, b[3] - 15)
            said = said if "latest version" in said else said + " " + str(any(says_dark(OUT / f"upd-said-{mode}-{i}.png", "latest version", box=b, scale=3) for i in (1, 2)))
            check("latest version" in said or said.endswith("True"), "asked in Settings: it says this is the latest version", said[:300])
            shot("upd-same-asked")
        stop_all()


def ask(w):
    """Settings, its Updates section, Check for updates."""
    w.click(36, w.size()[1] - 101, wait=1.2)
    w.click_text("Updates", must=False, wait=1)
    for _ in range(12):
        p = where(shot("look"), "Check for updates", box=w.box())
        ps_ = [q for q in [p] if q]
        if ps_:
            break
        ox, oy = w.origin()
        u.SetCursorPos(ox + 700, oy + 500)
        i = IN(type=0)
        i.mi = MI(0, 0, (-360) & 0xFFFFFFFF, 0x800, 0, 0)
        send(i)
        time.sleep(0.5)
    shot("upd-settings")
    # The button, not "Check for updates on startup".
    ws = [x for x in words(shot("look"), box=w.box())]
    best = None
    for i in range(len(ws) - 2):
        a = [x[0].lower().strip(".") for x in ws[i:i + 4]]
        if a[:3] == ["check", "for", "updates"] and (len(a) < 4 or a[3] != "on" or abs(ws[i + 3][2] - ws[i][2]) > 8):
            best = ws[i + 1]
    if best:
        click_at(best[1] + 5, best[2] + 5, wait=0.5)
    # What it says is gone after a few seconds, sooner than words can be read: pictures first.
    fs = []
    for i in range(9):
        fs.append(shot(f"upd-said-{S['mode']}-{i}"))
        time.sleep(0.6)
    b = w.box()
    return " ".join(text_of(f, box=(b[0], b[3] - 130, b[2], b[3]), scale=3) for f in fs)


@part
def no_network():
    net(False)
    S["asked"] = []
    w = start(MINE, "upd-offline")
    check(not where(shot("upd-offline"), "is available", box=w.box()), "no network: no banner")
    said = ask(w)
    check("check for updates" in said, "no network, asked in Settings: it says it couldn't check", said[:300])
    shot("upd-offline-asked")
    stop_all()
    net(True)


@part
def bad_files():
    for mode, what in (("damaged", "a damaged file"), ("checksum", "a wrong checksum")):
        S["mode"], S["asked"] = mode, []
        w = start(MINE, f"upd-{mode}")
        f = shot(f"upd-{mode}-banner")
        if not check(where(f, "is available", box=w.box()), f"{what}: the banner is there", text_of(f, box=w.box())[:300]):
            continue
        press_update(w)
        check(w.sees("didn't install", 15), f"{what}: it says that the update didn't install", w.says()[:500])
        shot(f"upd-{mode}-said")
        check(w.p.alive() and version(MINE) == NOW, f"{what}: the program stays, as the old version", version(MINE))
        stop_all()


def press_update(w):
    f = shot("look")
    a = where(f, "is available", box=w.box())
    bx = w.box()
    # Dark on orange, which the reader of words misses: at the right end of the banner.
    assert a, "no banner: " + text_of(f, box=w.box())[:300]
    click_at(bx[2] - 79, a[1], wait=0.3)


def comes_back(exe, before, what, t=90):
    """The new version is in place and opens again."""
    ok = until(lambda: version(exe) == NEXT, t, 1)
    check(ok, f"{what}: the new version is in place", version(exe))
    back = until(lambda: [r for r in running() if r[1].lower() == str(exe).lower() and int(r[0]) != before], 30, 1)
    shot(f"upd-after-{re.sub(r'[^a-z]+', '-', what.lower())}")
    check(back, f"{what}: the program opens again by itself", back or "nothing runs 30 s after the new version is in place")
    return back


def same_settings(c0, what):
    c = json.loads((SETTINGS / "config.json").read_text(encoding="utf-8"))
    keys = ("uuid", "secret", "permanent", "theme", "language", "last_id")
    check(all(c.get(x) == c0.get(x) for x in keys), f"{what}: the settings and the ID are as before", c.get("last_id"))


FLASH = []


@part
def flashes_begin():
    FLASH.append(Flashes())


@part
def newer_for_this_user():
    S["mode"], S["asked"] = "newer", []
    w = start(MINE, "upd-newer")
    c0 = json.loads((SETTINGS / "config.json").read_text(encoding="utf-8"))
    f = shot("upd-banner")
    check(where(f, f"{NEXT} is available", box=w.box()) or where(f, "is available", box=w.box()), "a newer version: the banner says so", text_of(f, box=w.box())[:200])
    from admin import Admin
    a, got = Admin(), []
    for o in ("hide-help-cards=Y", ""):
        a.rule(**(dict(options=o) if o else {}))
        time.sleep(1)
        got.append(bool(where(shot(f"upd-banner-{'hidden' if o else 'back'}"), "is available", box=w.box())))
    check(got == [False, True], "hide-help-cards: the line about the newer version goes at once, and comes back", got)
    press_update(w)
    for i in range(12):
        shot(f"upd-progress-{i:02}")
        time.sleep(0.4)
    comes_back(MINE, w.p.pid, "update for this user")
    same_settings(c0, "update for this user")
    note("asked", S["asked"])
    if not running():
        w = start(MINE, "upd-newer-after")
        check(not where(shot("upd-new-version"), "is available", box=w.box()), "the new version, opened by hand, has no banner")
    stop_all()


def back_to_this_version(*args):
    stop_all()
    c = setup(next((D["prog-windows"] / "dist").glob("*-setup.exe")), *args, "/NORUN")
    return c


@part
def installed_without_a_window():
    """/S opens the program when it is done, /S /NORUN doesn't: both new, and over one that runs."""
    f = next((D["prog-windows"] / "dist").glob("*-setup.exe"))
    for over in (False, True):
        for norun in (True, False):
            stop_all()
            if not over and (MINE.parent / "uninstall.exe").exists():
                sh([MINE.parent / "uninstall.exe", "/S"], quiet=True)
                until(lambda: not MINE.exists(), 20, 0.5)
            old = Proc([MINE], "upd-silent", env()).p.pid if over else None
            time.sleep(3 if over else 0)
            # Who asks for the result opens the program themselves.
            c = setup(f, "/CURRENTUSER", *(["/NORUN"] if norun else []), result=False)
            time.sleep(5)
            r = [x for x in running() if int(x[0]) != old and "undo-watch" not in x[2]]
            what = f"/S{' /NORUN' if norun else ''}{' over one that runs' if over else ', new'}"
            check(c == 0 and MINE.exists() and bool(r) != norun, f"{what}: {'nothing is opened' if norun else 'the program is open afterwards'}", (c, r))
    stop_all()


@part
def by_itself():
    back_to_this_version("/CURRENTUSER")
    settings(auto_update=True)
    p = Proc([MINE], "upd-auto", env())
    comes_back(MINE, p.pid, "install by itself")
    say(p.text()[-800:])
    stop_all()
    settings(auto_update=False)
    # No service from here: programs of this account can change it.
    c, out = sh([MINE, "service", "install"], 60)
    time.sleep(3)
    check(c != 0 and "1060" in sh("sc query Orbitdesk", quiet=True)[1], "installed for this user: service install is refused", (c, out))
    sh([MINE.parent / "uninstall.exe", "/S"])
    until(lambda: not MINE.exists(), 30, 1)
    time.sleep(2)
    left = [str(x) for x in MINE.parent.glob("*")] if MINE.parent.exists() else []
    check(not MINE.exists() and "1060" in sh("sc query Orbitdesk")[1], "uninstalled for this user, no service left", left)
    note("what is left in the folder", left)


@part
def from_the_tray():
    """The window is closed while the program asks for a newer version: it goes on in the tray and installs from there."""
    for auto in (True, False):
        what = "from the tray, by itself" if auto else "from the tray, Update pressed before"
        back_to_this_version("/CURRENTUSER", "/NORUN")
        settings(check_updates=True, auto_update=auto)
        S["mode"] = "newer"
        S["wait"], S["slow"] = (12, 0) if auto else (0, 10)
        c0 = json.loads((SETTINGS / "config.json").read_text(encoding="utf-8"))
        w = start(MINE, "upd-tray")
        pid = w.p.pid
        if not auto:
            press_update(w)
        u.PostMessageW(w.h, 0x10, 0, 0)
        time.sleep(2)
        shot(f"upd-tray-{'auto' if auto else 'pressed'}")
        check(w.p.alive() and not [x for x in windows(pid) if x[2] == "NshWindow" and x[3] == "Orbitdesk"], f"{what}: the window is closed and the program goes on", w.p.text()[-200:])
        S["wait"] = 0
        check(until(lambda: version(MINE) == NEXT, 90, 1), f"{what}: the new version is in place", version(MINE))
        S["slow"] = 0
        runs = until(lambda: [r for r in running() if int(r[0]) != pid and "printer" not in r[2]], 40, 1)
        check(runs, f"{what}: the program runs again", runs or "nothing runs 40 s later")
        note(f"{what}: with a window", [x[4] for r in runs or [] for x in windows(int(r[0]))])
        same_settings(c0, what)
        stop_all()


@part
def newer_for_everyone():
    c = back_to_this_version("/ALLUSERS", "/SERVICE")
    check(c == 0 and version(ALL) == NOW, "installed for everyone, with the service", (c, version(ALL)))
    sh("sc query Orbitdesk")
    sh("sc qc Orbitdesk")
    time.sleep(3)
    w = start(ALL, "upd-everyone")
    press_update(w)
    comes_back(ALL, w.p.pid, "update for everyone")
    time.sleep(3)
    s = sh("sc query Orbitdesk")[1]
    check("RUNNING" in s, "update for everyone: the service runs again", s[-200:])
    note("what runs", running())
    stop_all()
    sh([ALL.parent / "uninstall.exe", "/S"])
    time.sleep(8)
    check(not ALL.exists() and "1060" in sh("sc query Orbitdesk")[1], "uninstalled for everyone, no service left")


@part
def flashes_end():
    """From the first update to the last: a console window that showed up for a moment."""
    got = FLASH[0].end()
    check(not got, "no console window showed up during the updates", (got, f"looked {FLASH[0].looks} times"))


@part
def end():
    h = HOSTS.read_text()
    HOSTS.write_text("\n".join(l for l in h.splitlines() if "github" not in l) + "\n")


if __name__ == "__main__":
    main()
