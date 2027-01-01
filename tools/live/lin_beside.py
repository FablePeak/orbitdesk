"""Linux: settings changed by a command while a host runs: the command `orbitdesk host`, the program with its window, the user's service and the system's."""
import getpass
import live
from live import *
import x11
from x11 import *
from admin import *
from beside import *

live.PARTS.clear()
ALL_012 = os.environ.get("LIVE_ALL_012")
packages(*BASE, "libpam-systemd")
H = {}
ME = getpass.getuser()
BUS = dict(XDG_RUNTIME_DIR=f"/run/user/{os.getuid()}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{os.getuid()}/bus")
CFG = pathlib.Path.home() / ".config/orbitdesk/config.json"


@part
def begin():
    check(install_app(), "installed")
    server()
    H["a"], H["second"] = Admin(), second_server()
    H["d"] = xvfb(85)
    quiet_config("v")
    if ALL_012:
        # Command, host and visitor are the released one: what its notes say about it.
        live.APP = old_program()
        sh([app(), "service", "status"])


@part
def without_a_service():
    for kind in ("the command", "the window"):
        name = "b-" + kind.split()[1]
        H["p"] = None

        def start():
            if H["p"]:
                H["p"].stop()
            # Without the server in its surroundings, which would count more than the settings.
            if kind == "the command":
                H["p"], _ = host(name, DISPLAY=H["d"], ORBITDESK_SERVER=None)
            else:
                H["p"] = Win(name, H["d"], ORBITDESK_SERVER=None, **BUS).p
            time.sleep(3)

        def broken():
            p = H["p"] = Proc([app()] + (["host"] if kind == "the command" else []), f"{name}-broken", env_of(name, DISPLAY=H["d"], ORBITDESK_SERVER=None, **BUS))
            time.sleep(6)
            shot(f"{name}-broken", H["d"])
            return p.text()[-900:] + (" (still runs)" if p.alive() else f" (ended, {p.p.poll()})")
        quiet_config(name)
        start()
        run = lambda *a: cli(name, *a, ORBITDESK_SERVER=None)
        beside(kind, run, WORK / name / "config.json", start, H["a"], H["second"])
        ALL_012 or edges(kind, run, WORK / name / "config.json", lambda: H["p"].stop(), start, broken, H["a"])
        H["p"].stop()


@part
def as_a_service():
    e = dict(os.environ, **BUS)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    own = lambda *a: sh([app(), *a], 60, e)
    sh(f"sudo loginctl enable-linger {ME}", quiet=True)
    for system in (False, True):
        what = "the system's service" if system else "the user's service"
        own("set-password", PW)
        c = json.loads(CFG.read_text())
        c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en", last_id=None)
        CFG.write_text(json.dumps(c))
        if system:
            c, out = sh(["sudo", app(), "service", "install", "--system", "--user", ME], 60)
            sh(f"sudo sed -i '/\\[Service\\]/a Environment=DISPLAY={H['d']}' /etc/systemd/system/orbitdesk.service; sudo systemctl daemon-reload; sudo systemctl restart orbitdesk", quiet=True)
        else:
            sh(["systemctl", "--user", "set-environment", f"DISPLAY={H['d']}"], 20, e)
            c, out = own("service", "install")
        if not check(c == 0, f"{what} installed", out):
            continue

        def again():
            sh("sudo systemctl restart orbitdesk" if system else "systemctl --user restart orbitdesk", 60, e, True)
            time.sleep(6)
        time.sleep(6)
        beside(what, own, CFG, again, H["a"], H["second"])
        ctl = "sudo systemctl" if system else "systemctl --user"

        def broken():
            sh(f"{ctl} start orbitdesk", 60, e, True)
            time.sleep(8)
            return sh(f"{ctl} status orbitdesk --no-pager -n 12; sudo journalctl --no-pager -n 30 | grep -i orbitdesk", 30, e, True)[1][-1500:]
        ALL_012 or edges(what, own, CFG, lambda: sh(f"{ctl} stop orbitdesk", 60, e, True), again, broken, H["a"])
        sh((["sudo", app()] if system else [app()]) + ["service", "uninstall"] + (["--system"] if system else []), 60, e)


