"""Hands on the windows of a throwaway Mac."""
from live import *

BUNDLE = "io.github.fablepeak.orbitdesk"
APPDIR = pathlib.Path("/Applications/Orbitdesk.app")


def tools():
    sh("brew install -q cliclick tesseract 2>&1 | tail -3", 600)
    sh("python3 -m pip install -q --break-system-packages pillow 2>&1 | tail -1", 300)


def install_app():
    """The packaged program in /Applications, as a person puts it there."""
    z = find("*.zip")
    sh(f"rm -rf {APPDIR}; ditto -x -k {z} /Applications; ls -la /Applications/Orbitdesk.app/Contents; codesign -dv {APPDIR} 2>&1 | head -5; spctl -a -vv {APPDIR} 2>&1 | head -3")
    os.environ["LIVE_APP"] = str(APPDIR / "Contents/MacOS/orbitdesk")
    return (APPDIR / "Contents/MacOS/orbitdesk").exists()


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


def key(k, wait=0.4):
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
        self.p = Proc([app()], name, env_of(name, **env))
        ok = until(lambda: self.me(), 40, 0.5)
        if not ok:
            raise RuntimeError("no window: " + self.p.text()[-800:])
        time.sleep(2.5)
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
        type_text(hid)
        since = len(self.p.text())
        key("return", 1)
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), 1.5) and self.find("Password Required", t=8):
            type_text(PW)
            key("return", 1)
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), t):
            shot("not-connected")
            raise RuntimeError(f"no session with {hid}; the window says: {self.words()[:400]}; the log: {self.p.text()[since:][-400:]}")
        time.sleep(2)
        return True
