"""A setting changed by a command while a host is running: does the running one take it, does it outlive the running one's own save, and what holds after a new start? The same questions for each kind of host."""
import socket
from live import *

NEW, OTHER = "Another-long-pass-7", "127.0.0.1:21899"


def second_server():
    """Another server to be pointed at."""
    (WORK / "srv2").mkdir(exist_ok=True)
    p = Proc([find("orbitdeskd.exe" if WIN else "orbitdeskd")], "server2", dict(os.environ, ORBITDESK_DATA=str(WORK / "srv2"), ORBITDESK_BIND=OTHER, ORBITDESK_STUN_BIND="off", ORBITDESK_ADMIN_PASSWORD="live-admin-pass-9"))
    p.wait_for("listening", 15)
    return p


def open_(port):
    with socket.socket() as s:
        s.settimeout(1)
        return s.connect_ex(("127.0.0.1", port)) == 0


def beside(what, run, file, restart, admin, second):
    """`run(*args)` is the command with the host's settings, `file` those settings, `restart()` starts the host anew."""
    cfg = lambda: json.loads(file.read_text(encoding="utf-8"))
    i = until(lambda: cfg().get("last_id"), 30, 0.5)

    def gets_in():
        r = []
        for pw in (PW, NEW):
            v = visitor("v", i, "--wait", "1", log="v-beside", pw=pw)
            v.done(25)
            r.append("in" if "connected;" in v.text() else "wrong" if "Wrong password" in v.text() else v.text().strip().splitlines()[-1][-90:])
        return dict(zip(("old", "new"), r))

    def saves():
        """The running one writes its settings: the organization changed something."""
        saves.n += 1
        was = file.stat().st_mtime_ns
        admin.rule(max_fps=str(20 + saves.n))
        return file.stat().st_mtime_ns != was
    saves.n = 0
    good = dict(old="wrong", new="in")

    before = gets_in()
    if not check(before == dict(old="in", new="wrong"), f"{what}: before, the old password lets in (the check itself works)", before):
        return
    c, out = run("set-password", NEW)
    mine = cfg().get("permanent")
    time.sleep(3)
    got = gets_in()
    check(got == good, f"{what}: set-password: the running host takes it", (c, out.strip()[-160:], got))
    wrote = saves()
    check(cfg().get("permanent") == mine, f"{what}: set-password: it is still in the settings after the running host saved its own", dict(it_saved=wrote))
    restart()
    got = gets_in()
    check(got == good, f"{what}: set-password: after a new start only the new one lets in", got)
    # As before, for what comes next.
    run("set-password", PW)
    restart()

    port = cfg().get("direct_port")
    check(not open_(port), f"{what}: no direct access before (the check itself works)", port)
    c, out = run("direct-access", "on")
    up = until(lambda: open_(port), 6, 0.5)
    check(up, f"{what}: direct-access on: the running host takes it", (c, out.strip()[-160:]))
    wrote = saves()
    check(cfg().get("direct_access") is True, f"{what}: direct-access on: still in the settings after the running host saved its own", dict(it_saved=wrote))
    restart()
    check(until(lambda: open_(port), 6, 0.5), f"{what}: direct-access on: after a new start")
    run("direct-access", "off")
    check(until(lambda: not open_(port), 6, 0.5), f"{what}: direct-access off: the running host closes the port")
    saves()
    restart()
    check(until(lambda: not open_(port), 6, 0.5), f"{what}: direct-access off: after a new start the port is closed")

    run("book", "add", "123456789", "--name", "Till by the door", "--tag", "shop")
    time.sleep(1.5)
    wrote = saves()
    had = lambda: ("123456789" in cfg().get("book", []), cfg().get("peers", {}).get("123456789", {}).get("alias"), "shop" in str(cfg().get("peers", {}).get("123456789", {}).get("tags")))
    check(had() == (True, "Till by the door", True), f"{what}: book add: still in the settings after the running host saved its own", dict(has=had(), it_saved=wrote))
    restart()
    check(had() == (True, "Till by the door", True), f"{what}: book add: after a new start", had())
    c, out = run("book", "remove", "123456789")
    time.sleep(1.5)
    saves()
    check("123456789" not in cfg().get("book", []), f"{what}: book remove: still gone after the running host saved its own", (c, out.strip()[-120:]))

    online = lambda p, n: re.search(rf"device {i} online", p.text()[n:])
    for how in ("--config", "--import-config", "set-server"):
        arg = f"ws://{OTHER}"
        if how == "--import-config":
            f = WORK / "server.txt"
            f.write_text(arg)
            arg = str(f)
        n = len(second.text())
        c, out = run(how, arg)
        check(until(lambda: online(second, n), 12, 0.5), f"{what}: {how}: the running host goes to the new server", (c, out.strip()[-160:]))
        if cfg().get("server", "").endswith(OTHER) and not online(second, n):
            wrote = saves()
            check(cfg().get("server", "").endswith(OTHER), f"{what}: {how}: still in the settings after the running host saved its own", dict(it_saved=wrote))
        n = len(second.text())
        restart()
        check(until(lambda: online(second, n), 15, 0.5), f"{what}: {how}: after a new start it is at the new server", cfg().get("server"))
        run("--config", f"ws://{SERVER}")
        restart()
        until(lambda: gets_in()["old"] == "in", 30, 2)
