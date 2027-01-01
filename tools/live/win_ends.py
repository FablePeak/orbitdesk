"""Row 66 on Windows: "Lock the computer when the session ends", however it ends. The host runs in a second session of this machine, which can be used again after a lock by signing in anew.
+one: the ways of ending; +two: two windows, a restart, 0.1.2 on either side; +service, +quit, +black: this screen itself is locked, once, at the end."""
import live
WAY = next((a[1:] for a in live.sys.argv[1:] if a.startswith("+")), "one")
live.sys.argv = live.sys.argv[:1]
import win_service, win_two
from win_two import *
from win_service import cfgdir, own, procs
live.PARTS.clear()
H = win_two.H
HERE = pathlib.Path(__file__).parent
ALONE = WAY in ("service", "quit", "black")


class Logs:
    """Several files as one text to which only the end is added, so that "since then" can be asked of it."""

    def __init__(self, files):
        self.files, self.at, self.all = files, {}, ""

    def text(self):
        for p in self.files():
            b = p.read_bytes() if p.exists() else b""
            n = self.at.get(p, 0)
            n = 0 if len(b) < n else n
            self.all += re.sub(r"\x1b\[[0-9;]*m", "", b[n:].decode("utf-8", "replace"))
            self.at[p] = len(b)
        return self.all


class There(Logs):
    """The host in the second session."""
    pid = None

    def __init__(self):
        super().__init__(lambda: [TWO / "host.err", TWO / "host.log"])


def start_there(kind="command", exe="orbitdesk.exe", name="host"):
    there("Get-Process orbitdesk, orbitdesk-012 -ErrorAction SilentlyContinue | ? SessionId -eq (Get-Process -Id $PID).SessionId | Stop-Process -Force; Start-Sleep 1")
    d = TWO / name
    if not d.exists():
        quiet_config("two-" + name)
        shutil.copytree(WORK / ("two-" + name), d)
        sh(["icacls", str(d), "/grant", "Everyone:(OI)(CI)F", "/T"], quiet=True)
    o = there(f"$env:ORBITDESK_CONFIG_DIR='{d}'; $env:ORBITDESK_SERVER='ws://{SERVER}'; $env:RUST_LOG='info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn'; $env:ORBITDESK_TEST_NO_REBOOT='1'; "
              f"$global:hp = Start-Process C:\\two\\prog\\{exe} {'-ArgumentList host ' if kind == 'command' else ''}-PassThru -RedirectStandardOutput C:\\two\\host.log -RedirectStandardError C:\\two\\host.err; $null = $hp.Handle; $hp.Id")
    There.pid = int(re.search(r"\d+", o or "0").group(0))
    H["id"] = until(lambda: json.loads((d / "config.json").read_text(encoding="utf-8")).get("last_id"), 30, 0.5)
    until(lambda: "online as" in H["p"].text(), 30, 0.3)
    time.sleep(3 if kind == "command" else 6)


def hand(*args, t=60):
    return there(f"& '{sys.executable}' '{HERE / 'hand.py'}' " + " ".join(f"'{a}'" for a in args) + " 2>&1", t)


def gone():
    """Whether that host ended, when, and how."""
    return there("if ($hp.HasExited) { 'gone ' + $hp.ExitCode + ' ' + ([DateTimeOffset]$hp.ExitTime).ToUnixTimeMilliseconds() } else { 'still there' }")


def unlocked():
    s = H["session"]
    if session_locked(s):
        H["rdp"].kill()
        time.sleep(2)
        H["rdp"] = Proc(["mstsc", "/v:127.0.0.2", "/w:1280", "/h:800"], "mstsc")
        until(lambda: session_locked(s) is False, 60, 1)
        time.sleep(5)
    return session_locked(s) is False


def window(name="visitor", ticked=True):
    w = Win(name, x=780, y=300)
    w.connect(H["id"])
    if ticked is not None:
        tick(w, ticked)
    return w


def tick(w, on_=True):
    n = len(H["p"].text())
    for _ in range(3):
        w.front()
        w.menu("keyboard", "when the session ends", wait=1.2)
        keys("esc", 0.4)
        said = re.findall(r"lock at the end (on|off)", H["p"].text()[n:])
        if H.get("old") or said and said[-1] == ("on" if on_ else "off"):
            return
    raise RuntimeError(f"the line can't be set to {on_}: {H['p'].text()[n:][-300:]}")


