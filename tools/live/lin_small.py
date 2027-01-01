"""The five small things of the last round again: names and this computer's screen, a recording without a picture, Escape in the chat, files' times."""
import datetime, signal
from live import *
from x11 import *

packages(*BASE)
H = {}
NAMES = ["Office PC", "Studio Mac", "Reception", "Warehouse 2", "Accounts", "Server room", "Design lab", "Meeting room"]


@part
def begin():
    check(install_app(), "installed")
    server()
    d = H["hd"] = xvfb(81, "1280x800", wm=False)
    on(d, "xsetroot -solid '#306090'")
    H["typed"] = WORK / "typed.txt"
    Proc(["xterm", "-geometry", "80x20+100+100", "-e", f"stty -icanon min 1; cat > {H['typed']}"], "xterm", dict(os.environ, DISPLAY=d))
    time.sleep(1.5)
    w = on(d, ["xdotool", "search", "--onlyvisible", "--class", "xterm"])[1].split()[-1]
    on(d, ["xdotool", "windowfocus", w])
    # Halfway round the world from the visitor.
    H["p"], H["id"] = host("host", DISPLAY=d, TZ="America/New_York")


@part
def names_and_this_computers_screen():
    """Eight computers on the plate, each of them in front once."""
    quiet_config("plate")
    now_ = int(time.time())
    change_config("plate", peers={str(100000001 + i): dict(alias=n, hostname=n, username="", os="windows", favorite=False, last=now_ - 60 * i) for i, n in enumerate(NAMES)}, recent=[str(100000001 + i) for i in range(8)])
    w = Win("plate", xvfb(82, "1200x800"))
    time.sleep(2)
    w.shot("plate-0")
    # The card of the one in front says its number.
    front = lambda f: (re.search(r"100\s?000\s?00(\d)", text_of(f)) or [None, None])[1]
    names_work, picked = {}, {}
    for i, n in enumerate(NAMES[1:] + NAMES[:1]):
        me = str(NAMES.index(n) + 1)
        p = where(w.shot("look"), n)
        if not p:
            note(f"{n} isn't in sight", [m for m in NAMES if where(w.shot("look"), m)])
            continue
        w.at(*p, wait=2.2)
        names_work[n] = front(w.shot(f"plate-{me}-by-name")) == me
        for up in (40, 55, 25, 75):
            if front(w.shot("look")) == me:
                break
            # The computer itself stands above its name.
            w.at(p[0], p[1] - up, wait=2.2)
        picked[n] = front(w.shot(f"plate-{me}-in-front")) == me
    # Where does a click on one at the back reach it? Down its middle, from above it to its name.
    for n in ("Server room", "Accounts", "Warehouse 2"):
        p = where(w.shot("look"), n)
        if not p:
            continue
        me, got = str(NAMES.index(n) + 1), []
        for up in range(110, -11, -10):
            w.at(p[0], p[1] - up, wait=1.5)
            got.append((up, front(w.shot("look"))))
            if got[-1][1] == me:
                break
        note(f"clicks above the name {n} ({me}), at {p}: how far above, and who is in front then", got)
        shot_ = w.shot(f"plate-grid-{me}")
    check(len(picked) >= 5 and sum(picked.values()) >= len(picked) - 1, "a click on a computer brings it to the front", picked)
    check(all(names_work.values()), "a click on a computer's name does so too", names_work)
    w.p.stop()


@part
def recording_without_a_picture():
    """The host's screen server stands still, so no picture ever comes."""
    x = next(p for p in Proc.all if p.path.name == "xvfb81.log")
    rec = WORK / "rec-v"
    v = visitor("v", H["id"], "--record", "--wait", "3", log="v-rec-ok")
    c = v.done(60)
    check(c == 0 and list(rec.glob("*")), "with a picture: a recording", (c, v.text()[-250:]))
    for f in rec.glob("*"):
        f.unlink()
    x.p.send_signal(signal.SIGSTOP)
    v = visitor("v", H["id"], "--record", "--wait", "3", log="v-rec-none")
    c = v.done(60)
    x.p.send_signal(signal.SIGCONT)
    t = v.text()
    check(c not in (0, None) and "recording saved" not in t, "without a picture: it says so and ends with an error, and doesn't claim a file", (c, t[-400:]))
    check(not list(rec.glob("*")), "and there is no file", list(rec.glob("*")))


@part
def restart_and_lock():
    """What the program asks the system for, caught on its way."""
    b = WORK / "stubs"
    b.mkdir(exist_ok=True)
    for n in ("systemctl", "loginctl", "xdg-screensaver"):
        (b / n).write_text(f"#!/bin/sh\necho {n} \"$@\" >> {WORK}/asked.txt\n")
        (b / n).chmod(0o755)
    e = dict(DISPLAY=H["hd"], PATH=f"{b}:{os.environ['PATH']}", ORBITDESK_TEST_NO_REBOOT="")
    p, i = host("host-stubs", **e)
    for a in ("restart", "lock"):
        (WORK / "asked.txt").write_text("")
        v = visitor("v", i, "--action", a, "--wait", "2", log=f"v-{a}")
        v.done(40)
        t = (WORK / "asked.txt").read_text()
        check(("reboot" if a == "restart" else "lock") in t, f"{a}: the system is asked", (t, v.text()[-200:]))
    p.stop()


@part
def escape_in_the_chat():
    quiet_config("visitor", default_password=PW)
    w = H["w"] = Win("visitor", xvfb(83))
    check(w.connect(H["id"]), "connected")
    time.sleep(2)
    got = lambda: H["typed"].read_text() if H["typed"].exists() else ""
    w.click(600, 400, wait=0.5)
    w.type("before ")
    check(until(lambda: "before" in got(), 5), "typing goes to the other computer", got())
    w.tool("chat", wait=1)
    w.click(942, 680, wait=0.5)
    w.type("in the chat")
    f = w.shot("small-chat")
    check("in the chat" not in got() and where(f, "in the chat"), "the chat's box has the keyboard", got())
    w.key("Escape", wait=0.6)
    w.type("x y after ")
    f = w.shot("small-chat-escape")
    check(until(lambda: "x y after" in got(), 5), "after Escape typing goes to the other computer", got())
    check(where(f, "in the chat"), "the chat stays open with what was written", text_of(f)[:300])
    w.tool("disconnect", wait=2)
    w.p.stop()


@part
def files_times():
    """The same moment in both panes, on the visitor's clock."""
    d = pathlib.Path.home() / "aa-times"
    d.mkdir(exist_ok=True)
    f = d / "moment.txt"
    f.write_text("x")
    at = datetime.datetime(2026, 7, 4, 20, 15, tzinfo=datetime.timezone.utc).timestamp()
    os.utime(f, (at, at))
    w = Win("visitor", xvfb(84), TZ="Asia/Tokyo")
    w.home()
    w.enter(H["id"])
    w.more_ways()
    n = len(w.p.text())
    w.click_text("Transfer file", wait=1)
    w.password(n)
    time.sleep(4)
    w.shot("small-files")
    for _ in range(2):
        p = w.click_text("aa-times", must=False, nth=_, wait=0.2)
        if p:
            on(w.d, ["xdotool", "click", "--repeat", "2", "--delay", "80", "1"])
            time.sleep(1.5)
    g = w.shot("small-files-in")
    t = text_of(g, scale=3)
    check("05:15" in t and "20:15" not in t and "16:15" not in t, "a file of 20:15 UTC shows 05:15 on a computer in Tokyo", re.findall(r"20\d\d-\d\d-\d\d|\d\d:\d\d", t))
    w.p.stop()


if __name__ == "__main__":
    main()
