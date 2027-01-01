"""What the visitor still holds when the program that shares the computer quits: keys and buttons have to be let go. The ways a person meets it: Ctrl+C in the terminal that runs `orbitdesk host`, sent by the visitor themselves; Command+Q (Mac) sent to Orbitdesk's own window; Quit in the icon's menu; told to end from outside. And Disconnect and a cut connection, which worked already."""
import signal
import live
from live import *
if WIN:
    from win32 import *
elif MAC:
    from mac import *
else:
    import x11
    from x11 import *
if WIN:
    # A runner starts this script with Ctrl+C switched off, and a terminal opened from here would inherit that.
    C.WinDLL("kernel32").SetConsoleCtrlHandler(None, False)
H, PORT = {}, 21811
HANDS = ROOT / "tools/live/hands/target/release" / ("hands.exe" if WIN else "hands")
NAMES = ("shift", "ctrl", "cmd", "c", "q", "left")


def held():
    """Which of these this computer takes for pressed right now."""
    if WIN:
        vk = dict(shift=0x10, ctrl=0x11, cmd=0x5B, c=0x43, q=0x51, left=0x01)
        return {n for n, k in vk.items() if u.GetAsyncKeyState(k) & 0x8000}
    if MAC:
        js = "ObjC.import('Cocoa'); ObjC.import('CoreGraphics'); JSON.stringify([$.CGEventSourceKeyState(0,56),$.CGEventSourceKeyState(0,59),$.CGEventSourceKeyState(0,55),$.CGEventSourceKeyState(0,8),$.CGEventSourceKeyState(0,12),($.NSEvent.pressedMouseButtons&1)==1,Number($.CGEventSourceFlagsState(0))])"
        r = json.loads(sh(["osascript", "-l", "JavaScript", "-e", js], 20, quiet=True)[1].strip().splitlines()[-1])
        s = {n for n, on_ in zip(NAMES, r) if on_}
        return s | {n for n, bit in (("shift", 0x20000), ("ctrl", 0x40000), ("cmd", 0x100000)) if int(r[6]) & bit}
    got = set()
    codes = {"50": "shift", "37": "ctrl", "133": "cmd", "54": "c", "24": "q"}
    for i in re.findall(r"\d+", on(H["d"], "xinput list --id-only", quiet=True)[1]):
        t = on(H["d"], f"xinput query-state {i}", quiet=True)[1]
        got |= {codes.get(k, f"key {k}") for k in re.findall(r"key\[(\d+)\]=down", t)} | ({"left"} if "button[1]=down" in t else set())
    return got


def let_go():
    """By the person at this computer, so that the next case starts clean."""
    if WIN:
        send(key_event(0x10, 0, 2), key_event(0x11, 0, 2), key_event(0x5B, 0, 2), key_event(0x43, 0, 2), key_event(0x51, 0, 2), mouse_event(4))
    elif MAC:
        sh(["cliclick", "ku:cmd,ctrl,shift", "c:30,500"], 20, quiet=True)
        for k in (55, 59, 56, 8, 12):
            sh(["osascript", "-l", "JavaScript", "-e", f"ObjC.import('CoreGraphics'); var e=$.CGEventCreateKeyboardEvent($(), {k}, false); $.CGEventSetFlags(e, 0); $.CGEventPost(0, e)"], 20, quiet=True)
    else:
        on(H["d"], "xdotool keyup shift ctrl super c q mouseup 1", quiet=True)
    time.sleep(0.5)


class Hands:
    n = 0

    def __init__(self):
        Hands.n += 1
        self.f = OUT / f"hands-{Hands.n}.log"
        self.p = subprocess.Popen([str(HANDS), f"127.0.0.1:{PORT}", PW], stdin=subprocess.PIPE, stdout=open(self.f, "wb"), stderr=subprocess.STDOUT)
        if not until(lambda: re.search(r"^picture ", self.f.read_text(errors="replace"), re.M), 30, 0.2):
            raise RuntimeError("no picture: " + self.f.read_text(errors="replace")[-400:])
        time.sleep(1)

    def do(self, *lines, wait=0.4):
        try:
            self.p.stdin.write("".join(l + "\n" for l in lines).encode())
            self.p.stdin.flush()
        except OSError:
            say("the session is gone:", lines)
        time.sleep(wait)


