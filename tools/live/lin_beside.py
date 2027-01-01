"""Linux: settings changed by a command while a host runs: the command `orbitdesk host`, the program with its window, the user's service and the system's."""
import getpass
import live
from live import *
import x11
from x11 import *
from admin import *
from beside import *

live.PARTS.clear()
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


@part
def without_a_service():
    for kind in ("the command", "the window"):
        name = "b-" + kind.split()[1]
        H["p"] = None

        def start():
            if H["p"]:
                H["p"].stop()
            if kind == "the command":
                H["p"], _ = host(name, DISPLAY=H["d"])
            else:
                H["p"] = Win(name, H["d"], **BUS).p
            time.sleep(3)
        start()
        beside(kind, lambda *a: cli(name, *a), WORK / name / "config.json", start, H["a"], H["second"])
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
        sh((["sudo", app()] if system else [app()]) + ["service", "uninstall"] + (["--system"] if system else []), 60, e)


if __name__ == "__main__":
    main()
