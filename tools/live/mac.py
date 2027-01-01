"""Hands on the windows of a throwaway Mac."""
from live import *

BUNDLE = "io.github.fablepeak.orbitdesk"
APPDIR = pathlib.Path("/Applications/Orbitdesk.app")
DMG = os.environ.get("LIVE_DMG")


def tools():
    # On an Intel Mac tesseract has to be built first, which takes too long: macOS' own reader there (live.words).
    import platform
    intel = platform.machine() == "x86_64"
    sh(f"HOMEBREW_NO_AUTO_UPDATE=1 brew install -q cliclick {'' if intel else 'tesseract'} 2>&1 | tail -3", 600)
    if intel:
        sh(f"swiftc -O -o {WORK}/reads {ROOT}/tools/live/reads.swift", 300)
    sh("python3 -m pip install -q --break-system-packages pillow 2>&1 | tail -1", 300)


def install_app():
    """The packaged program in /Applications, as a person puts it there: out of the .dmg, opened in Finder, and dragged onto Applications (DMG), or out of the .zip."""
    sh(f"rm -rf {APPDIR}")
    if DMG:
        d = pathlib.Path(find("*.dmg"))
        before = set(pathlib.Path("/Volumes").iterdir())
        sh(["open", str(d)])
        v = until(lambda: next((x for x in set(pathlib.Path("/Volumes").iterdir()) - before if (x / "Orbitdesk.app").exists()), None), 60, 1)
        time.sleep(3)
        shot("dmg-open")
        to = v / "Applications" if v else None
        check(v and to.is_symlink() and os.readlink(to) == "/Applications", "the .dmg opened as a file: Orbitdesk.app, and Applications beside it", sorted(x.name for x in v.iterdir()) if v else d)
        # Finder does the copying, as by dragging it there.
        c, out = sh(["osascript", "-e", f'tell application "Finder" to duplicate POSIX file "{v}/Orbitdesk.app" to POSIX file "/Applications" with replacing'], 60)
        if c != 0:
            note("Finder can't be asked to copy here", out[-300:])
            sh(f'ditto "{v}/Orbitdesk.app" {APPDIR}')
        sh(["hdiutil", "detach", str(v)], 60)
    else:
        sh(f"ditto -x -k {find('*.zip')} /Applications")
    sh(f"ls -la /Applications/Orbitdesk.app/Contents; codesign --verify --deep --strict -v {APPDIR} 2>&1 | head -5; codesign -dv {APPDIR} 2>&1 | head -5; spctl -a -vv {APPDIR} 2>&1 | head -3")
    os.environ["LIVE_APP"] = str(APPDIR / "Contents/MacOS/orbitdesk")
    return (APPDIR / "Contents/MacOS/orbitdesk").exists()


class Opened(Proc):
    """The program started as Finder starts it, so that macOS asks and remembers for Orbitdesk, not for the program that runs this script."""
    count = 0

    def __init__(self, args, log, env):
        Opened.count += 1
        self.path, self.start = OUT / f"{log}-{Opened.count}.log", 0
        self.path.write_text("")
        before = set(self.copies())
        cmd = ["open", "-n", "-W", "--stdout", str(self.path), "--stderr", str(self.path)]
        for k, v in env.items():
            if k.startswith("ORBITDESK") or k == "RUST_LOG":
                cmd += ["--env", f"{k}={v}"]
        self.p = subprocess.Popen(cmd + [str(APPDIR)] + (["--args", *map(str, args)] if args else []), stdin=subprocess.DEVNULL)
        Proc.all.append(self)
        self.n = until(lambda: next(iter(set(self.copies()) - before), None), 20, 0.2)
        if not self.n:
            raise RuntimeError("open started nothing: " + self.text()[-300:])

    @staticmethod
    def copies():
        return [int(x) for x in subprocess.run(["pgrep", "-f", str(APPDIR / "Contents/MacOS/orbitdesk")], capture_output=True, text=True).stdout.split()]

    @property
    def pid(self):
        return self.n

    def alive(self):
        try:
            os.kill(self.n, 0)
            return True
        except OSError:
            return False

    def end(self, sig, t):
        if self.alive():
            os.kill(self.n, sig)
            until(lambda: not self.alive(), t, 0.1)

    def kill(self):
        self.end(9, 10)

    def stop(self):
        self.end(15, 5)
        self.kill()


