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

        def stop():
            sh("sc stop Orbitdesk", quiet=True)
            until(lambda: "STOPPED" in sh("sc query Orbitdesk", quiet=True)[1], 40, 0.5)

        def broken():
            sh("sc start Orbitdesk", quiet=True)
            time.sleep(10)
            logs = [p for p in [*pathlib.Path(os.environ["ProgramData"]).glob("Orbitdesk/**/*.log"), *f.parent.glob("**/*.log")]]
            return S.procs(), sh("sc query Orbitdesk", quiet=True)[1][-200:], [p.read_text(encoding="utf-8", errors="replace")[-600:] for p in logs]
        edges("the service", lambda *a: S.own(*a), f, stop, again, broken, H["a"])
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
        H["p"] = Win("b-window", ORBITDESK_SERVER=None)
        time.sleep(3)

    def stop():
        H["p"].p.kill()
        time.sleep(1)

    def broken():
        p = Proc([app()], "b-window-broken", env_of("b-window", ORBITDESK_SERVER=None))
        time.sleep(7)
        said = p.text()[-900:] + (" (still runs)" if p.alive() else f" (ended, {p.p.poll()})")
        shot("b-window-broken")
        said += " | windows: " + str([w[3] for w in windows(p.pid)])
        p.kill()
        return said
    quiet_config("b-window")
    start()
    run = lambda *a: cli("b-window", *a, ORBITDESK_SERVER=None)
    beside("the window", run, WORK / "b-window/config.json", start, H["a"], H["second"])
    edges("the window", run, WORK / "b-window/config.json", stop, start, broken, H["a"])


if __name__ == "__main__":
    main()
