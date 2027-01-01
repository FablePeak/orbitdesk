"""Signing in to a Linux computer without a desktop: the system's own account and password, a desktop of its own, gone with the session. The account is made on this throwaway machine for it."""
import secrets
from live import *
import x11
from x11 import *

packages(*BASE, "xvfb", "xauth")
H = {}
WHO, WPW = "livelinux", "Ll-" + secrets.token_hex(8) + "x"


@part
def begin():
    check(install_app(), "installed")
    server()
    sh(f"sudo useradd -m -s /bin/bash {WHO}", quiet=True)
    subprocess.run(["sudo", "chpasswd"], input=f"{WHO}:{WPW}".encode(), check=True)
    # Openbox alone has no window to type into.
    sh(f"sudo -u {WHO} sh -c 'mkdir -p ~/.config/openbox; echo \"xterm -geometry 120x40+100+100 &\" > ~/.config/openbox/autostart'")
    note("desktops of this machine", sh("ls /usr/share/xsessions; ls -a /tmp/.X11-unix", quiet=True)[1])
    H["p"], H["id"] = root_host(linux_headless=True)


def root_host(**kv):
    """The host as the system's service has it: as root, with no display, and with a place for displays that the visitor's own here doesn't show up in."""
    sh(f"sudo chown -R $USER {WORK}/root 2>/dev/null", quiet=True)
    if not (WORK / "root" / "config.json").exists():
        quiet_config("root")
    change_config("root", **kv)
    sh(f"sudo chown -R root {WORK}/root", quiet=True)
    e = env_of("root", DISPLAY=None, XAUTHORITY=None, WAYLAND_DISPLAY=None)
    keep = [f"{k}={v}" for k, v in e.items() if k.startswith(("ORBITDESK", "RUST"))]
    line = "mkdir -p /tmp/.X11-unix; mount -t tmpfs tmpfs /tmp/.X11-unix; chmod 1777 /tmp/.X11-unix; exec \"$@\""
    p = Proc(["sudo", "env", "-u", "DISPLAY", "-u", "XAUTHORITY", *keep, "unshare", "-m", "-p", "-f", "--mount-proc", "sh", "-c", line, "sh", app(), "host"], "host-root", e)
    m = p.wait_for(r"ID: ([\w -]+?)   one-time", 30)
    if not m:
        raise RuntimeError("no host: " + p.text()[-500:])
    return p, re.sub(r"\s", "", m.group(1))


def of_the_account():
    # What is over but not yet taken note of: the made-up machine's first program is the host itself, which doesn't count the dead of others.
    return "\n".join(l for l in sh(f"ps -u {WHO} -o pid=,stat=,args=", quiet=True)[1].splitlines() if not re.match(r"\s*\d+\s+Z", l)).strip()


def last(v):
    return v.text().strip()[-300:]


@part
def from_the_command_line():
    v = visitor("v", H["id"], "--wait", "1", log="v-none")
    v.done(30)
    check("sign in to an account" in v.text() and not of_the_account(), "nobody given: it says that an account is needed, nothing starts", last(v))
    v = visitor("v", H["id"], "--linux-user", WHO, "--wait", "1", log="v-wrong", ORBITDESK_LINUX_PASSWORD="not-it")
    v.done(40)
    check("frame 1" not in v.text() and not of_the_account(), "a wrong password: refused, nothing starts", last(v))
    v = visitor("v", H["id"], "--linux-user", "root", "--wait", "1", log="v-root", ORBITDESK_LINUX_PASSWORD="not-it")
    v.done(40)
    check("frame 1" not in v.text(), "root with a wrong password: refused", last(v))
    f = OUT / "headless.png"
    v = visitor("v", H["id"], "--linux-user", WHO, "--snapshot", str(f), "--wait", "22", log="v-in", ORBITDESK_LINUX_PASSWORD=WPW)
    v.wait_for("frame 1:", 40)
    time.sleep(4)
    # A second visitor types: by now the desktop has its window.
    visitor("v2", H["id"], "--type", "id > /tmp/live-who; echo $DISPLAY $XAUTHORITY >> /tmp/live-who\n", "--wait", "2", log="v-types", ORBITDESK_LINUX_PASSWORD=WPW).done(30)
    w = until(lambda: sh("sudo cat /tmp/live-who", quiet=True)[1] if sh("sudo test -s /tmp/live-who", quiet=True)[0] == 0 else "", 15, 0.5) or ""
    pr = of_the_account()
    au = re.search(r"(/run/orbitdesk-headless/\S+)", w)
    perm = sh(f"sudo stat -c '%U %a' {au.group(1)}", quiet=True)[1].strip() if au else ""
    v.done(60)
    check(f.exists() and "Xvfb" in pr, "the right password: a desktop of that account starts and is shown", (pr[:300], last(v) if not f.exists() else ""))
    check(f"({WHO})" in w, "what the visitor types runs there as that account", w)
    check(perm == f"{WHO} 600", "only that account can open its display", perm)
    gone = until(lambda: not of_the_account(), 20, 0.5)
    check(gone, "the session ends: the desktop and everything in it is gone", of_the_account())