def hang_up(w):
    w.front()
    w.tool("disconnect", wait=0.2)


def case(what, do, t=20, locks=1, line=True):
    s = this_session() if ALONE else H["session"]
    if not ALONE and not unlocked() or session_locked(s):
        return check(False, f"{what}: not locked before (the check itself works)", session_locked(s))
    a, n, t0 = len(lock_lines()), len(H["p"].text()), time.time()
    r = do()
    if locks:
        got = until(lambda: session_locked(s), t, 0.2)
        took = f"{time.time() - t0:.1f} s"
        time.sleep(5)
    else:
        time.sleep(t)
        got, took = session_locked(s), None
    try:
        shot("ends-" + re.sub(r"[^a-z0-9]+", "-", what.lower())[:60])
    except OSError:
        say("no picture can be taken of a locked screen")
    said = H["p"].text()[n:]
    check(bool(got) == bool(locks), f"{what}: {'locked' if locks else 'not locked'}", (took, said[-400:], r))
    more = lock_lines()[a:]
    if line:
        check(len(more) == locks and said.count("locking the screen") <= 1, f"{what}: the server's log has {'one line of it' if locks else 'no line'}", more)
    if not ALONE:
        unlocked()
    return got


@part
def start():
    if ALONE:
        set_resolution(1920, 1080)
        server()
        tesseract()
        return
    win_two.begin()
    tesseract()
    (TWO / "prog").mkdir(exist_ok=True)
    shutil.copy(app(), TWO / "prog" / "orbitdesk.exe")
    (TWO / "pics").mkdir(exist_ok=True)
    sh(["icacls", str(TWO), "/grant", "Everyone:(OI)(CI)F", "/T"], quiet=True)
    H["p"] = There()
    quiet_config("visitor", default_password=PW)


@part
def one_way_after_the_other():
    if WAY != "one":
        return
    start_there()
    w = window()
    case("Disconnect pressed", lambda: hang_up(w))
    w.connect(H["id"])
    note("the line stays ticked for the next session", re.findall(r"lock at the end (on|off)", H["p"].text()))
    case("the visitor's program killed", w.p.kill, 60)
    w = window(ticked=None)
    tick(w, False)
    case("switched off again during the session", lambda: hang_up(w), 8, 0)
    w.connect(H["id"])
    case("never ticked, the visitor's program killed", w.p.kill, 15, 0)
    w = window()
    h = k.OpenProcess(0x800, False, w.p.pid)
    C.windll.ntdll.NtSuspendProcess(W.HANDLE(h))
    case("the visitor's program hangs, as when the network is gone", lambda: None, 170)
    w.p.kill()
    start_there("window")
    w = window(ticked=None)
    say(hand("click", There.pid, "Incoming", "Keyboard & mouse", "Remote restart"))
    case("the permission to type and to act taken away, the visitor killed", w.p.kill, 15, 0)
    w = window(ticked=None)
    case("disconnected by the person at the host", lambda: hand("click", There.pid, "Incoming", "Disconnect"), 30)
    time.sleep(1)
    w.p.kill()
    unlocked()
    w = window(ticked=None)
    r = []
    case("the host's program quit from its icon's menu", lambda: r.append(hand("quit", There.pid)), 30)
    g, at = gone(), re.search(r"chosen at ([\d.]+)", r[0] or "")
    took = int(g.split()[2]) / 1000 - float(at.group(1)) if g and g.startswith("gone") and at else None
    check(took is not None and took < 15 and g.split()[1] == "0", "quit from the menu with a session that is to lock: it goes within 15 s, in order", (took, g, r))
    w.p.kill()
    start_there("window")
    r = hand("quit", There.pid)
    time.sleep(6)
    g, at = gone(), re.search(r"chosen at ([\d.]+)", r or "")
    took = int(g.split()[2]) / 1000 - float(at.group(1)) if g and g.startswith("gone") and at else None
    check(took is not None and took < 5 and g.split()[1] == "0", "quit from the menu without any session: at once, in order", (took, g, r))
    for p in (TWO / "pics").glob("*.png"):
        shutil.copy(p, OUT / f"there-{p.name}")


