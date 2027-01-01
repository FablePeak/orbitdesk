"""A Mac: settings changed by a command while a host runs: the command `orbitdesk host`, the program with its window, and the service of the person."""
import live, mac
from mac import *
from admin import *
from beside import *

live.PARTS.clear()
H = {}


@part
def begin():
    tools()
    check(install_app(), "installed")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    H["a"], H["second"] = Admin(), second_server()
    quiet_config("v")


@part
def without_a_service():
    for kind in ("the command", "the window"):
        name = "b-" + kind.split()[1]
        H["p"] = None

        def start():
            if H["p"]:
                H["p"].kill()
                time.sleep(1)
            # Without the server in its surroundings, which would count more than the settings.
            H["p"] = host(name, ORBITDESK_SERVER=None)[0] if kind == "the command" else Win(name, ORBITDESK_SERVER=None).p
            time.sleep(3)

        def stop():
            H["p"].kill()
            time.sleep(1)

        def broken():
            p = H["p"] = Proc([app()] + (["host"] if kind == "the command" else []), f"{name}-broken", env_of(name, ORBITDESK_SERVER=None))
            time.sleep(7)
            shot(f"{name}-broken")
            return p.text()[-900:] + (" (still runs)" if p.alive() else f" (ended, {p.p.poll()})")
        quiet_config(name)
        start()
        run = lambda *a: cli(name, *a, ORBITDESK_SERVER=None)
        beside(kind, run, WORK / name / "config.json", start, H["a"], H["second"])
        edges(kind, run, WORK / name / "config.json", stop, start, broken, H["a"])
        H["p"].kill()


@part
def as_a_service():
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    own = lambda *a: sh([app(), *a], 60, e)
    own("set-password", PW)
    d = pathlib.Path(re.search(r"(/[^\n]*orbitdesk[^\n]*)", sh("ls -d ~/Library/Application\\ Support/*rbitdesk* ~/.config/orbitdesk 2>/dev/null", quiet=True)[1]).group(1))
    f = d / "config.json"
    c = json.loads(f.read_text())
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en", last_id=None)
    f.write_text(json.dumps(c))
    plist = pathlib.Path.home() / "Library/LaunchAgents/app.orbitdesk.host.plist"
    c, out = own("service", "install", "--print")
    none = not plist.exists() and "app.orbitdesk.host" not in sh("launchctl list", quiet=True)[1]
    if not check(own("service", "install")[0] == 0, "service install"):
        return
    made = plist.read_text() if plist.exists() else ""
    check(c == 0 and "<plist" in out and none and made.strip() == out.strip(), "service install --print: shows the file it would write, and writes nothing", (c, none, out[-300:] if made.strip() != out.strip() else ""))

    def again():
        sh(f"launchctl kickstart -k gui/{os.getuid()}/app.orbitdesk.host", 60, quiet=True)
        time.sleep(6)
    time.sleep(6)
    beside("the service", own, f, again, H["a"], H["second"])

    def stop():
        own("service", "stop")
        time.sleep(2)

    def start():
        own("service", "start")
        time.sleep(6)

    def broken():
        start()
        logs = sorted((pathlib.Path.home() / "Library/Logs").glob("*rbitdesk*/**/*.log")) + sorted(d.glob("**/*.log"))
        return sh("launchctl print gui/$(id -u)/app.orbitdesk.host | grep -i 'state\\|exit'", quiet=True)[1][-300:], [p.read_text(errors="replace")[-600:] for p in logs]
    edges("the service", own, f, stop, start, broken, H["a"])
    own("service", "uninstall")
    # As root for the person, before the program was ever started and beside a running one.
    for first in ("with none there", "beside a running one"):
        n = "root-" + first.split()[0]
        (WORK / n).mkdir(exist_ok=True)
        p = None
        if first.startswith("beside"):
            quiet_config(n)
            p, i = host(n)
            time.sleep(2)
        c, out = sh(["sudo", "sh", "-c", f"umask 077; ORBITDESK_CONFIG_DIR={WORK / n} ORBITDESK_SERVER=ws://{SERVER} {app()} set-password Another-long-pass-8"], 30)
        mine = [x.name for x in (WORK / n).iterdir() if x.is_file() and x.stat().st_uid != os.getuid()]
        check(c == 0 and not mine, f"sudo orbitdesk set-password, umask 077, {first}: all its files belong to the person", (c, out[-200:], mine))
        if not p:
            p, i = host(n)
        v = visitor("v", i, "--wait", "1", log=f"v-{n}", pw="Another-long-pass-8")
        v.done(25)
        check("connected;" in v.text(), f"sudo orbitdesk set-password, umask 077, {first}: the person's program runs with it", v.text()[-200:])
        p.kill()


if __name__ == "__main__":
    main()
