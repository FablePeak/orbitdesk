"""Row 110 on Linux: start with the system from Settings, the user's service, the system's service, each after signing in again, and what is left behind."""
import getpass
from live import *
import x11
from x11 import *

packages(*BASE, "libpam-systemd", "lightdm", "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-input-libinput", "xserver-xorg-legacy")
H = {}
HOME = pathlib.Path.home()
UNIT = HOME / ".config/systemd/user/orbitdesk.service"
ME = getpass.getuser()
CFG = HOME / ".config/orbitdesk"


def own(*args, t=60, quiet=False):
    """The program with the usual settings folder, as a person starts it."""
    e = dict(os.environ, XDG_RUNTIME_DIR=f"/run/user/{os.getuid()}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{os.getuid()}/bus")
    e.pop("ORBITDESK_CONFIG_DIR", None)
    return sh([app(), *args], t, e, quiet)


def sc(cmd, quiet=False):
    return sh(cmd, 30, dict(os.environ, XDG_RUNTIME_DIR=f"/run/user/{os.getuid()}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{os.getuid()}/bus"), quiet)


@part
def begin():
    check(install_app(), "installed")
    server()
    sh(f"sudo loginctl enable-linger {ME}; loginctl list-sessions")
    own("set-password", PW, quiet=True)
    c = json.loads((CFG / "config.json").read_text())
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
    (CFG / "config.json").write_text(json.dumps(c))
    H["d"] = xvfb(80)
    sc(f"systemctl --user import-environment DISPLAY; systemctl --user set-environment DISPLAY={H['d']}")
    note("status before", own("service", "status")[1])


def reach(what, t=25):
    """A visitor can connect to this computer."""
    i = None
    for _ in range(int(t)):
        i = json.loads((CFG / "config.json").read_text()).get("last_id")
        if i:
            break
        time.sleep(1)
    for _ in range(4):
        f = OUT / f"service-{re.sub(r'[^a-z]+', '-', what.lower())}.png"
        v = visitor("v", i or "000", "--wait", "1", "--snapshot", f, log="v-" + re.sub(r"[^a-z]+", "-", what.lower()))
        v.done(30)
        if "connected;" in v.text() and f.exists():
            return check(True, what, v.text().strip()[-200:])
        time.sleep(3)
    return check(False, what, v.text()[-500:])


@part
def switch_in_settings():
    """The switch "Start with the system"."""
    e = dict(os.environ, DISPLAY=H["d"], XDG_RUNTIME_DIR=f"/run/user/{os.getuid()}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{os.getuid()}/bus")
    e.pop("ORBITDESK_CONFIG_DIR", None)
    w = Win.__new__(Win)
    w.name, w.d, w.p = "service-window", H["d"], Proc([app()], "service-window", e)
    w.id = until(lambda: w.find("Orbitdesk"), 30)
    time.sleep(3)
    w.click(36, w.geo()[3] - 101, wait=1.5)
    f = w.shot("service-settings")
    p = where(f, "Start with the system")
    if not check(p, "Settings has Start with the system", text_of(f)[:500]):
        return
    w.click(884, 385, wait=3)
    f = w.shot("service-on")
    check(UNIT.exists(), "switched on: the service is written", sc("systemctl --user is-enabled orbitdesk; systemctl --user is-active orbitdesk", True)[1])
    note("words", text_of(f)[:500])
    say(UNIT.read_text() if UNIT.exists() else "no unit")
    w.click(884, 385, wait=3)
    w.shot("service-off")
    check(not UNIT.exists() and "could not be found" in sc("systemctl --user status orbitdesk", True)[1], "switched off: nothing is left of it", sc("systemctl --user status orbitdesk; ls -R ~/.config/systemd", True)[1])
    w.p.stop()


