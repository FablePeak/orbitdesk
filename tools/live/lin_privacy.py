"""Privacy mode and the actions on an X11 desktop, and that each is undone whichever way a session ends."""
from live import *
import x11
from x11 import *

packages(*BASE, "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-input-libinput", "python3-evdev")
H = {}


def black(f):
    """A black screen, but for the one line of words in its middle."""
    (r, g, b), _ = mostly(f)
    return r + g + b < 6


def desk(d):
    """Something to see and to type into."""
    on(d, "xsetroot -solid '#3060a0'")
    Proc(["xterm", "-geometry", "100x30+200+150", "-bg", "white", "-fg", "black", "-fa", "DejaVu Sans Mono", "-fs", "14", "-T", "target"], "xterm" + d[1:], dict(os.environ, DISPLAY=d))
    time.sleep(1.5)


@part
def begin():
    check(install_app(), "installed")
    server()
    H["d"] = xorg(50)
    desk(H["d"])
    H["p"], H["id"] = host("host", DISPLAY=H["d"])
    shot("priv-before", H["d"])


def screen_back(what, t=15):
    t0 = time.time()
    ok = until(lambda: not black(shot("now", H["d"])), t)
    return check(ok, f"{what}: the screen is back", f"{round(time.time() - t0, 1)} s")


def go_black(v, t=12):
    v.wait_for("privacy mode on", t)
    return until(lambda: black(shot("now", H["d"])), 4)


def again():
    """The host once more, after it was killed."""
    H["p"], i = host("host", DISPLAY=H["d"])
    assert i == H["id"]


@part
def privacy_ends_with_the_session():
    v = visitor("v", H["id"], "--privacy", "--wait", "8", "--snapshot", OUT / "priv-seen-by-visitor.png")
    check(go_black(v), "privacy mode turns the screen black", mostly(shot("priv-on", H["d"])))
    v.done(40)
    f = OUT / "priv-seen-by-visitor.png"
    check(f.exists() and not black(f) and mostly(f)[1] > 5, "the visitor still sees the desktop", mostly(f) if f.exists() else v.text()[-400:])
    screen_back("the session ended")


@part
def privacy_visitor_killed():
    v = visitor("v", H["id"], "--privacy", "--wait", "60")
    check(go_black(v), "black again")
    v.kill()
    screen_back("the visitor's program killed", 30)


@part
def privacy_host_killed():
    v = visitor("v", H["id"], "--privacy", "--wait", "60")
    check(go_black(v), "black again")
    H["p"].kill()
    screen_back("the host's program killed", 30)
    v.kill()
    again()


@part
def privacy_visitor_hangs():
    """The visitor's computer falls asleep: its program stops answering without a word."""
    v = visitor("v", H["id"], "--privacy", "--wait", "400")
    check(go_black(v), "black again")
    os.kill(v.pid, signal.SIGSTOP)
    t0 = time.time()
    ok = until(lambda: not black(shot("now", H["d"])), 200, 2)
    note("the visitor's program hangs (as when its computer sleeps)", f"screen back after {round(time.time() - t0)} s" if ok else "the screen is still black after 200 s")
    os.kill(v.pid, signal.SIGCONT)
    v.kill()
    screen_back("and killed after that", 30)


@part
def privacy_bigger_screen():
    """The visitor makes the screen bigger while it is black."""
    on(H["d"], "xrandr -s 1280x720 || xrandr --output DUMMY0 --mode 1280x720")
    time.sleep(1)
    note("screen", on(H["d"], "xdpyinfo | grep dimensions")[1])
    v = visitor("v", H["id"], "--privacy", "--wait", "30")
    check(go_black(v), "black at 1280x720")
    on(H["d"], "xrandr --output DUMMY0 --mode 1920x1080")
    time.sleep(3)
    f = shot("priv-bigger", H["d"])
    im = image(f)
    right = mostly(f, (1300, 0, im.width, im.height)) if im.width > 1400 else None
    check(right is None or sum(right[0]) < 6, "the whole of a screen that became bigger is black", f"{im.size}, right of x=1300: {right}")
    v.kill()
    screen_back("after that")


@part
def permission_taken_back():
    v = visitor("v", H["id"], "--privacy", "--wait", "12", "--action", "block-input")
    check(go_black(v), "privacy and blocked input in one session")
    v.done(40)
    screen_back("the session with both ended")
    check(devices_on(), "and the input devices are on", devices())