@part
def begin():
    if WIN:
        set_resolution(1920, 1080)
        tesseract()
    elif MAC:
        tools()
        check(install_app(), "installed")
        allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent")
        # The host in a terminal acts with the terminal's rights.
        for s in ("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent"):
            sh(["sudo", "sqlite3", "/Library/Application Support/com.apple.TCC/TCC.db", f"INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, flags) VALUES ('kTCCService{s}', 'com.apple.Terminal', 0, 2, 4, 1, 0)"], quiet=True)
        sh("sudo killall tccd", quiet=True)
    else:
        packages(*BASE)
        check(install_app(), "installed")
        H["d"] = xvfb(93, "1440x900")
    if os.environ.get("LIVE_HOST_012"):
        # The released 0.1.2 shares the computer, as proof of how it was.
        live.APP = old_program()
        os.environ["LIVE_APP"] = live.APP
        note("the host is", live.APP)
    c = sh(f"cargo build --release --manifest-path {(ROOT / 'tools/live/hands/Cargo.toml').as_posix()}", 500)
    check(c[0] == 0 and HANDS.exists(), "the visitor's hands are built", c[1][-300:])
    server()
    check(not held(), "nothing is held at the start (the check itself works)", held())


def env(name):
    if not (WORK / name / "config.json").exists():
        quiet_config(name, direct_access=True, direct_port=PORT)
    return dict(ORBITDESK_TEST_NO_REBOOT="1", **({} if WIN or MAC else dict(DISPLAY=H["d"])))


def listening():
    import socket
    try:
        socket.create_connection(("127.0.0.1", PORT), 1).close()
        return True
    except OSError:
        return False


