"""Privacy mode when the screens change under it, as someone at the host's screen sees it; then a changed resolution after both programs are killed. Xorg with several outputs."""
from live import *
import x11
from x11 import *
import killed

packages(*BASE, "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-input-libinput", "python3-evdev", "xinput")
H = {}


@part
def begin():
    check(install_app(), "installed")
    note("program", sh("sha256sum prog/orbitdesk /usr/bin/orbitdesk; cat prog/version", quiet=True)[1] or sh("sha256sum /usr/bin/orbitdesk", quiet=True)[1])
    server()
    H["d"] = xorg(50)
    again()


def again():
    H["p"], H["id"] = host("host", DISPLAY=H["d"])


def lay(*outputs):
    """The displays, and a bright desktop under everything."""
    r = plug(H["d"], *outputs)
    on(H["d"], "xsetroot -solid '#30a060'")
    time.sleep(0.7)
    H["lay"] = outputs
    return r


def seen(name):
    """For each display, how much of what a person in front of it sees is black (100: all of it)."""
    f = shot(name, H["d"])
    im = image(f)
    out = {}
    for i, m, p in H["lay"]:
        w, h = map(int, m.split("x"))
        x, y = map(int, p.split("x"))
        s = im.crop((x, y, x + w, y + h)).resize((160, 90), 0)
        out[f"display {i + 1} ({m} at {p})"] = round(100 * sum(1 for c in s.getdata() if max(c[:3]) < 40) / (160 * 90))
    return out, im.size


def black(what, name):
    s, size = seen(name)
    return check(all(v >= 99 for v in s.values()), what, f"black, per cent: {s}; whole screen {size}")


CASES = [
    ("a display becomes larger (1280x720 to 1920x1080)", [(0, "1280x720", "0x0")], [(0, "1920x1080", "0x0")]),
    ("a second display is added on the right", [(0, "1920x1080", "0x0")], [(0, "1920x1080", "0x0"), (1, "1280x720", "1920x0")]),
    ("a display is moved from the right to below the other", [(0, "1920x1080", "0x0"), (1, "1280x720", "1920x0")], [(0, "1920x1080", "0x0"), (1, "1280x720", "0x1080")]),
    ("the two displays change places", [(0, "1920x1080", "0x0"), (1, "1280x720", "1920x0")], [(0, "1920x1080", "1280x0"), (1, "1280x720", "0x0")]),
    ("a display is taken away", [(0, "1920x1080", "0x0"), (1, "1280x720", "1920x0")], [(0, "1920x1080", "0x0")]),
]


@part
def covered():
    for k, (what, before, after) in enumerate(CASES):
        unplug(H["d"], 1)
        lay(*before)
        v = visitor("v", H["id"], "--privacy", "--wait", "14", log=f"v-cover{k}")
        if not check(v.wait_for("privacy mode on", 15), f"{k + 1}. privacy mode on", v.text()[-300:]):
            continue
        time.sleep(1)
        black(f"{k + 1}. before: every display is black", f"cover{k}-before")
        if len(after) < len(before):
            unplug(H["d"], 1)
        lay(*after)
        time.sleep(2)
        black(f"{k + 1}. {what}: every display is still black", f"cover{k}-after")
        v.done(40)
        time.sleep(1)
    unplug(H["d"], 1)


@part
def by_the_visitor_itself():
    """The visitor picks the larger size in its own session, as from the menu of displays."""
    lay((0, "1280x720", "0x0"))
    v = visitor("v", H["id"], "--privacy", "--resolution", "1920x1080", "--wait", "10", log="v-own")
    v.wait_for("privacy mode on", 15)
    until(lambda: size() == "1920x1080", 10)
    H["lay"] = [(0, "1920x1080", "0x0")]
    time.sleep(2)
    black("the visitor picks a larger resolution in its own session: the display is black", "cover-own")
    on(H["d"], "xwininfo -root -tree | grep -i -A1 'privacy'", quiet=False)
    v.done(40)
    H["lay"] = [(0, "1280x720", "0x0")]


def size():
    return on(H["d"], "xrandr | grep '\\*' | awk '{print $1}'")[1].strip()


