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
            H["p"] = host(name)[0] if kind == "the command" else Win(name).p
            time.sleep(3)
        start()
        beside(kind, lambda *a: cli(name, *a), WORK / name / "config.json", start, H["a"], H["second"])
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
    own("service", "uninstall")


if __name__ == "__main__":
    main()
