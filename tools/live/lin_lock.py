"""Row 66: "Lock the computer when the session ends", however it ends; and "Lock" where no program answers it."""
import getpass, signal
from live import *
from x11 import *

packages(*BASE, "libpam-systemd", "lightdm", "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-input-libinput", "xserver-xorg-legacy", "i3lock", "xss-lock")
H = {}
ME = getpass.getuser()
ASKED = WORK / "asked.txt"


@part
def begin():
    check(install_app(), "installed")
    server()
    b = WORK / "stubs"
    b.mkdir(exist_ok=True)
    for n in ("loginctl", "xdg-screensaver", "dm-tool"):
        (b / n).write_text(f"#!/bin/sh\necho \"$(date +%s.%N)\" {n} \"$@\" >> {ASKED}\n")
        (b / n).chmod(0o755)
    H["p"], H["id"] = host("host", DISPLAY=xvfb(81, "1280x800", wm=False), PATH=f"{b}:{os.environ['PATH']}", ORBITDESK_TEST_NO_REBOOT="1")
    on(":81", "xsetroot -solid '#306090'")
    H["vd"] = xvfb(82, "1200x800")


def asked():
    return ASKED.read_text().split("\n")[:-1] if ASKED.exists() else []


@part
def locked_however_the_session_ends():
    w = Win("visitor", H["vd"])
    w.connect(H["id"])
    w.tool("keyboard")
    w.shot("lock-end-menu")
    w.click_text("when the session ends")
    w.tool("keyboard")
    w.shot("lock-end-ticked")
    w.key("Escape")
    ASKED.write_text("")

    def ended(how, do, t=20, again=True):
        ASKED.write_text("")
        n, t0 = len(H["p"].text()), time.time()
        do()
        got = until(asked, t, 0.25)
        over = H["p"].text()[n:]
        check(bool(got), f"{how}: this computer is asked to lock", (got, f"{round(time.time() - t0, 1)} s", over[-300:]))

    ended("Disconnect pressed", lambda: w.tool("disconnect", wait=1))
    w.connect(H["id"])
    w.tool("keyboard")
    w.shot("lock-end-still-ticked")
    w.key("Escape")
    ended("the program asked to end (SIGTERM)", lambda: w.p.p.send_signal(signal.SIGTERM))
    w.p.kill()
    w = Win("visitor", H["vd"])
    w.connect(H["id"])
    ended("the visitor's program killed", w.p.kill, 60)
    w = Win("visitor", H["vd"])
    w.connect(H["id"])
    ended("the visitor's program hangs, as when the network goes", lambda: w.p.p.send_signal(signal.SIGSTOP), 170)
    note("the host's log then", H["p"].text()[-500:])
    w.p.p.send_signal(signal.SIGCONT)
    w.p.kill()
    w = Win("visitor", H["vd"])
    w.connect(H["id"])
    w.p.kill()
    # The control: without the tick nothing is locked.
    time.sleep(3)
    w = Win("visitor", H["vd"])
    w.connect(H["id"])
    w.tool("keyboard")
    w.click_text("when the session ends")
    ASKED.write_text("")
    w.tool("disconnect", wait=6)
    check(not asked(), "without the tick nothing is locked", asked())
    w.p.stop()
    H["p"].stop()


def signed_in():
    """lightdm signs this account in by itself on :0; gives the number of its session."""
    sh("sudo systemctl restart lightdm; sleep 9", 40)
    for l in sh("loginctl list-sessions --no-legend", quiet=True)[1].splitlines():
        if ME in l and "seat0" in l:
            return l.split()[0]


@part
def lock_in_a_desktop_without_a_locker():
    sh("sudo mkdir -p /etc/lightdm/lightdm.conf.d")
    (WORK / "auto.conf").write_text(f"[Seat:*]\nautologin-user={ME}\nautologin-user-timeout=0\nuser-session=openbox\nxserver-command=X -config dummy.conf -ac\n")
    sh(f"sudo cp {WORK}/auto.conf /etc/lightdm/lightdm.conf.d/50-auto.conf; sudo groupadd -f autologin; sudo gpasswd -a {ME} autologin; echo allowed_users=anybody | sudo tee /etc/X11/Xwrapper.config")
    xorg(50, wm=False)
    sh("sudo pkill Xorg; echo /usr/sbin/lightdm | sudo tee /etc/X11/default-display-manager", quiet=True)
    auto = pathlib.Path.home() / ".config/openbox/autostart"
    for locker in (False, True):
        what = "a desktop with a program that locks" if locker else "a desktop where no program locks"
        auto.parent.mkdir(parents=True, exist_ok=True)
        auto.write_text("xsetroot -solid '#306090'\n" + ("xss-lock -- i3lock -n -c 802020 &\n" if locker else ""))
        s = signed_in()
        if not check(s, f"{what}: signed in on :0", sh("loginctl list-sessions", quiet=True)[1]):
            return
        p, i = host(f"host-{int(locker)}", DISPLAY=":0", XDG_SESSION_ID=s, ORBITDESK_TEST_NO_REBOOT="1")
        v = visitor("v", i, "--action", "lock", "--wait", "4", "--snapshot", OUT / f"lock-{int(locker)}.png", log=f"v-lock-{int(locker)}")
        v.done(40)
        said = [l for l in v.text().splitlines() if "LockScreen" in l]
        locked = bool(sh("pgrep -x i3lock", quiet=True)[1].strip())
        hint = sh(f"loginctl show-session {s} -p LockedHint -p Type -p Active", quiet=True)[1].split()
        shot(f"lock-{int(locker)}-desktop", ":0")
        if locker:
            check(locked and any("done" in l for l in said), f"{what}: locked, and it says done", (said, locked, hint))
        else:
            check(not any("done" in l for l in said), f"{what}: it isn't said to be locked", (said, locked, hint))
        say(p.text()[-400:])
        p.stop()


if __name__ == "__main__":
    main()