@part
def two_at_once():
    a = visitor("v", H["id"], "--linux-user", WHO, "--wait", "25", log="v-two-a", ORBITDESK_LINUX_PASSWORD=WPW)
    check(a.wait_for("frame 1:", 40), "the first is in", last(a))
    b = visitor("v2", H["id"], "--wait", "3", log="v-two-b")
    b.done(40)
    note("a second visitor while the desktop runs, without an account", last(b))
    c = visitor("v2", H["id"], "--linux-user", WHO, "--wait", "3", log="v-two-c", ORBITDESK_LINUX_PASSWORD=WPW)
    c.done(40)
    n = of_the_account().count("Xvfb")
    check("frame 1:" in c.text() and n == 1, "a second one sees the same desktop", (n, last(c)))
    check(a.alive(), "the first goes on when the second leaves")
    a.kill()
    gone = until(lambda: not of_the_account(), 150, 1)
    check(gone, "the visitor's program is killed: the desktop is gone", of_the_account()[:200])


@part
def in_the_window():
    """The same in the program's window."""
    quiet_config("visitor")
    w = H["w"] = Win("visitor", xvfb(61))
    w.home()
    w.enter(H["id"])
    since = len(w.p.text())
    w.key("Return", wait=1)
    w.password(since)
    ok = w.sees("Sign in to the Linux", 20)
    w.shot("headless-question")
    if not check(ok, "the window asks for the account there", text_of(w.shot("look"))[:400]):
        return
    w.type(WHO)
    w.key("Tab")
    w.type("not-it")
    w.key("Return", wait=4)
    w.shot("headless-wrong")
    t = text_of(w.shot("look"))
    check("Sign in to the Linux" in t and not of_the_account(), "a wrong password: it asks again", t[:500])
    # The cursor is in the first box then, with the name still there or not.
    w.key("ctrl+a", "BackSpace")
    w.type(WHO)
    w.key("Tab")
    w.key("ctrl+a", "BackSpace")
    w.type(WPW)
    w.key("Return", wait=3)
    ok = until(lambda: "Xvfb" in of_the_account(), 20)
    time.sleep(5)
    w.shot("headless-in")
    check(ok, "the right one: the desktop is there", text_of(w.shot("look"))[:300])
    sh("sudo rm -f /tmp/live-who", quiet=True)
    x, y, ww, h = w.geo()
    w.at(x + 72 + (ww - 72) * 0.25, y + 90 + (h - 90) * 0.35)
    w.type("id > /tmp/live-who")
    w.key("Return")
    got = until(lambda: WHO in sh("sudo cat /tmp/live-who", quiet=True)[1], 10)
    check(got, "and takes the keys typed in the window", sh("sudo cat /tmp/live-who", quiet=True)[1])
    w.tool("disconnect", wait=2)
    w.shot("headless-after")
    check(until(lambda: not of_the_account(), 20, 0.5), "Disconnect: the desktop is gone", of_the_account()[:200])


@part
def switched_off():
    sh("sudo pkill -KILL -x orbitdesk", quiet=True)
    H["p"].done(10)
    if H.get("w"):
        H["w"].p.stop()
    H["p"], H["id"] = root_host(linux_headless=False)
    v = visitor("v", H["id"], "--linux-user", WHO, "--wait", "2", log="v-off", ORBITDESK_LINUX_PASSWORD=WPW)
    v.done(40)
    check("frame 1:" not in v.text() and not of_the_account(), "switched off: no desktop is started", last(v))


if __name__ == "__main__":
    main()
