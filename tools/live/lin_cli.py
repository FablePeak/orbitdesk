"""The command line, each command by what it does and not by what it answers: the address books, filing a computer on the server, its ID, the local network (find, wake, connect by address) between two networks, recordings, and a second start of the program."""
import json, secrets
import lin_rules as R
import live
from live import *
import x11
from x11 import *

live.PARTS.clear()
packages("iproute2", "iptables", "xvfb", "ffmpeg")
H = {}
API = f"http://{SERVER}/api"


def api(path, body=None, method=None):
    q = urllib.request.Request(API + path, json.dumps(body).encode() if body is not None else None, {"Authorization": f"Bearer {H['token']}", "Content-Type": "application/json"}, method=method)
    t = urllib.request.urlopen(q, timeout=10).read().decode()
    return json.loads(t) if t.strip() else None


import urllib.request


@part
def begin():
    check(install_app(), "installed")
    server()
    a = H["a"] = R.Admin()
    page = a.post("/account/token", "/account", name="live", days="1")[1]
    H["token"] = re.search(r'id="new-token"[^>]*>\s*([^<\s]+)', page).group(1)
    check(api("/me"), "the server's API answers with the new token")
    H["d"] = xvfb(71)
    H["p"], H["id"] = host("host", DISPLAY=H["d"])
    quiet_config("v")


@part
def the_address_book():
    c, out = cli("v", "book")
    check("empty" in out, "book: empty at first", out)
    cli("v", "book", "add", "123 456 789", "--name", "Front desk", "--tag", "office", "--tag", "ground")
    cli("v", "book", "add", "192.168.7.7", "--name", "By address")
    x = config("v")
    p = x["peers"].get("123456789", {})
    check(set(x["book"]) == {"123456789", "192.168.7.7"} and p.get("alias") == "Front desk" and p.get("tags") == ["office", "ground"], "book add: in the settings with name and tags", (x["book"], p))
    cli("v", "book", "tag", "123456789", "upstairs, late")
    check(config("v")["peers"]["123456789"].get("tags") == ["upstairs", "late"], "book tag: the tags are replaced", config("v")["peers"]["123456789"].get("tags"))
    w = Win("v", xvfb(72, "1200x800"))
    w.home()
    w.click_text("Address book", must=False)
    time.sleep(1)
    t = text_of(w.shot("cli-book"))
    check("Front desk" in t, "the window shows what the command line added", t[:300])
    w.p.stop()
    cli("v", "book", "remove", "192.168.7.7")
    c, out = cli("v", "book", "remove", "192.168.7.7")
    check(config("v")["book"] == ["123456789"] and c != 0, "book remove: gone, and a second time it says so", (config("v")["book"], c, out))
    c, out = cli("v", "book", "add", "not an id!")
    check(c != 0, "book add: nonsense is refused", out)


@part
def tags_as_a_filter():
    """The tags over the address book: one, two, by intersection, untagged, unselect all."""
    quiet_config("tags")
    people = {"111111111": ("Alpha", ["office"]), "222222222": ("Bravo", ["office", "ground"]), "333333333": ("Charlie", ["ground"]), "444444444": ("Delta", [])}
    for i, (n, ts) in people.items():
        cli("tags", "book", "add", i, "--name", n, *[x for y in ts for x in ("--tag", y)], quiet=True)
    d = xvfb(74, "1400x900")
    w = Win("tags", d)
    w.home()
    w.click_text("Address book", wait=1.5)
    # As a list: the last button of the line with the search.
    p = where(w.shot("look"), "Search ID")
    if p:
        w.at(p[0] + 339, p[1], wait=1.5)

    def shown(name):
        t = text_of(w.shot(f"cli-tags-{name}"))
        return [n for n, _ in people.values() if n in t]
    check(shown("all") == ["Alpha", "Bravo", "Charlie", "Delta"], "the address book lists all four", shown("all"))
    w.click_text("office", wait=1)
    a = shown("red")
    w.click_text("ground", wait=1)
    b = shown("red-blue")
    check(a == ["Alpha", "Bravo"] and b == ["Alpha", "Bravo", "Charlie"], "one tag, then two: those that have any of them", (a, b))

    def menu(entry):
        p = where(w.shot("look"), "Untagged")
        gx, gy, gw, gh = w.geo()
        # The button with the tag is the one before the plus at the right end of that line.
        for dx in (70, 110, 150):
            w.at(gx + gw - dx, p[1], wait=0.7)
            if where(w.shot("look"), entry):
                w.click_text(entry, wait=1)
                return True
            w.key("Escape")
        return False
    if check(menu("Filter by intersection"), "the menu of the tags", text_of(w.shot("cli-tags-menu"))[:300]):
        c = shown("both")
        check(c == ["Bravo"], "by intersection: those that have both", c)
        check(menu("Unselect all"), "Unselect all is offered")
        c = shown("none-picked")
        check(len(c) == 4, "unselected: all four again", c)
        w.click_text("Untagged", wait=1)
        c = shown("untagged")
        check(c == ["Delta"], "Untagged: the one without", c)
    w.p.stop()


