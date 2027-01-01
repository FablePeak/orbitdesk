"""Windows: settings changed by a command while a host runs: the service, and the program with its window."""
import live
import win_service as S
from win32 import *
from admin import *
from beside import *

live.PARTS.clear()
H = {}


@part
def begin():
    set_resolution(1920, 1080)
    server()
    H["a"], H["second"] = Admin(), second_server()
    quiet_config("v")


@part
def the_service():
    d = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk live"
    d.mkdir(exist_ok=True)
    shutil.copy(app(), d / "orbitdesk.exe")
    sh(["icacls", str(d), "/setowner", "*S-1-5-32-544", "/T"], quiet=True)
    sh(["icacls", str(d), "/reset", "/T"], quiet=True)
    old, live.APP = app(), str(d / "orbitdesk.exe")
    try:
        S.own("set-password", PW, quiet=True)
        f = S.cfgdir() / "config.json"
        c = json.loads(f.read_text(encoding="utf-8"))
        c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
        f.write_text(json.dumps(c), encoding="utf-8")
        if not check(S.own("service", "install")[0] == 0 and until(lambda: "--service" in S.procs(), 20, 1), "the service runs", S.procs()):
            return

        def again():
            sh("sc stop Orbitdesk", quiet=True)
            until(lambda: "STOPPED" in sh("sc query Orbitdesk", quiet=True)[1], 40, 0.5)
            sh("sc start Orbitdesk", quiet=True)
            until(lambda: "--service" in S.procs(), 20, 1)
            time.sleep(6)
        time.sleep(4)
        beside("the service", lambda *a: S.own(*a), f, again, H["a"], H["second"])
        S.own("service", "uninstall")
    finally:
        live.APP = old


@part
def the_window():
    H["p"] = None

    def start():
        if H["p"]:
            H["p"].p.kill()
            time.sleep(1)
        H["p"] = Win("b-window")
        time.sleep(3)
    start()
    beside("the window", lambda *a: cli("b-window", *a), WORK / "b-window/config.json", start, H["a"], H["second"])


if __name__ == "__main__":
    main()