@part
def resolution_left():
    lay((0, "1920x1080", "0x0"))
    for who in ("visitor", "host", "both"):
        v = visitor("v", H["id"], "--resolution", "1280x720", "--wait", "60", log=f"v-res-{who}")
        if not check(until(lambda: size() == "1280x720", 12), f"{who} killed: the resolution was changed before", size()):
            v.kill()
            continue
        if who in ("host", "both"):
            H["p"].kill()
        if who in ("visitor", "both"):
            v.kill()
        check(until(lambda: size() == "1920x1080", 25), f"{who} killed: the resolution is put back", f"{size()} after 25 s")
        v.kill()
        if who != "visitor":
            again()
            check(until(lambda: size() == "1920x1080", 10), f"{who} killed: put back at the host's next start", size())
            w = visitor("v", H["id"], "--wait", "2", log=f"v-res-{who}-next")
            w.done(40)
            time.sleep(2)
            note(f"{who} killed: after the next start and one more session", size())
        on(H["d"], "xrandr --output DUMMY0 --mode 1920x1080")
        time.sleep(1)


def off():
    """Devices of the kernel that are switched off."""
    out = []
    for i in on(H["d"], "xinput list --id-only")[1].split():
        i = i.strip("~∼")
        name = on(H["d"], f"xinput list --name-only {i}")[1].strip()
        if re.search(r"Device Enabled \(\d+\):\s+0", on(H["d"], f"xinput list-props {i}")[1]):
            out.append(f"{i} {name}")
    return out


@part
def input_left():
    """Blocked input when programs are killed, and after the next start."""
    note("switched off before", off())
    before = set(off())
    for who in ("visitor", "host", "both"):
        v = visitor("v", H["id"], "--action", "block-input", "--wait", "60", log=f"v-block-{who}")
        v.wait_for("BlockInputOn done", 15)
        if not check(until(lambda: set(off()) - before, 5), f"{who} killed: the input was blocked before", off()):
            v.kill()
            continue
        if who in ("host", "both"):
            H["p"].kill()
        if who in ("visitor", "both"):
            v.kill()
        check(until(lambda: set(off()) <= before, 30, 1), f"{who} killed: mouse and keyboard work again", off())
        v.kill()
        if who != "visitor":
            again()
            check(until(lambda: set(off()) <= before, 10, 1), f"{who} killed: they work again at the latest when the host has started again", off())
        on(H["d"], "for i in $(xinput list --id-only | tr -dc \"0-9\\n\"); do xinput enable $i; done")


def down():
    """Keys that the host computer believes to be held."""
    out = []
    for i in on(H["d"], "xinput list --id-only")[1].split():
        out += re.findall(r"key\[(\d+)\]=down", on(H["d"], f"xinput query-state {i.strip(chr(126) + chr(8764))}")[1])
    return sorted(set(out))


@part
def held_key():
    """The visitor holds a key in its window while a program is killed."""
    d = xvfb(51)
    quiet_config("vw", default_password=PW)
    for who in ("nobody", "visitor", "host"):
        w = Win("vw", d)
        w.connect(H["id"])
        x, y, W_, H_ = w.geo()
        w.click(W_ // 2, H_ // 2 + 60, wait=1)
        on(d, "xdotool keydown Left")
        time.sleep(1)
        if not check(until(down, 5), f"{who} killed: the key is held on the host", (down(), on(H["d"], "for i in $(xinput list --id-only | tr -dc '0-9\\n'); do xinput query-state $i | grep -B40 down | head -3; done")[1][:400])):
            w.shot(f"held-{who}")
            on(d, "xdotool keyup Left")
            w.p.kill()
            continue
        if who == "host":
            H["p"].kill()
        elif who == "visitor":
            w.p.kill()
        if who != "nobody":
            check(until(lambda: not down(), 30, 1), f"{who} killed: the key is let go though nobody released it", down())
        on(d, "xdotool keyup Left")
        check(until(lambda: not down(), 5, 1), f"{who} killed, released: the key is let go", down())
        w.p.kill()
        if who == "host":
            again()
            check(until(lambda: not down(), 10, 1), "host killed: the key is let go at the latest when the host has started again", down())


@part
def a_file_halfway():
    killed.file_halfway(H, again)


if __name__ == "__main__":
    # A person's own mouse and keyboard, made in the kernel, before the X server starts.
    sh("sudo modprobe uinput; sudo chmod 666 /dev/uinput")
    HANDS = subprocess.Popen(["/usr/bin/python3", str(ROOT / "tools/live/hands.py")], stdin=subprocess.PIPE)
    time.sleep(2)
    main()