@part
def the_servers_books():
    c, out = cli("v", "books")
    check(c != 0 and "log in" in out, "books: signed out, it says to log in", out)
    c, out = cli("v", "login", "admin", ORBITDESK_PASSWORD="live-admin-pass-10")
    check(c == 0, "login", out)
    c, out = cli("v", "whoami")
    check("admin" in out and SERVER in out and config("v").get("last_id", "-") in re.sub(r"\s", "", out), "whoami: server, ID and account", out)
    b = api("/books", dict(name="Live book"))
    i = b.get("id") if isinstance(b, dict) else None
    c, out = cli("v", "books")
    check("Live book" in out, "books: the server's list", out)
    cli("v", "books", "Live book", "add", "222333444", "--name", "Till", "--tag", "shop")
    there = json.dumps(api(f"/books/{i}"))
    check("222333444" in there and "Till" in there and "shop" in there, "books add: on the server", there[:400])
    c, out = cli("v", "books", "Live book")
    check("Till" in out, "books <name>: listed", out)
    cli("v", "books", "Live book", "remove", "222333444")
    there = json.dumps(api(f"/books/{i}/entries"))
    check("222333444" not in there, "books remove: gone from the server", there[:400])
    c, out = cli("v", "logout")
    c2, out2 = cli("v", "whoami")
    c3, _ = cli("v", "books")
    check(c == 0 and "not logged in" in out2 and c3 != 0, "logout: signed out, here and at the server", (out, out2))


@part
def filed_on_the_server():
    api("/strategies", dict(name="Live rules"))
    api("/device-groups", dict(name="Live group"))
    c, out = cli("host", "assign", "--token", "wrong", "--user", "admin")
    check(c != 0, "assign: a wrong token is refused", out)
    c, out = cli("host", "assign", "--token", H["token"], "--user_name", "admin", "--strategy", "Live rules", "--device-group", "Live group", "--address-book", "Live book", "--address-book-tag", "filed", "--address-book-alias", "Filed one", "--note", "a live note")
    note("assign answers", (c, out))
    d = json.dumps(api(f"/devices/{H['id']}"))
    s = json.dumps(api(f"/devices/{H['id']}/strategy"))
    g = json.dumps(api("/device-groups"))
    b = next(x for x in api("/books") if x["name"] == "Live book") if isinstance(api("/books"), list) else None
    e = json.dumps(api(f"/books/{b['id']}")) if b else json.dumps(api("/books"))
    check("admin" in d and "a live note" in d, "assign: the user and the note are on the device", d[:600])
    check("Live rules" in s or "Live rules" in d, "assign: the strategy", s[:300])
    check(re.search(r'"name": "Live group".{0,140}"devices": 1', g), "assign: the device group", g[:300])
    check("Filed one" in e and "filed" in e and H["id"] in e, "assign: in the address book, with name and tag", e[:400])


