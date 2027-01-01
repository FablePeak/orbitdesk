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
    # Not asked more often: each who knocks makes it wait two seconds more.
    check(until(lambda: not open_(port), 13, 4), f"{what}: direct-access off: the running host closes the port")
    if what == "the command":
        run("direct-access", "on")
        until(lambda: open_(port), 8, 0.5)
        run("direct-access", "off")
        t0 = time.time()
        shut = until(lambda: not open_(port), 20, 0.5)
        note(f"{what}: direct-access off while somebody knocks twice a second: seconds until the port is closed", round(time.time() - t0, 1) if shut else "still open after 20")
        time.sleep(5)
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

    # Each server gives it an ID of its own.
    online = lambda p, n: re.search(r"device \d+ online", p.text()[n:])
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


def edges(what, run, file, stop, start, start_broken, admin):
    """What can be wrong with the settings file beside a running host: gone, another computer's, half of it, its organization's rules taken out. `start_broken()`: starts it and gives what it says."""
    cfg = lambda: json.loads(file.read_text(encoding="utf-8"))
    who = ("uuid", "secret", "keypair", "salt", "last_id", "permanent")
    me = until(lambda: (lambda c: c if c.get("last_id") and c.get("permanent") else None)(cfg()), 30, 0.5)
    i = me["last_id"]
    own = lambda: [k for k in who if cfg().get(k) != me.get(k)]

    def get(pw=PW):
        v = visitor("v", i, "--wait", "1", log="v-edges", pw=pw)
        v.done(25)
        return "in" if "connected;" in v.text() else v.text().strip().splitlines()[-1][-120:]
    if not check(get() == "in", f"{what}, the file: before, it lets in (the check itself works)", get()):
        return
    file.unlink()
    c, out = run("set-password", NEW)
    made = file.exists()
    check(c not in (0, None) and not (made and own()), f"{what}, the file deleted: a command refuses, and makes no new one", (c, out.strip()[-250:], made))
    got, new = get(), get(NEW)
    check(got == "in" and new != "in", f"{what}, the file deleted: the host goes on with its ID and password", (got, new))
    admin.rule(max_fps="33")
    back = until(file.exists, 8, 0.5)
    check(back and not own(), f"{what}, the file deleted: it is written again at the next save, with the same ID, keys and password", (back, own() if back else None))
    if not back:
        stop()
        file.write_text(json.dumps(me), encoding="utf-8")
        start()

    was = file.read_bytes()
    file.write_bytes((WORK / "v/config.json").read_bytes())
    time.sleep(3)
    off = own()
    got = get()
    check(not off and got == "in", f"{what}, another computer's file in its place: the host puts its own back and lets in as before", (off, got))
    if off:
        file.write_bytes(was)

    half = was[:len(was) // 2]
    file.write_bytes(half)
    time.sleep(3)
    got = get()
    left = file.read_bytes() == half
    check(got == "in", f"{what}, half a file: the host goes on", (got, "still half" if left else "whole again"))
    stop()
    file.write_bytes(half)
    said = start_broken()
    check(file.read_bytes() == half, f"{what}, half a file: a new start leaves it as it is", file.read_bytes()[:80])
    check(re.search("can't read the settings|config\\.json", str(said)), f"{what}, half a file: a new start says so", str(said)[-500:])
    stop()
    file.write_bytes(was)
    start()
    got = until(lambda: get() == "in", 30, 2)
    check(got and not own(), f"{what}, the file mended: it starts as before", (got, own()))

    admin.rule(ip_whitelist_on="1", ip_whitelist="198.51.100.0/24")
    time.sleep(1)
    one = get()
    c = cfg()
    had = c.get("managed")
    c["managed"] = {}
    file.write_text(json.dumps(c), encoding="utf-8")
    time.sleep(3)
    two = get()
    check("whitelist" in one and had and "whitelist" in two, f"{what}, the organization's rules taken out of the file by hand: they hold all the same", (one, str(had)[:200], two))
    run("direct-access", "off")
    time.sleep(1)
    note(f"{what}, the rules in the file after a command and a while", str(cfg().get("managed"))[:200])
    admin.rule()
