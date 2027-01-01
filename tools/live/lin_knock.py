"""Direct access switched off while somebody knocks at the port all the time: by the command, in the window, and by the organization. It is shut soon, opens again, and a session that came in by it goes on. And whether a text box lets one go back in it."""
import lin_rules as R
from lin_rules import *
import live, socket, threading

live.PARTS.clear()
PORT = 21801


class Knocker:
    """A connection every fifth of a second, closed at once: [(when, whether somebody took it)]."""

    def __init__(self):
        self.seen, self.stop = [], False
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        while not self.stop:
            try:
                socket.create_connection(("127.0.0.1", PORT), 1).close()
                ok = True
            except OSError:
                ok = False
            self.seen.append((time.time(), ok))
            time.sleep(0.2)

    def turns(self, to, since, t):
        """Seconds from `since` until the port is open (or shut) and stays so for two seconds."""
        def steady():
            last = [s for s in self.seen if s[0] > time.time() - 2]
            return len(last) > 5 and all(s[1] == to for s in last)
        if not until(steady, t + 2, 0.1):
            return None
        other = [s[0] for s in self.seen if s[1] != to and s[0] > since]
        return round((other[-1] if other else since) - since, 1)


def both_ways(what, off, on_):
    K = Knocker()
    try:
        since = time.time()
        if not check(K.turns(True, since, 8) is not None, f"{what}: open before, while somebody knocks (the check itself works)", K.seen[-3:]):
            return
        v = visitor("v", f"127.0.0.1:{PORT}", "--wait", "60", log=f"v-in-{re.sub('[^a-z]', '', what)}")
        check(v.wait_for("connected;", 15), f"{what}: a session comes in by it", v.text()[-300:])
        since = time.time()
        off()
        t = K.turns(False, since, 15)
        check(t is not None and t <= 6, f"{what}: switched off, somebody knocking five times a second: shut within a few seconds", f"{t} s")
        n = v.text().count("frame ")
        on(H["d"], "xsetroot -solid '#a03060'; sleep 1; xsetroot -solid '#30a060'")
        time.sleep(3)
        check(v.alive() and "ended" not in v.text()[-400:] and v.text().count("frame ") > n, f"{what}: and the session that had come in by it goes on", v.text()[-200:])
        w = visitor("v2", f"127.0.0.1:{PORT}", "--wait", "1", log="v-not-in")
        w.done(20)
        check("connected;" not in w.text(), f"{what}: nobody new gets in", w.text()[-200:])
        since = time.time()
        on_()
        t = K.turns(True, since, 15)
        check(t is not None and t <= 6, f"{what}: switched on again: open within a few seconds", f"{t} s")
        v.kill()
    finally:
        K.stop = True


@part
def begin():
    R.begin()
    H["p"].stop()
    change_config("host", direct_access=True, direct_port=PORT)
    H["p"], H["id"] = host("host", **H["env"])


@part
def by_the_command():
    both_ways("the command", lambda: cli("host", "direct-access", "off"), lambda: cli("host", "direct-access", "on"))


@part
def by_the_organization():
    a = H["a"] = Admin()
    both_ways("the organization", lambda: a.rule(allow_direct="0"), lambda: a.rule())
    H["p"].stop()


@part
def in_the_window():
    w = H["w"] = Win("host", H["d"], PATH=H["env"]["PATH"])
    w.click_text("Settings", wait=1.2)
    w.click_text("Network", wait=1.2)
    f = w.shot("knock-network")
    ws = words(f)
    row = next((x for i, x in enumerate(ws) if x[0] == "Enable" and i + 2 < len(ws) and ws[i + 1][0] == "direct"), None)
    if not check(row, "Settings, Network: Enable direct IP access", text_of(f)[:400]):
        return

    def press():
        was = config("host").get("direct_access")
        w.at(row[1] + 569, row[2] + row[4] // 2, wait=0.2)
        return until(lambda: config("host").get("direct_access") != was, 3, 0.1)

    def must():
        if not press():
            w.shot("knock-not-switched")
            raise RuntimeError("the switch wasn't hit")
    both_ways("the window", must, must)
    w.shot("knock-network-after")


@part
def a_text_box():
    """Whether one can go back in what was typed, with the keys and the mouse, and mark a part."""
    w = H["w"]
    w.click_text("Home", wait=1.2)
    w.click_text("Enter Remote ID", wait=0.5)
    k = lambda *ks: [on(w.d, ["xdotool", "key", x]) for x in ks]
    w.type("12345678")
    k("Left", "Left", "Left")
    w.type("9")
    time.sleep(0.5)
    f = w.shot("box-left")
    check("123459678" in text_of(f).replace(" ", ""), "the left arrow goes back, and what is typed comes in between", text_of(f)[:200])
    k("Home")
    w.type("0")
    k("End", "BackSpace", "shift+Left", "shift+Left")
    w.type("4")
    time.sleep(0.5)
    f = w.shot("box-marked")
    check("01234594" in text_of(f).replace(" ", ""), "Home, End, and a part marked with Shift and typed over", text_of(f)[:200])
    w.p.stop()


if __name__ == "__main__":
    main()
