"""Removed and at once installed again, as a script of an administrator does it: whether all of it is there a moment later, the program that removes it too. This version and the released 0.1.2; for one person and for everyone."""
import urllib.request, winreg
from win32 import *

H = {}
PLACES = {"/CURRENTUSER": pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Orbitdesk", "/ALLUSERS": pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk"}
FILES = ["orbitdesk.exe", "uninstall.exe"]


def run(line, t=90):
    t0 = time.time()
    try:
        c = subprocess.run(line, timeout=t).returncode
    except subprocess.TimeoutExpired:
        c = "still there"
    return c, round(time.time() - t0, 1)


def entry(who):
    """What Windows' list of apps starts to remove it."""
    root = winreg.HKEY_CURRENT_USER if who == "/CURRENTUSER" else winreg.HKEY_LOCAL_MACHINE
    try:
        with winreg.OpenKey(root, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Orbitdesk") as k:
            return winreg.QueryValueEx(k, "UninstallString")[0]
    except OSError:
        return None


@part
def begin():
    H["0.1.2"] = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", H["0.1.2"])
    H["this version"] = find("*-setup.exe")


def again(v, who, pause):
    d = PLACES[who]
    setup = [str(H[v]), "/S", who, "/NORUN"]
    run(setup)
    time.sleep(6)
    if not check(all((d / f).exists() for f in FILES), f"{v} {who}: installed (the check itself works)", sorted(x.name for x in d.glob("*")) if d.exists() else None):
        return
    a = run([str(d / "uninstall.exe"), "/S"])
    time.sleep(pause)
    b = run(setup)
    first = {f: (d / f).exists() for f in FILES}
    time.sleep(7)
    after = {f: (d / f).exists() for f in FILES}
    check(a[0] == 0 and b[0] == 0 and all(after.values()), f"{v} {who}: removed, {pause} s later installed again: all of it is there 7 s later", dict(removed=a, installed=b, at_once=first, after=after, windows_would_start=entry(who)))
    if not after["uninstall.exe"]:
        # What a person sees who removes it in Windows' settings.
        p = subprocess.Popen(f'cmd /c start "" {entry(who)}', shell=False)
        time.sleep(5)
        shot(f"again-{v.replace(' ', '-')}-{who[1:]}")
        note("  and the line from Windows' list then", [(x[3], x[2]) for x in windows() if x[2] == "#32770"])
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True)
        run(setup)
        time.sleep(4)
        check((d / "uninstall.exe").exists(), f"{v} {who}: installing once more brings it back")
    run([str(d / "uninstall.exe"), "/S"])
    time.sleep(6)


@part
def both():
    for v in ("this version", "0.1.2"):
        for who in PLACES:
            for pause in (0, 1, 5):
                again(v, who, pause)


if __name__ == "__main__":
    main()