def host(name, log=None, wrap=(), args=(), **env):
    if not (WORK / name / "config.json").exists():
        quiet_config(name)
    p = Opened(["host", *args], log or name, env_of(name, **env))
    m = p.wait_for(r"ID: ([\w -]+?)   one-time", 30)
    if not m:
        raise RuntimeError(f"host {name} has no ID: {p.text()[-800:]}")
    dismiss()
    return p, re.sub(r"\s", "", m.group(1))


def dismiss(t=2.5):
    """Answers macOS' own questions with Allow, as the person at the Mac does."""
    end = time.time() + t
    n = 0
    while time.time() < end and n < 5:
        if not any(w[2] in ("UserNotificationCenter", "CoreServicesUIAgent", "universalAccessAuthWarn") and w[4][2] > 150 for w in windows()):
            time.sleep(0.5)
            continue
        f = shot("look")
        ws = words(f)
        hits = [w for w in ws if w[0].strip() == "Allow"]
        if not hits:
            shot("mac-question-unread")
            # White on blue isn't read; the button below it is: "Open System Settings".
            below = [v for v in ws if v[0].strip() == "Settings" and any(u[0].strip() == "System" and abs(u[2] - v[2]) < 8 and 0 < v[1] - u[1] < 90 for u in ws) and any(u[0].strip() == "Open" and abs(u[2] - v[2]) < 8 and 0 < v[1] - u[1] < 140 for u in ws)]
            if not below:
                break
            n += 1
            click_at(below[0][1] - 30, below[0][2] + below[0][4] // 2 - 34, 1)
            end = time.time() + t
            continue
        n += 1
        shot(f"mac-question-{int(time.time())}")
        y = max(w[2] for w in hits)
        w = max((w for w in hits if abs(w[2] - y) < 12), key=lambda w: w[1])
        x = w[1] + w[3] // 2
        if any(v[0].strip().startswith("Don") and abs(v[2] - w[2]) < 12 and 0 < w[1] - v[1] < 70 for v in ws):
            # That was "Don't Allow"; the other button is white on blue, which the reader of words misses.
            x += 116
        click_at(x, w[2] + w[4] // 2, 1)
        end = time.time() + t
    return n


def allow(*services):
    """The rights a person gives in System Settings: this machine is thrown away after the check."""
    db = "/Library/Application Support/com.apple.TCC/TCC.db"
    for s in services:
        for c, t in ((BUNDLE, 0), (str(APPDIR / "Contents/MacOS/orbitdesk"), 1)):
            sh(["sudo", "sqlite3", db, f"INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, flags) VALUES ('kTCCService{s}', '{c}', {t}, 2, 4, 1, 0)"], quiet=True)
            if s in ("Microphone", "AudioCapture"):
                sh(["sqlite3", str(pathlib.Path.home() / db.lstrip("/")), f"INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, flags) VALUES ('kTCCService{s}', '{c}', {t}, 2, 4, 1, 0)"], quiet=True)
    sh("sudo killall tccd", quiet=True)
    time.sleep(1)


def windows(pid=None, every=False):
    """[(number, pid, owner, title, (x, y, w, h), layer, shared)] of the windows on the screen, front first."""
    js = f"""ObjC.import('CoreGraphics'); ObjC.import('Foundation');
var l = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo({0 if every else 1}, 0)));
JSON.stringify(l.map(w => [w.kCGWindowNumber, w.kCGWindowOwnerPID, w.kCGWindowOwnerName, w.kCGWindowName || '', [w.kCGWindowBounds.X, w.kCGWindowBounds.Y, w.kCGWindowBounds.Width, w.kCGWindowBounds.Height], w.kCGWindowLayer, w.kCGWindowSharingState]))"""
    c, out = sh(["osascript", "-l", "JavaScript", "-e", js], 30, quiet=True)
    try:
        ws = json.loads(out.strip().splitlines()[-1])
    except Exception:
        say("no window list:", out[:300])
        return []
    return [(w[0], w[1], w[2], w[3], tuple(int(v) for v in w[4]), w[5], w[6]) for w in ws if pid is None or w[1] == pid]


def click_at(x, y, wait=0.6, right=False):
    sh(["cliclick", f"{'rc' if right else 'c'}:{int(x)},{int(y)}"], 20, quiet=True)
    time.sleep(wait)


def type_text(t, wait=0.3):
    sh(["cliclick", "-w", "20", f"t:{t}"], 30, quiet=True)
    time.sleep(wait)


CODES = {"return": 36, "delete": 51, "esc": 53, "tab": 48, "space": 49, "arrow-left": 123, "arrow-right": 124, "arrow-down": 125, "arrow-up": 126}


def key(k, wait=0.4, by_cliclick=False):
    """By System Events: of cliclick's keys macOS' own text box doesn't get each one either."""
    if k in CODES and not by_cliclick:
        sh(["osascript", "-e", f'tell application "System Events" to key code {CODES[k]}'], 20, quiet=True)
    else:
        sh(["cliclick", f"kp:{k}"], 20, quiet=True)
    time.sleep(wait)


def pointer():
    c, out = sh(["cliclick", "p:."], 20, quiet=True)
    m = re.search(r"(-?\d+),(-?\d+)", out)
    return tuple(map(int, m.groups())) if m else None


class Win:
    def __init__(self, name, **env):
        self.name = name
        if not (WORK / name / "config.json").exists():
            quiet_config(name)
        self.p = Opened([], name, env_of(name, **env))
        ok = until(lambda: self.me(), 40, 0.5)
        if not ok:
            raise RuntimeError("no window: " + self.p.text()[-800:])
        time.sleep(2.5)
        dismiss(1)
        self.front()

    def me(self, title="Orbitdesk"):
        return next((w for w in windows(self.p.pid) if w[4][2] > 300 and (w[3] == title or not w[3])), None) or next((w for w in windows(self.p.pid) if w[4][2] > 300), None)

    def front(self):
        sh(["osascript", "-e", f'tell application "System Events" to set frontmost of (first process whose unix id is {self.p.pid}) to true'], 20, quiet=True)
        time.sleep(0.6)

    def box(self):
        from PIL import Image
        x, y, w, h = self.me()[4]
        return max(x, 0), max(y, 0), x + w, y + h

    def shot(self, name):
        return shot(name)

    def words(self):
        f = shot("look")
        im = image(f)
        b = self.box()
        return text_of(f, box=(b[0], b[1], min(b[2], im.width), min(b[3], im.height)))

    def find(self, phrase, nth=0, t=6):
        end = time.time() + t
        while True:
            f = shot("look")
            im = image(f)
            b = self.box()
            p = where(f, phrase, nth, box=(b[0], b[1], min(b[2], im.width), min(b[3], im.height)))
            if p or time.time() > end:
                return p
            time.sleep(0.4)

    def click_text(self, phrase, nth=0, wait=0.8, t=6, must=True):
        p = self.find(phrase, nth, t)
        if p:
            click_at(*p, wait=wait)
            return p
        shot(f"no-{re.sub(r'[^a-z]+', '-', phrase.lower())}")
        if must:
            raise RuntimeError(f"{phrase!r} isn't on the screen; it says: {self.words()[:600]}")
        return None

    def connect(self, hid, t=25):
        self.click_text("Home", wait=1.2)
        self.click_text("Enter Remote ID")
        type_text(hid, wait=0.8)
        since = len(self.p.text())
        key("return", 0.5)
        shot(f"connect-{self.name}-0")
        time.sleep(1)
        shot(f"connect-{self.name}-1")
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), 1.5) and self.find("Password Required", t=8):
            type_text(PW)
            shot(f"connect-{self.name}-password")
            key("return", 1)
            got = until(lambda: re.search(r"connected to", self.p.text()[since:]), 6)
            check(got, "Enter in the password window sends the password")
            if not got:
                b = self.find("Remember password", t=2)
                # White on orange, which the reader of words misses: below it, at the right.
                click_at(b[0] + 128, b[1] + 56, 2)
                shot("mac-password-ok")
        dismiss(2)
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), 4) and not self.find("Password Required", t=1):
            note(f"{self.name}: Return in the box for the ID did nothing, now the button", self.words()[:200])
            b = self.box()
            click_at(b[0] + 210, b[1] + 175, 2)
            shot(f"connect-{self.name}-button")
            if self.find("Password Required", t=4):
                type_text(PW)
                key("return", 1)
                if not until(lambda: re.search(r"connected to", self.p.text()[since:]), 6):
                    note(f"{self.name}: Return in the box for the password did nothing, now the button")
                    b = self.find("Remember password", t=2)
                    if b:
                        click_at(b[0] + 128, b[1] + 56, 2)
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), t):
            shot("not-connected")
            raise RuntimeError(f"no session with {hid}; the window says: {self.words()[:400]}; the log: {self.p.text()[since:][-400:]}")
        time.sleep(2)
        return True