def command():
    e = env("command")
    if WIN:
        # A group of its own, so that Ctrl+Break reaches it and not this script.
        log = open(OUT / "command.log", "ab")
        p = subprocess.Popen([app(), "host"], stdout=log, stderr=log, stdin=subprocess.DEVNULL, env=env_of("command", **e), creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
        H["pid"], H["alive"] = p.pid, lambda: p.poll() is None
    else:
        p, _ = host("command", **e)
        H["pid"], H["alive"] = p.pid, p.alive


def pids():
    if WIN:
        return {int(x) for x in re.findall(r"\d+", ps("(Get-Process orbitdesk -ErrorAction SilentlyContinue).Id -join ' '", quiet=True)[1])}
    return {int(x) for x in subprocess.run(["pgrep", "-f", "orbitdesk host"], capture_output=True, text=True).stdout.split()}


def terminal():
    """`orbitdesk host` in a terminal window, in front."""
    e, before = env("terminal"), pids()
    full = env_of("terminal", **e)
    if WIN:
        subprocess.Popen(f'cmd.exe /k title held-terminal & "{app()}" host', env=full, creationflags=subprocess.CREATE_NEW_CONSOLE)
    elif MAC:
        f = WORK / "host.command"
        f.write_text("#!/bin/sh\n" + "".join(f"export {k}='{v}'\n" for k, v in full.items() if k.startswith("ORBITDESK") or k == "RUST_LOG") + f"'{app()}' host\n")
        f.chmod(0o755)
        sh(["open", "-a", "Terminal", str(f)])
    else:
        Proc(["xterm", "-geometry", "100x30+200+150", "-T", "held-terminal", "-e", f"{app()} host; sleep 60"], "xterm", full)
    until(listening, 40, 0.5)
    time.sleep(2)
    if MAC:
        # macOS asks about the terminal's own look at the screen once somebody looks, and its question takes the keys.
        h = Hands()
        dismiss(6)
        h.do("bye", wait=2)
        h.p.kill()
        dismiss(2)
        sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "Terminal" to true'], 20, quiet=True)
    elif WIN:
        t = until(lambda: next((w for w in windows() if "held-terminal" in w[3]), None), 10, 0.5)
        say("the terminal's window:", t)
        if t:
            u.SetWindowPos(W.HWND(t[0]), None, 0, 0, 0, 0, 0x5)
    now = pids() - before
    H["pid"] = max(now) if now else None
    H["alive"] = listening


def window():
    e = env("window")
    H["w"] = Win("window", **e) if WIN or MAC else Win("window", H["d"], ORBITDESK_TEST_NO_REBOOT="1")
    H["pid"], H["alive"] = H["w"].p.pid, H["w"].p.alive


def case(kind, what, hold, end, limit=15):
    """`hold`: the visitor's lines; what they press stays pressed, as with a hand that hasn't let go yet."""
    let_go()
    globals()[kind]()
    if not check(until(listening, 40, 0.5), f"{what}: the host takes visitors by address"):
        return
    want = {l.split()[1] for l in hold if l.startswith(("key", "down"))} - {l.split()[1] for l in hold if l.startswith("up")}
    h = Hands()
    shot(f"held-{kind}-{re.sub(r'[^a-z]+', '-', what.lower())[:40]}") if WIN or MAC else shot(f"held-{kind}", H["d"])
    # The last key is the one that ends it, where the visitor ends it by keys.
    by_keys = end is None
    h.do(*(hold[:-1] if by_keys else hold), wait=1)
    first = held()
    check(want - ({hold[-1].split()[1]} if by_keys else set()) <= first, f"{what}: held before (the check itself works)", (sorted(want), sorted(first)))
    look_in = sampled(what) if MAC and kind == "window" else None
    if by_keys:
        h.do(hold[-1], wait=0.1)
    else:
        end(h)
    if kind and what.startswith(("Disconnect", "the connection")):
        gone = "the host goes on"
    else:
        gone = until(lambda: not H["alive"](), limit, 0.2)
        check(gone, f"{what}: the host has quit")
    left = until(lambda: not held(), 4, 0.3)
    check(left, f"{what}: everything is let go", sorted(held()))
    time.sleep(3)
    note(f"{what}: held some seconds later", sorted(held()))
    if look_in:
        look_in()
        the_person_after(what)
    h.p.kill()
    if gone == "the host goes on" or not gone:
        kill()
    let_go()


def sampled(what):
    """What its threads are at while it quits: macOS' own `sample`, begun a little before."""
    f = OUT / f"sample-{re.sub(r'[^a-z]+', '-', what.lower())[:60]}.txt"
    p = subprocess.Popen(["sample", str(H["pid"]), "4", "2", "-mayDie", "-file", str(f)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1.5)

    def read():
        try:
            p.wait(30)
        except subprocess.TimeoutExpired:
            p.kill()
        t = f.read_text(errors="replace") if f.exists() else ""
        i = t.find("orbitdesk-input")
        mine = re.split(r"\n    \d+ Thread_", t[i:])[0] if i >= 0 else ""
        say("the input thread while it quits:\n" + (mine[:6000] or "not in the sample: " + t[:300]))
        note(f"{what}: the input thread was seen in", sorted(set(re.findall(r"\b(TIS\w+|TSM\w+|isl\w+|_?dispatch_\w+|__ulock_wait\w*|nanosleep|semaphore_\w+|mach_msg\w*|get_layoutdependent_keycode|letter_by_letter)\b", mine)))[:14])
    return read


def the_person_after(what):
    """A letter that is still down: does it write by itself, and does the person's own one come through?"""
    f = WORK / "after.txt"
    f.unlink(missing_ok=True)
    # Nothing is let go of here: what is still down then is what the person has.
    before = sorted(held())
    sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/typed.m -o {WORK}/typed", quiet=True)
    p = Proc([WORK / "typed", f], "after")
    time.sleep(4)
    sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "typed" to true'], 20, quiet=True)
    time.sleep(2)
    got = lambda: f.read_text(encoding="utf-8") if f.exists() else ""
    alone = got()
    sh(["osascript", "-e", 'tell application "System Events" to keystroke "xcqcqx"'], 20, quiet=True)
    time.sleep(1.5)
    check((alone, got()) == ("", "xcqcqx"), f"{what}: the person then types as always, and nothing writes by itself", (alone, got(), "still held before it:", before))
    p.kill()


def kill():
    if H.get("pid"):
        sh(f"taskkill /F /PID {H['pid']}" if WIN else f"kill -9 {H['pid']}", 20, quiet=True)
    until(lambda: not listening(), 10, 0.5)


BOTH = ["move 300 420", "key shift down", "down left"]


@part
def disconnect():
    case("command", "Disconnect", BOTH, lambda h: h.do("bye"))
    case("command", "the connection is cut", BOTH, lambda h: h.do("gone"))


@part
def told_to_end():
    how = (lambda h: os.kill(H["pid"], signal.CTRL_BREAK_EVENT)) if WIN else (lambda h: os.kill(H["pid"], signal.SIGTERM))
    case("command", "`orbitdesk host` told to end", BOTH, how)
    if not WIN:
        case("window", "the window's program told to end", BOTH, how)


@part
def ctrl_c_by_the_visitor():
    """In the terminal that runs `orbitdesk host`."""
    # In Windows' console by its title: a click in the text starts marking there, and Ctrl+C copies. On the Mac it is in front.
    CLICK = [] if MAC else ["move 300 12" if WIN else "move 500 400", "down left", "up left"]
    case("terminal", "Ctrl+C by the visitor in the terminal of `orbitdesk host`", [*CLICK, "key ctrl down", "key c down"], None)


@part
def quit_in_its_window():
    if MAC:
        case("window", "Command+Q by the visitor in Orbitdesk's own window", ["key cmd down", "key q down"], None)
        # As the Dock's Quit does it. A letter held with it makes the difference, or not.
        js = lambda: f"ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({H['pid']}).terminate"
        quit_ = lambda h: say("quit:", sh(["osascript", "-l", "JavaScript", "-e", js()], 20, quiet=True))
        case("window", "quit from outside while the visitor holds Command alone", ["key cmd down"], quit_)
        case("window", "quit from outside while the visitor holds Shift and a letter", ["key shift down", "key c down"], quit_)
        case("window", "quit from outside while the visitor holds Shift and the button", BOTH, quit_)
    elif WIN:
        case("window", "Quit in the icon's menu while the visitor holds Shift", ["key shift down"], lambda h: sh([sys.executable, str(ROOT / "tools/live/hand.py"), "quit", str(H["pid"])], 40))


def own(*a):
    """The program with the usual settings folder, as the service uses it."""
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    return sh([app(), *a], 60, e)


def service_runs():
    if WIN:
        return "--service" in ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | % CommandLine", quiet=True)[1]
    return bool(sh("pgrep -f 'host --servic[e]'", quiet=True)[1].strip())


def by_service():
    if WIN:
        sh("sc start Orbitdesk", quiet=True)
    until(service_runs, 20, 0.5)
    H["pid"], H["alive"] = None, service_runs


def service_begin():
    if WIN:
        d = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk live"
        d.mkdir(exist_ok=True)
        shutil.copy(app(), d / "orbitdesk.exe")
        sh(["icacls", str(d), "/setowner", "*S-1-5-32-544", "/T"], quiet=True)
        sh(["icacls", str(d), "/reset", "/T"], quiet=True)
        live.APP = str(d / "orbitdesk.exe")
    own("set-password", PW)
    f = pathlib.Path(os.environ["APPDATA"]) / "orbitdesk/config.json" if WIN else next(x for x in (pathlib.Path.home() / "Library/Application Support/orbitdesk/config.json", *(pathlib.Path.home() / "Library/Application Support").glob("*rbitdesk*/config.json"), pathlib.Path.home() / ".config/orbitdesk/config.json") if x.exists())
    c = json.loads(f.read_text(encoding="utf-8"))
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=True, direct_port=PORT, check_updates=False, language="en")
    f.write_text(json.dumps(c), encoding="utf-8")
    c, out = own("service", "install")
    if not check(c == 0 and until(service_runs, 20, 1), "the service runs (the check itself works)", out):
        return None
    return "sc stop Orbitdesk" if WIN else f"launchctl bootout gui/{os.getuid()}/app.orbitdesk.host"


@part
def the_service_stopped():
    """The host that a service started, stopped with it. Linux: lin_ends.py."""
    if not (WIN or MAC):
        return
    stop = service_begin()
    if not stop:
        return
    case("by_service", "the service stopped", BOTH, lambda h: sh(stop, 60), 30)
    own("service", "uninstall")


if __name__ == "__main__":
    main()