@part
def two_windows_restart_and_012():
    if WAY != "two":
        return
    start_there()
    w = window()
    second = visitor("visitor", H["id"], "--wait", "25", log="second")
    check(second.wait_for("connected;", 20), "a second session of the same visitor", second.text()[-300:])
    case("the window with the line closed while the same visitor's other session goes on", lambda: hang_up(w), 6, 0)
    case("the other one ends too", lambda: second.done(40), 30)
    w.p.kill()
    # A restart in between.
    w = window(ticked=None)
    a, n = len(lock_lines()), len(H["p"].text())
    w.front()
    w.menu("actions", "Restart remote device", wait=1.2)
    f = shot("ends-restart-question")
    ws = [x for x in words(f) if x[0].strip() == "Restart"]
    if ws:
        x = max(ws, key=lambda x: x[2])
        click_at(x[1] + x[3] // 2, x[2] + x[4] // 2, 1)
    if check("asks: restart" in H["p"].text()[n:], "the visitor asks for a restart", H["p"].text()[n:][-300:]):
        there("$hp.Kill()")
        time.sleep(12)
        check(not session_locked(H["session"]) and len(lock_lines()) == a, "the computer goes down for the restart: no lock", lock_lines()[a:])
        start_there()
        back = until(lambda: "lock at the end on" in H["p"].text(), 90, 0.5)
        shot("ends-after-restart")
        if check(back, "it is back: the session comes again by itself and brings the wish", H["p"].text()[-400:]):
            case("and that session ends", lambda: hang_up(w))
    w.p.kill()
    # The released 0.1.2, without installing it: its installer holds the program.
    import urllib.request
    z = WORK / "012.zip"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64.zip", z)
    shutil.unpack_archive(z, WORK / "012")
    old = next((WORK / "012").rglob("orbitdesk.exe"))
    shutil.copy(old, TWO / "prog" / "orbitdesk-012.exe")
    new = app()
    live.APP = str(old)
    H["old"] = True
    start_there(exe="orbitdesk-012.exe", name="host-012")
    live.APP = new
    w = window()
    time.sleep(8)
    check("ended" not in H["p"].text()[-500:] and w.p.alive(), "a 0.1.2 host: the session stays up with the line ticked", H["p"].text()[-300:])
    case("a 0.1.2 host, Disconnect pressed", lambda: hang_up(w), line=False)
    w.connect(H["id"])
    case("a 0.1.2 host, the visitor killed (as in 0.1.2)", w.p.kill, 15, 0, line=False)
    H["old"] = False
    start_there()
    live.APP = str(old)
    quiet_config("old-visitor", default_password=PW)
    change_config("old-visitor", peers={H["id"]: {"view": {"lock_after": True}}})

    def old_session(n):
        """0.1.2's own windows: the ID typed on its first page, and the session in a second window or in the same."""
        p = Proc([str(old)], "old-visitor", env_of("old-visitor"))
        mine = lambda: [x for x in windows(p.pid) if x[3] and x[4][2] > 200]
        first = until(mine, 30, 0.5)
        time.sleep(3)
        say("its windows:", mine())
        h = first[0][0]
        send(key_event(0x87), key_event(0x87, flags=2))
        u.SetForegroundWindow(h)
        time.sleep(0.6)
        # Into the box for the ID: what was typed went elsewhere with the window only brought to the front.
        x, y = first[0][4][:2]
        click_at(x + 392, y + 193, wait=0.6)
        k = len(H["p"].text())
        for c in H["id"]:
            # As keys, which a keyboard gives: 0.1.2's window didn't take what type_text sends.
            send(key_event(ord(c)), key_event(ord(c), flags=2))
            time.sleep(0.05)
        time.sleep(0.5)
        shot(f"ends-old-visitor-typed-{n}")
        keys("enter", 6)
        # 0.1.2 asks for the password in its own box; as keys too.
        for c in PW:
            v = u.VkKeyScanW(ord(c))
            shift = [key_event(0x10)] if v & 0x100 else []
            send(*shift, key_event(v & 0xFF), key_event(v & 0xFF, flags=2), *([key_event(0x10, flags=2)] if shift else []))
            time.sleep(0.05)
        keys("enter", 1)
        up = until(lambda: "session from" in H["p"].text()[k:] or "session with" in H["p"].text()[k:], 30, 0.5)
        time.sleep(9)
        shot(f"ends-old-visitor-{n}")
        say("its windows now:", mine(), H["p"].text()[k:][-600:])
        check(up and "ended" not in H["p"].text()[k:] and p.alive(), f"a 0.1.2 visitor, time {n}: the session stays up with the line ticked", H["p"].text()[k:][-400:])
        return p, [x for x in mine() if x[0] != h]
    p, more = old_session(1)

    def closed():
        for x in more or [(next(x[0] for x in windows(p.pid) if x[3]),)]:
            u.PostMessageW(W.HWND(x[0]), 0x10, 0, 0)
    case("a 0.1.2 visitor, the session's window closed", closed)
    p.kill()
    p, more = old_session(2)
    case("a 0.1.2 visitor killed (as in 0.1.2)", p.kill, 15, 0)
    live.APP = new


@part
def this_screen_locked_once():
    """Here nobody signs in again, so each of these is the last thing its machine does."""
    if not ALONE:
        return
    if WAY == "service":
        d = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk live"
        d.mkdir(exist_ok=True)
        shutil.copy(app(), d / "orbitdesk.exe")
        sh(["icacls", str(d), "/setowner", "*S-1-5-32-544", "/T"])
        sh(["icacls", str(d), "/reset", "/T"])
        live.APP = str(d / "orbitdesk.exe")
        own("set-password", PW, quiet=True)
        c = json.loads((cfgdir() / "config.json").read_text(encoding="utf-8"))
        c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
        (cfgdir() / "config.json").write_text(json.dumps(c), encoding="utf-8")
        check(own("service", "install")[0] == 0 and until(lambda: "--service" in procs(), 20, 1), "the service runs", procs())
        H["id"] = until(lambda: json.loads((cfgdir() / "config.json").read_text(encoding="utf-8")).get("last_id"), 30, 1)

        H["p"] = Logs(lambda: sorted(pathlib.Path(os.environ["ProgramData"]).glob("Orbitdesk/**/*.log")) + sorted(cfgdir().glob("**/*.log")))
        H["old"] = "lock at the end" not in H["p"].text() and not H["p"].text()

        def stop(what, most):
            t0 = time.time()
            sh("sc stop Orbitdesk", quiet=True)
            until(lambda: "STOPPED" in sh("sc query Orbitdesk", quiet=True)[1], 40, 0.2)
            took = time.time() - t0
            left = procs()
            return check(took < most and not re.search(r"--service|service run", left), f"{what}: stopped in {most} s, none of its programs left", (round(took, 1), left))
        time.sleep(4)
        stop("the service without any session", 6)
        sh("sc start Orbitdesk", quiet=True)
        until(lambda: "--service" in procs(), 20, 1)
        time.sleep(5)
        w = window(ticked=None)
        tick(w, True)
        case("the Windows service stopped", lambda: stop("the service with a session that is to lock", 20), 20)
        return
    h = Win("host", x=0, y=0, ORBITDESK_TEST_NO_REBOOT="1")
    H["p"] = h.p
    H["id"] = until(lambda: config("host").get("last_id"), 30, 0.5)
    quiet_config("visitor", default_password=PW)
    w = window()
    if WAY == "quit":
        # As a person does it: the icon, its menu, Quit.
        r = []
        case("the host's window quit from its icon's menu", lambda: r.append(sh([sys.executable, HERE / "hand.py", "quit", str(h.p.pid)], 40)[1]), 25)
        code = h.p.done(1)
        for p in pathlib.Path(r"C:\two\pics").glob("*.png"):
            shutil.copy(p, OUT / f"there-{p.name}")
        check(code == 0, "and it is gone, in order", code)
        return
    w.front()
    w.tool("privacy", wait=3)
    p = subprocess.Popen([sys.executable, str(HERE / "hand.py"), "black", "20", str(OUT / "ends-black.txt")])
    time.sleep(3)
    first = (OUT / "ends-black.txt").read_text()
    if not check("black unlocked" in first, "privacy mode: black before", (first, H["p"].text()[-300:])):
        shot("ends-no-black")
        return
    case("privacy mode on, Disconnect pressed", lambda: hang_up(w))
    p.wait(40)
    t = (OUT / "ends-black.txt").read_text().splitlines()
    i = next(i for i, l in enumerate(t) if "black unlocked" in l)
    check(not any("open unlocked" in l for l in t[i:]), "from black to the lock: at no look was there neither", t)


if __name__ == "__main__":
    main()