@part
def its_id():
    c, out = cli("host", "--get-id")
    check(out.strip().endswith(H["id"]), "--get-id: the ID that is reachable", (out.strip(), H["id"]))
    for what in ("--get-id", "--export-config", "whoami", "book"):
        r = subprocess.run([app(), what], env=env_of("host"), capture_output=True, text=True, timeout=60)
        check("INFO" not in r.stdout and "WARN" not in r.stdout, f"{what}: only the answer is on the standard output, as a script reads it", r.stdout[:300])
    H["p"].stop()
    new = "live-" + secrets.token_hex(3)
    c, out = cli("host", "change-id", "a b")
    check(c != 0, "change-id: an ID that can't be is refused", out)
    c, out = cli("host", "change-id", new)
    check(c == 0, "change-id", out)
    H["p"], i = host("host", DISPLAY=H["d"])
    v = visitor("v", new, "--wait", "1", log="v-new-id")
    v.done(20)
    w = visitor("v", H["id"], "--wait", "1", log="v-old-id")
    w.done(20)
    check("connected;" in v.text() and "connected;" not in w.text(), "change-id: reachable by the new one, no longer by the old one", (i, v.text()[-200:], w.text()[-200:]))
    H["id"] = new
    c, line = cli("host", "--export-config")
    quiet_config("v2")
    cli("v2", "set-server", "ws://127.0.0.1:1")
    a = config("v2").get("server")
    cli("v2", "--config", line.strip())
    b = config("v2").get("server")
    f = WORK / "line.txt"
    f.write_text(line)
    cli("v2", "set-server", "ws://127.0.0.1:1")
    cli("v2", "--import-config", f)
    check("127.0.0.1:1" in a and SERVER in b and SERVER in config("v2").get("server"), "set-server, --export-config, --config, --import-config: the server in the settings", (a, line.strip()[:80], b))
    c, out = cli("v2", "--config", "nonsense")
    check(c != 0 and SERVER in config("v2").get("server"), "--config: nonsense changes nothing", out)
    cli("host", "set-password", "another-Pass-1")
    time.sleep(1)
    H["p"].stop()
    H["p"], _ = host("host", DISPLAY=H["d"])
    v, w = visitor("v", new, "--wait", "1", log="v-pw-old"), visitor("v2", new, "--wait", "1", log="v-pw-new", pw="another-Pass-1")
    v.done(20), w.done(20)
    check("connected;" not in v.text() and "connected;" in w.text(), "set-password: only the new one lets in", (v.text()[-150:], w.text()[-150:]))
    cli("host", "set-password", PW, quiet=True)
    w = visitor("v", new, "--wait", "1", log="v-pw-while-it-runs")
    w.done(20)
    note("set-password while the host runs: does it take the new one without a start?", "connected;" in w.text())
    H["p"].stop()
    H["p"], _ = host("host", DISPLAY=H["d"])


@part
def the_local_network():
    """Another computer: a network of its own, joined to this one by a cable."""
    sh("sudo ip netns add lanb; sudo ip link add la type veth peer name lb netns lanb; sudo ip addr add 10.88.0.1/24 brd + dev la; sudo ip link set la up; sudo ip netns exec lanb sh -c 'ip addr add 10.88.0.2/24 brd + dev lb; ip link set lb up; ip link set lo up; ip route add default via 10.88.0.1'")
    me = os.environ.get("USER") or "runner"
    inside = ["sudo", "-E", "ip", "netns", "exec", "lanb", "sudo", "-E", "-u", me, "env", f"PATH={os.environ['PATH']}"]
    quiet_config("lan")
    c, out = cli("lan", "direct-access", "on")
    change_config("lan", lan_discovery=True)
    check(config("lan").get("direct_access") is True, "direct-access on: in the settings", out)
    e = env_of("lan", DISPLAY=H["d"])
    e.pop("ORBITDESK_SERVER", None)
    p = Proc([*inside, app(), "host"], "host-lan", e)
    time.sleep(6)
    change_config("v", lan_discovery=True)
    c, out = cli("v", "discover", t=40)
    check("10.88.0.2" in out, "discover: the other computer is found, by its address", out)
    v = visitor("v", "10.88.0.2", "--wait", "1", log="v-lan")
    v.done(25)
    check("connected;" in v.text(), "connect by address, with no server in between", v.text()[-300:])
    sh("sudo ip netns pids lanb | xargs -r sudo kill -9", quiet=True)
    p.kill()
    mac = sh("sudo ip netns exec lanb cat /sys/class/net/lb/address", quiet=True)[1].strip()
    (WORK / "ear.py").write_text("import socket,sys,time\nss=[]\nfor port in (9,7):\n s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1); s.bind(('',port)); s.settimeout(0.2); ss.append((port,s))\nend=time.time()+float(sys.argv[1])\nwhile time.time()<end:\n for port,s in ss:\n  try: d,a=s.recvfrom(2000)\n  except OSError: continue\n  print(port,a[0],d.hex(),flush=True)\n")
    for what, who in (("the MAC address", mac), ("the computer found before", next((i for i, q in config("v")["peers"].items() if mac.lower() in json.dumps(q).lower()), None))):
        if not check(who, f"wake by {what}: known", [(i, q.get("macs")) for i, q in config("v")["peers"].items()]):
            continue
        ear = Proc(["sudo", "ip", "netns", "exec", "lanb", "python3", WORK / "ear.py", "7"], f"ear-{len(who)}")
        time.sleep(1.5)
        c, out = cli("v", "wake", who)
        ear.done(12)
        good = "ff" * 6 + mac.replace(":", "") * 16
        check(good in ear.text(), f"wake by {what}: the signal with its address arrives in its network", (out, ear.text()[:300]))
    c, out = cli("v", "wake", "999888777")
    check(c != 0, "wake: a computer that was never seen: it says so", out)
    c, out = cli("lan", "direct-access", "off")
    p = Proc([*inside, app(), "host"], "host-lan-off", e)
    time.sleep(6)
    v = visitor("v", "10.88.0.2", "--wait", "1", log="v-lan-off")
    v.done(25)
    check("connected;" not in v.text(), "direct-access off: nobody gets in by address", v.text()[-200:])
    sh("sudo ip netns pids lanb | xargs -r sudo kill -9", quiet=True)
    p.kill()