@part
def an_older_one_left_running():
    """0.1.2 doesn't follow the file: the command has to say so, but only where that one shares the computer."""
    if ALL_012:
        return
    new = app()
    cfg = lambda n: json.loads((WORK / n / "config.json").read_text())
    for sudo in (False, True):
        n = "left-sudo" if sudo else "left"
        live.APP = old_program()
        p, i = host(n, DISPLAY=H["d"])
        live.APP = new
        time.sleep(2)
        root = ["sudo", "env", f"ORBITDESK_CONFIG_DIR={WORK / n}"] if sudo else []
        c, out = sh([*root, new, "set-password", "Another-long-pass-7"], 30, env_of(n))
        check(c != 0 and "older version" in out, f"0.1.2 left running{', the command as root' if sudo else ''}: set-password says that it isn't in effect, and fails", (c, out[-300:]))
        p.stop()
        # The new version in its place, with what that left in the folder.
        p, i = host(n, DISPLAY=H["d"])
        time.sleep(2)
        st = {f.name: (f.stat().st_uid, oct(f.stat().st_mode & 0o777)) for f in (WORK / n).iterdir() if f.is_file()}
        c, out = sh([*root, new, "set-password", "Another-long-pass-8"], 30, env_of(n))
        v = visitor("v", i, "--wait", "1", log=f"v-{n}", pw="Another-long-pass-8")
        v.done(25)
        check(c == 0 and "connected;" in v.text(), f"this version in its place{', the command as root' if sudo else ''}: set-password works and says so", (c, out[-300:], v.text()[-100:], st))
        owner = (WORK / n / "config.json").stat().st_uid
        check(owner == os.getuid(), f"the settings still belong to the person{' after a command as root' if sudo else ''}", owner)
        p.stop()
        sh(["sudo", "chown", "-R", str(os.getuid()), WORK / n], quiet=True)
    # Root first, with the person's own folder, where there is nothing yet; then the person starts the program.
    n = "root-first"
    (WORK / n).mkdir()
    quiet_config(n)
    c0 = (WORK / n / "config.json").read_text()
    for first in ("with settings there", "with none there", "with settings there, umask 077", "with none there, umask 077", "beside a running one, umask 077"):
        if "none" in first:
            shutil.rmtree(WORK / n)
            (WORK / n).mkdir()
        elif "umask" in first:
            sh(["sudo", "chown", "-R", str(os.getuid()), WORK / n], quiet=True)
            shutil.rmtree(WORK / n)
            quiet_config(n)
        up = None
        if "beside" in first:
            # As it was before there were such files: root's command makes them.
            up, j = host(n, log=f"{n}-beside", DISPLAY=H["d"])
            time.sleep(2)
        c, out = sh(["sudo", "sh", "-c", ("umask 077; " if "umask" in first else "") + f"ORBITDESK_CONFIG_DIR={WORK / n} ORBITDESK_SERVER=ws://{SERVER} {new} set-password Another-long-pass-8"], 30)
        mine = [f.name for f in (WORK / n).iterdir() if f.is_file() and f.stat().st_uid != os.getuid()]
        check(c == 0 and not mine, f"sudo orbitdesk set-password, {first}: all its files belong to the person", (c, out[-200:], mine))
        if up:
            v = visitor("v", j, "--wait", "1", log=f"v-{n}", pw="Another-long-pass-8")
            v.done(25)
            check("connected;" in v.text(), f"sudo orbitdesk set-password, {first}: the running one takes it", v.text()[-200:])
            up.stop()
        st = {f.name: (f.stat().st_uid, oct(f.stat().st_mode & 0o777)) for f in (WORK / n).iterdir() if f.is_file()}
        note(f"sudo orbitdesk set-password first, {first}: what it leaves", (c, out[-200:], st))
        p = Proc([new, "host"], f"{n}-{re.sub('[^a-z0-9]+', '-', first)}", env_of(n, DISPLAY=H["d"]))
        ok = until(lambda: re.search(r"ID: ([\d ]+\d)", p.text()), 20)
        i = ok and ok.group(1).replace(" ", "")
        if check(ok, f"sudo orbitdesk set-password first, {first}: then the person's own program starts", p.text()[-400:]):
            v = visitor("v", i, "--wait", "1", log=f"v-{n}", pw="Another-long-pass-8")
            v.done(25)
            check("connected;" in v.text(), f"sudo orbitdesk set-password first, {first}: and the password holds", v.text()[-200:])
            c, out = cli(n, "set-password", "Another-long-pass-9")
            v = visitor("v", i, "--wait", "1", log=f"v-{n}-2", pw="Another-long-pass-9")
            v.done(25)
            check(c == 0 and "connected;" in v.text(), f"sudo orbitdesk set-password first, {first}: a change by the person afterwards counts, and says so", (c, out[-300:], v.text()[-120:]))
        p.stop()
    # Here 0.1.2 only looks at another computer; nobody is shared under these settings.
    live.APP = old_program()
    hp, i = host("left-other", DISPLAY=H["d"])
    v = visitor("left-visitor", i, "--wait", "15", log="left-visitor")
    v.wait_for("connected;", 20)
    live.APP = new
    c, out = cli("left-visitor", "set-password", "Another-long-pass-7")
    check(c == 0, "0.1.2 that only looks at another computer: the command works", (c, out[-300:]))
    v.kill()
    hp.stop()


if __name__ == "__main__":
    main()