@part
def user_service():
    c, out = own("service", "install")
    check(c == 0 and "running" in own("service", "status")[1], "orbitdesk service install: installed and running", out)
    reach("a session through the service")
    # The window opens: the service steps aside, and comes back after it.
    e = dict(os.environ, DISPLAY=H["d"])
    e.pop("ORBITDESK_CONFIG_DIR", None)
    p = Proc([app()], "service-beside", e)
    time.sleep(6)
    reach("a session while the window is open too")
    shot("service-beside", H["d"])
    p.stop()
    time.sleep(4)
    reach("a session after the window was closed again")
    # It is killed: systemd starts it again.
    sh("pkill -9 -f 'orbitdesk host --service'", quiet=True)
    time.sleep(5)
    reach("a session after the service's program was killed")
    # Signing out and in again: the user's manager ends and starts.
    sh(f"sudo systemctl restart user@{os.getuid()}.service", quiet=True)
    time.sleep(3)
    sc(f"systemctl --user set-environment DISPLAY={H['d']}")
    time.sleep(5)
    check("active" == sc("systemctl --user is-active orbitdesk")[1].strip(), "it starts by itself when the user's session starts again")
    sc("journalctl --user -u orbitdesk -n 30 --no-pager")
    reach("a session after signing in again")
    c, out = own("service", "stop")
    check("not running" in own("service", "status")[1], "service stop", out)
    own("service", "start")
    c, out = own("service", "uninstall")
    check(c == 0 and not UNIT.exists() and not sh("pgrep -f '[h]ost --service'", quiet=True)[1].strip(), "service uninstall: no file, no program left", out)
    sh(f"ls -laR {HOME}/.config/systemd/user")
    note("status after", own("service", "status")[1])


@part
def user_service_with_no_display_known():
    """Just after a start: does the unit find the X display when the user's manager wasn't told of it?"""
    sc("systemctl --user unset-environment DISPLAY XAUTHORITY")
    own("service", "install", quiet=True)
    time.sleep(6)
    sc("systemctl --user status orbitdesk --no-pager; journalctl --user -u orbitdesk -n 15 --no-pager")
    v = visitor("v", json.loads((CFG / "config.json").read_text())["last_id"], "--wait", "1", "--snapshot", OUT / "service-nodisplay.png", log="v-nodisplay")
    v.done(30)
    note("a user service when systemd wasn't told of the display", v.text()[-400:])
    own("service", "uninstall", quiet=True)


@part
def system_service():
    """A computer that signs in to X11 by itself: lightdm with auto-login, and the system's unit."""
    sh("sudo mkdir -p /etc/lightdm/lightdm.conf.d /usr/share/xsessions")
    (WORK / "auto.conf").write_text(f"[Seat:*]\nautologin-user={ME}\nautologin-user-timeout=0\nuser-session=openbox\nxserver-command=X -config dummy.conf -ac\n")
    sh(f"sudo cp {WORK}/auto.conf /etc/lightdm/lightdm.conf.d/50-auto.conf; sudo groupadd -f autologin; sudo gpasswd -a {ME} autologin; echo allowed_users=anybody | sudo tee /etc/X11/Xwrapper.config")
    d = xorg(50, wm=False)  # writes dummy.conf and shows that it works
    sh("sudo pkill Xorg", quiet=True)
    sh("echo /usr/sbin/lightdm | sudo tee /etc/X11/default-display-manager; sudo systemctl restart lightdm; sleep 8; loginctl list-sessions; ls -la ~/.Xauthority; sudo tail -5 /var/log/lightdm/lightdm.log")
    note("the desktop that signs in by itself", on(":0", "xdpyinfo | grep dimensions; xsetroot -solid '#205080'; xprop -root _NET_WM_NAME _NET_SUPPORTING_WM_CHECK")[1])
    e = dict(os.environ, SUDO_USER=ME, DISPLAY="")
    c, out = sh(["sudo", "--preserve-env=SUDO_USER", app(), "service", "install", "--system", "--user", ME], 60)
    check(c == 0, "service install --system", out)
    sh("cat /etc/systemd/system/orbitdesk.service")
    time.sleep(5)
    reach("a session through the system's service")
    # As after a restart: the display goes, the service too, and both come again in the system's order.
    sh("sudo systemctl stop orbitdesk; sudo systemctl stop lightdm; sleep 2; sudo systemctl isolate multi-user.target; sleep 2; sudo systemctl isolate graphical.target; sleep 10; systemctl is-active orbitdesk lightdm graphical.target")
    reach("a session after the system came up again")
    sh("sudo journalctl -u orbitdesk -n 30 --no-pager")
    c, out = sh(["sudo", app(), "service", "uninstall"], 60)
    check(c == 0 and not os.path.exists("/etc/systemd/system/orbitdesk.service") and not sh("pgrep -f '[h]ost --service'", quiet=True)[1].strip(), "uninstall: nothing left of the system's service", sh("systemctl status orbitdesk; ls -la /etc/systemd/system/graphical.target.wants", quiet=True)[1])