def devices():
    return on(H["d"], "for i in $(xinput list --id-only); do xinput list --name-only $i | tr '\\n' ' '; xinput list-props $i | grep 'Device Enabled'; done")[1]


def devices_on():
    """Every device of the person here is on."""
    l = [x for x in devices().splitlines() if "Device Enabled" in x and "Virtual core" not in x]
    return bool(l) and all(x.strip().endswith("1") for x in l)


def devices_off():
    l = [x for x in devices().splitlines() if "Live" in x]
    return bool(l) and all(x.strip().endswith("0") for x in l)


def pointer():
    m = re.search(r"x:(\d+) y:(\d+)", on(H["d"], "xdotool getmouselocation")[1])
    return tuple(map(int, m.groups()))


def person_moves():
    """The person's own mouse, from the kernel up."""
    a = pointer()
    HANDS.stdin.write(b"move\n")
    HANDS.stdin.flush()
    time.sleep(0.7)
    return pointer() != a


@part
def block_input():
    note("devices", devices())
    check(person_moves(), "the person's mouse moves the pointer before")
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "8")
    check(v.wait_for("BlockInputOn done", 15), "the visitor blocks the mouse and keyboard", v.text()[-300:])
    check(devices_off(), "the devices are off", devices())
    check(not person_moves(), "the person's mouse does nothing now")
    m = visitor("v2", H["id"], "--move", "700,500", "--wait", "1", "--snapshot", OUT / "block-visitor.png")
    m.done(30)
    check(pointer() == (700, 500), "a visitor's own mouse still works", pointer())
    v.done(40)
    time.sleep(1)
    check(devices_on() and person_moves(), "after the session the person's mouse works again", devices())


@part
def block_input_visitor_killed():
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "60")
    v.wait_for("BlockInputOn done", 15)
    check(devices_off(), "blocked")
    v.kill()
    check(until(devices_on, 30, 1) and person_moves(), "the visitor's program killed: the mouse and keyboard work again", devices())


@part
def block_input_host_killed():
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "60")
    v.wait_for("BlockInputOn done", 15)
    check(devices_off(), "blocked")
    H["p"].kill()
    ok = until(devices_on, 20, 1)
    check(ok and person_moves(), "the host's program killed: the mouse and keyboard work again", devices())
    v.kill()
    again()
    time.sleep(3)
    note("after the host starts again", "on" if devices_on() else "still off: " + devices())
    on(H["d"], "for i in $(xinput list --id-only); do xinput enable $i; done")


@part
def resolution():
    size = lambda: on(H["d"], "xrandr | grep '\\*' | awk '{print $1}'")[1].strip()
    a = size()
    v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "6")
    check(until(lambda: size() == "1280x720", 10), "the visitor changes the resolution", size())
    v.done(40)
    check(until(lambda: size() == a, 8), "put back when the session ends", size())
    v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "60")
    until(lambda: size() == "1280x720", 10)
    v.kill()
    check(until(lambda: size() == a, 20), "put back when the visitor's program is killed", size())
    v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "60")
    until(lambda: size() == "1280x720", 10)
    H["p"].kill()
    check(until(lambda: size() == a, 10), "put back when the host's program is killed", size())
    v.kill()
    again()
    time.sleep(3)
    note("resolution after the host starts again", size())
    on(H["d"], f"xrandr --output DUMMY0 --mode {a}")


@part
def lock_and_restart():
    """Lock goes to the desktop's own locker; restart shows the way only."""
    v = visitor("v", H["id"], "--action", "lock", "--wait", "1")
    v.done(30)
    note("lock with no locker in this session", v.text()[-500:])
    H["p"].stop()
    H["p"], _ = host("host", DISPLAY=H["d"], ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--action", "restart", "--wait", "1")
    v.done(30)
    check("Restart done" in v.text() and "would restart" in H["p"].text(), "restart is asked for", v.text()[-200:])
    v = visitor("v", H["id"], "--action", "elevate", "--wait", "1")
    v.done(30)
    note("elevation on Linux", v.text()[-200:])


HANDS = None


@part
def end():
    say(H["p"].text()[-3000:])


if __name__ == "__main__":
    sh("sudo modprobe uinput; sudo chmod 666 /dev/uinput")
    HANDS = subprocess.Popen(["/usr/bin/python3", str(ROOT / "tools/live/hands.py")], stdin=subprocess.PIPE)
    time.sleep(2)
    main()
