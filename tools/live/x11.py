"""X displays, and hands on them, for the checks on Linux."""
import os, pathlib, re, subprocess, time
from live import *


def packages(*names):
    sh("sudo apt-get update -qq && sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends " + " ".join(names) + " 2>&1 | tail -3", 400)


BASE = ["imagemagick", "xdotool", "xclip", "x11-utils", "x11-xserver-utils", "xinput", "openbox", "tesseract-ocr", "python3-pil", "mesa-vulkan-drivers", "libgl1-mesa-dri", "xterm", "dbus-x11", "fonts-dejavu-core"]


def install_app():
    """The packaged program, with what its package says it needs and nothing more."""
    deb = find("*.deb")
    code, out = sh(f"sudo apt-get install -y -qq --no-install-recommends {deb} 2>&1 | tail -5", 400)
    os.environ["LIVE_APP"] = "/usr/bin/orbitdesk"
    return code == 0 and os.path.exists("/usr/bin/orbitdesk")


def xvfb(n, size="1600x1000", wm=True):
    Proc(["Xvfb", f":{n}", "-screen", "0", f"{size}x24", "-nolisten", "tcp", "+extension", "RANDR", "+extension", "GLX"], f"xvfb{n}")
    d = f":{n}"
    until(lambda: on(d, "xdpyinfo", quiet=True)[0] == 0, 10)
    if wm:
        Proc(["openbox"], f"openbox{n}", dict(os.environ, DISPLAY=d))
        time.sleep(0.5)
    return d


def on(d, cmd, t=30, quiet=True):
    return sh(cmd, t, dict(os.environ, DISPLAY=d), quiet)


class Win:
    """The program with its window, on one X display."""

    def __init__(self, name, d, args=(), **env):
        self.name, self.d = name, d
        if not (WORK / name / "config.json").exists():
            quiet_config(name)
        self.p = Proc([app(), *args], name, env_of(name, DISPLAY=d, **env))
        self.id = until(lambda: self.find("Orbitdesk"), 30)
        if not self.id:
            raise RuntimeError("no window: " + self.p.text()[-800:])
        time.sleep(2.5)

    def find(self, title):
        code, out = on(self.d, ["xdotool", "search", "--onlyvisible", "--name", title])
        for w in reversed(out.split()):
            if w.isdigit():
                return w
        return None

    def geo(self, w=None):
        out = on(self.d, ["xdotool", "getwindowgeometry", "--shell", w or self.id])[1]
        g = dict(re.findall(r"(\w+)=(-?\d+)", out))
        return tuple(int(g[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))

    def shot(self, name):
        return shot(name, self.d)

    def front(self):
        on(self.d, ["xdotool", "windowactivate", "--sync", self.id])

    def click(self, x, y, button=1, wait=0.6):
        """A click at a place inside the window."""
        gx, gy, *_ = self.geo()
        self.at(gx + x, gy + y, button, wait)

    def at(self, x, y, button=1, wait=0.6):
        on(self.d, ["xdotool", "mousemove", str(int(x)), str(int(y))])
        time.sleep(0.15)
        on(self.d, ["xdotool", "click", str(button)])
        time.sleep(wait)

    def hover(self, x, y, wait=0.6):
        gx, gy, *_ = self.geo()
        on(self.d, ["xdotool", "mousemove", str(int(gx + x)), str(int(gy + y))])
        time.sleep(wait)

    def click_text(self, phrase, nth=0, wait=0.8, t=6, must=True):
        """A click on words read off the screen."""
        end = time.time() + t
        while True:
            f = self.shot("look")
            p = where(f, phrase, nth)
            if p:
                self.at(p[0], p[1], wait=wait)
                return p
            if time.time() > end:
                break
            time.sleep(0.4)
        self.shot(f"no-{re.sub(r'[^a-z]+', '-', phrase.lower())}")
        if must:
            raise RuntimeError(f"{phrase!r} isn't on the screen; it says: {text_of(f)[:600]}")
        return None

    def sees(self, phrase, t=5):
        """Whether words come onto the screen."""
        end = time.time() + t
        while True:
            f = self.shot("look")
            if where(f, phrase):
                return True
            if time.time() > end:
                return False
            time.sleep(0.4)

    def type(self, text, wait=0.3):
        on(self.d, ["xdotool", "type", "--delay", "25", text])
        time.sleep(wait)

    def key(self, *keys, wait=0.4):
        on(self.d, ["xdotool", "key", *keys])
        time.sleep(wait)