hosts = lambda: set(sh("pgrep -f '[o]rbitdesk host'", quiet=True)[1].split())


def both_on():
    own("service", "install", quiet=True)
    sh(["sudo", "--preserve-env=SUDO_USER", app(), "service", "install", "--system", "--user", ME], 60)
    time.sleep(4)


def over_a_session(cmd, log):
    """A package handled from a terminal of one of the program's own sessions, which ends with it."""
    i = json.loads((CFG / "config.json").read_text()).get("last_id")
    v = visitor("v", i, "--terminal", f"{cmd} > {WORK}/{log}.txt 2>&1; echo ended $? >> {WORK}/{log}.txt", "--wait", "40", log=f"v-{log}")
    until(lambda: (WORK / f"{log}.txt").exists() and "ended" in (WORK / f"{log}.txt").read_text(), 90, 1)
    t = (WORK / f"{log}.txt").read_text() if (WORK / f"{log}.txt").exists() else "never ran: " + v.text()[-400:]
    say(t[-1500:])
    time.sleep(15)
    v.stop()
    return t


@part
def package_upgraded():
    """A newer package over this one while both services run, from outside and from a session of the program itself."""
    deb = find("*.deb")
    both_on()
    a = hosts()
    sh(f"sudo dpkg -i {deb} 2>&1 | tail -5")
    time.sleep(6)
    b = hosts()
    old = sh("for p in $(pgrep -f '[o]rbitdesk host'); do sudo readlink /proc/$p/exe; done", quiet=True)[1]
    check(a and b and not a & b and "deleted" not in old, "upgraded: the services run the new program", (a, b, old))
    reach("a session after the package was upgraded")
    a = hosts()
    t = over_a_session(f"sudo dpkg -i {deb}", "upgrade-inside")
    b = hosts()
    old = sh("for p in $(pgrep -f '[o]rbitdesk host'); do sudo readlink /proc/$p/exe; done", quiet=True)[1]
    check("ended 0" in t and sh("dpkg-query -W -f '${Status}' orbitdesk", quiet=True)[1].strip() == "install ok installed", "upgraded from one of its own sessions: the package manager comes to its end", t[-300:])
    check(b and not a & b and "deleted" not in old, "and the services run the new program after it", (a, b, old))
    reach("a session after it was upgraded from a session")


def gone(what):
    time.sleep(4)
    t = sc("systemctl --user is-active orbitdesk; systemctl --user is-enabled orbitdesk; pgrep -af '[o]rbitdesk'; ls ~/.config/systemd/user; systemctl is-active orbitdesk; systemctl is-enabled orbitdesk; ls -l /etc/systemd/system/orbitdesk.service; ls /run/orbitdesk*", True)[1]
    check(not hosts() and not UNIT.exists() and not os.path.exists("/etc/systemd/system/orbitdesk.service"), what, t)


@part
def package_removed():
    """The package goes while both services are on."""
    deb = find("*.deb")
    both_on()
    t = over_a_session("sudo apt-get remove -y -qq orbitdesk", "remove-inside")
    check("ended 0" in t, "removed from one of its own sessions: the package manager comes to its end", t[-300:])
    gone("and both services and the program are gone after it")
    sh(f"sudo dpkg -i {deb} 2>&1 | tail -3")
    both_on()
    check(hosts(), "installed again, both services on", hosts())
    sh("sudo apt-get remove -y -qq orbitdesk 2>&1 | tail -3")
    gone("removed: both services and the program are gone")
    check((CFG / "config.json").exists(), "the settings stay after removing")
    os.environ["LIVE_APP"] = find("orbitdesk")
    import live
    live.APP = None
    i = json.loads((CFG / "config.json").read_text()).get("last_id")
    v = visitor("v", i, "--wait", "1", log="v-gone")
    v.done(30)
    check("connected;" not in v.text(), "nobody reaches this computer any more", v.text()[-200:])
    sh("sudo apt-get purge -y -qq orbitdesk 2>&1 | tail -3")
    check(not CFG.exists(), "purged: the settings are gone too", sh(f"ls -la {CFG}", quiet=True)[1])


if __name__ == "__main__":
    main()
