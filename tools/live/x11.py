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


def xorg(n, wm=True):
    """A real X server with outputs that can be plugged, sized and placed, and the devices of the kernel. Output DUMMY0 is 1920x1080."""
    conf = f"""Section "Device"
  Identifier "d"
  Driver "dummy"
  VideoRam 256000
EndSection
Section "Monitor"
  Identifier "m"
  HorizSync 5.0-1000.0
  VertRefresh 5.0-200.0
EndSection
Section "Screen"
  Identifier "s"
  Device "d"
  Monitor "m"
  DefaultDepth 24
  SubSection "Display"
    Depth 24
    Virtual 5000 3000
    Modes "1920x1080" "1600x900" "1280x1024" "1280x720" "1024x768"
  EndSubSection
EndSection
"""
    (WORK / "dummy.conf").write_text(conf)
    sh(f"sudo cp {WORK}/dummy.conf /etc/X11/dummy.conf", quiet=True)
    d = f":{n}"
    Proc(["sudo", "Xorg", d, "-config", "dummy.conf", "-noreset", "-nolisten", "tcp", "-ac", "vt7"], f"xorg{n}")
    if not until(lambda: on(d, "xdpyinfo")[0] == 0, 15):
        raise RuntimeError("no X server: " + (OUT / f"xorg{n}.log").read_text()[-600:])
    on(d, "xrandr --output DUMMY0 --mode 1920x1080 --pos 0x0 --primary")
    if wm:
        Proc(["openbox"], f"openbox{n}", dict(os.environ, DISPLAY=d))
        time.sleep(0.5)
    return d


def plug(d, *outputs):
    """Outputs as (number, mode, position): the others are unplugged."""
    cmd = ["xrandr"]
    for i, mode, pos in outputs:
        if i:
            on(d, f"xrandr --addmode DUMMY{i} {mode}")
        cmd += ["--output", f"DUMMY{i}", "--mode", mode, "--pos", pos]
    r = on(d, cmd, quiet=False)
    time.sleep(1)
    return r


def unplug(d, i):
    on(d, f"xrandr --output DUMMY{i} --off; for m in $(xrandr | sed -n '/^DUMMY{i} /,/^DUMMY/p' | grep '^ ' | awk '{{print $1}}' | sort -u); do xrandr --delmode DUMMY{i} $m; done")
    time.sleep(1)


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
        # Not xdotool's own answer: it counts the window manager's frame twice.
        out = on(self.d, ["xwininfo", "-id", w or self.id])[1]
        return tuple(int(re.search(k + r":\s+(-?\d+)", out).group(1)) for k in ("Absolute upper-left X", "Absolute upper-left Y", "Width", "Height"))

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

    # --- the program's own places (window 1120x720) ---
    def home(self):
        self.click(36, 96, wait=1)

    def connect(self, hid, pw=PW, t=20):
        """Types the other computer's ID on Home and connects; the password comes from the settings."""
        self.home()
        self.enter(hid)
        since = len(self.p.text())
        self.key("Return", wait=1)
        # The password is asked for: one in the settings goes only to a computer seen before.
        self.password(since, pw)
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), t):
            self.shot("not-connected")
            raise RuntimeError(f"no session with {hid}; the window says: {text_of(self.shot('look'))[:400]}; the log: {self.p.text()[since:][-400:]}")
        until(lambda: re.search(r"session|input|display", self.p.text()[since:]), 2)
        time.sleep(2.5)
        return True

    def password(self, since, pw=PW):
        """Answers the question for the password, when it comes."""
        if not until(lambda: re.search(r"connected to", self.p.text()[since:]), 1.5) and self.sees("Password Required", 8):
            self.type(pw)
            self.key("Return", wait=1)

    def enter(self, hid):
        """An ID into the box on Home, in place of what is there."""
        self.click(243, 131)
        self.key("ctrl+a", "BackSpace", wait=0.2)
        self.type(hid)

    def more_ways(self):
        """The arrow right of Connect."""
        self.click(352, 190, wait=0.9)

    TOOLS = ["displays", "picture", "keyboard", "call", "sound", "record", "privacy", "actions", "chat", "files", "pin", "disconnect"]

    def tool(self, which, without=(), wait=0.8):
        """A button of the session's bar."""
        have = [t for t in self.TOOLS if t not in without]
        W = self.geo()[2]
        x = self.bar_middle(W) + (have.index(which) - (len(have) - 1) / 2) * 46
        self.click(x, 98, wait=wait)

    def bar_middle(self, W):
        return 72 + (W - 72) / 2

    def menu(self, tool, entry, without=(), wait=0.8):
        self.tool(tool, without)
        return self.click_text(entry, wait=wait)