@part
def through_a_session():
    """Row 119: files, the terminal and a tunnel without a window; the recording made on the way, turned into a video."""
    src = WORK / "from me"
    src.mkdir(exist_ok=True)
    (src / "tệp một.bin").write_bytes(os.urandom(3_000_000))
    (src / "empty").write_bytes(b"")
    into = WORK / "there"
    into.mkdir(exist_ok=True)
    visitor("v", H["id"], "--put", src, "--into", into, log="v-put").done(60)
    got = into / "from me" / "tệp một.bin"
    check(got.exists() and got.read_bytes() == (src / "tệp một.bin").read_bytes() and (into / "from me" / "empty").exists(), "connect --put: a folder arrives whole", [str(x) for x in into.rglob("*")])
    back = WORK / "back"
    back.mkdir(exist_ok=True)
    visitor("v", H["id"], "--get", got, "--into", back, log="v-get").done(60)
    check((back / got.name).exists() and (back / got.name).read_bytes() == got.read_bytes(), "connect --get: and comes back", [str(x) for x in back.rglob("*")])
    v = visitor("v", H["id"], "--ls", into, log="v-ls")
    v.done(30)
    check("from me" in v.text(), "connect --ls", v.text()[-200:])
    v = visitor("v", H["id"], "--terminal", f"echo tiếng-Việt-$((6*7)) > {WORK}/term.txt; cat {WORK}/term.txt", "--wait", "3", log="v-term")
    v.done(30)
    f = WORK / "term.txt"
    check(f.exists() and "tiếng-Việt-42" in f.read_text() and "tiếng-Việt-42" in v.text(), "connect --terminal: the command runs there and its answer comes back", v.text()[-300:])
    web = Proc([sys.executable, "-m", "http.server", "18099", "--bind", "127.0.0.1", "--directory", into], "web")
    v = visitor("v", H["id"], "--forward", "18100:127.0.0.1:18099", "--wait", "12", log="v-forward")
    def page():
        try:
            return urllib.request.urlopen("http://127.0.0.1:18100/", timeout=3).read().decode()
        except Exception:
            return None
    check("from%20me" in (until(page, 12, 0.5) or ""), "connect --forward: a page of the other computer, here")
    v.kill()
    check(until(lambda: not page(), 8), "and not after it")
    web.kill()
    v = visitor("v", H["id"], "--record", "--chat", "hello from the line", "--wait", "6", log="v-record")
    v.done(40)
    check("hello from the line" in H["p"].text() or "hello" in H["p"].text(), "connect --chat: arrives", H["p"].text()[-200:])
    c, out = cli("v", "recordings")
    m = re.search(r"(\S.*\.orbitdesk-rec)", out)
    check(m, "connect --record, recordings: it is listed", out)
    if m:
        name = m.group(1).strip()
        full = name if os.path.exists(name) else str(next(iter(pathlib.Path.home().rglob("*.orbitdesk-rec")), next(iter(WORK.rglob("*.orbitdesk-rec")), name)))
        c, out = cli("v", "recordings", "export", full, WORK / "out.avi", "--fps", "10")
        k = sh(["ffprobe", "-v", "error", "-count_frames", "-show_entries", "stream=codec_name,width,height,nb_read_frames", "-of", "csv=p=0", WORK / "out.avi"], quiet=True)[1].strip()
        check((WORK / "out.avi").exists() and re.search(r"\d+,\d+,\d+", k), "recordings export: a video that another program reads", (out, k))


@part
def started_twice():
    """The program started while it runs."""
    d = xvfb(73, "1200x800")
    w = Win("twice", d)
    time.sleep(2)
    on(d, ["xdotool", "windowminimize", w.id])
    time.sleep(1)
    q = Proc([app()], "twice-second", env_of("twice", DISPLAY=d))
    time.sleep(8)
    n = on(d, "xdotool search --name '^Orbitdesk$' | wc -l")[1].strip()
    shot("cli-second-start", d)
    note("the program started a second time with the same settings: is the second one still there, windows, what it says", (q.alive(), n, q.text()[-400:]))
    w.p.stop()
    q.kill()


if __name__ == "__main__":
    main()
