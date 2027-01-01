"""Removed and at once installed again, as a script of an administrator does it: whether all of it is there a moment later, the program that removes it too. This version and the released 0.1.2; for one person and for everyone."""
import shutil, sys, urllib.request, winreg
from win32 import *

# +old: the released 0.1.2 beside it.
OLD_TOO, sys.argv = "+old" in sys.argv, sys.argv[:1]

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
    H["this version"] = find("*-setup.exe")
    if not OLD_TOO:
        return
    H["0.1.2"] = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", H["0.1.2"])


def again(v, who, pause):
    d = PLACES[who]
    setup = [str(H[v]), "/S", who, "/NORUN"]
    run(setup)
    time.sleep(6)
    if not check(all((d / f).exists() for f in FILES), f"{v} {who}: installed (the check itself works)", sorted(x.name for x in d.glob("*")) if d.exists() else None):
        return
    was = {x.name for x in d.glob("*")}
    a = run([str(d / "uninstall.exe"), "/S"])
    time.sleep(pause)
    b = run(setup)
    first = {f: (d / f).exists() for f in FILES}
    time.sleep(7)
    after = {f: (d / f).exists() for f in FILES}
    check(a[0] == 0 and b[0] == 0 and all(after.values()), f"{v} {who}: removed, {pause} s later installed again: all of it is there 7 s later", dict(removed=a, installed=b, at_once=first, after=after, windows_would_start=entry(who)))
    check({x.name for x in d.glob("*")} == was, f"{v} {who}: and {pause} s: nothing else is there", sorted(x.name for x in d.glob("*")))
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


def ours():
    """What lies in the places an installer can leave something in."""
    e = os.environ
    places = [*PLACES.values(), *(d.parent for d in PLACES.values()), pathlib.Path(e["TEMP"]), pathlib.Path(e["SystemRoot"]) / "Temp", pathlib.Path(e["ProgramData"]), pathlib.Path(e["PUBLIC"]) / "Desktop", pathlib.Path(e["USERPROFILE"]) / "Desktop"]
    places += [pathlib.Path(e[v]) / "Microsoft/Windows/Start Menu/Programs" for v in ("APPDATA", "ProgramData")]
    return {str(x) for d in places if d.is_dir() for x in d.iterdir()} | {str(d) for d in PLACES.values() if d.exists()}


@part
def plainly_removed():
    """Installed, used once, removed: nothing of it is left, the last piece a few seconds later."""
    for v in ("this version", *(["0.1.2"] if OLD_TOO else [])):
        for who, d in PLACES.items():
            before = ours()
            run([str(H[v]), "/S", who, "/NORUN"])
            time.sleep(3)
            there = sorted(x.name for x in d.glob("*"))
            a = run([str(d / "uninstall.exe"), "/S"])
            time.sleep(8)
            left = sorted(ours() - before)
            check(len(there) >= 3 and a[0] == 0 and not left and not entry(who), f"{v} {who}: removed, and nothing of it is left 8 s later", dict(was=there, left=left, entry=entry(who)))


def waiting():
    """The hidden command that takes the last piece."""
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='cmd.exe'\" | Where-Object { $_.CommandLine -match 'uninstall.exe' -and $_.CommandLine -match 'ping' } | ForEach-Object { $_.CommandLine }"], capture_output=True, text=True).stdout
    return [x for x in out.splitlines() if x.strip()]


def box(pid, t=20):
    """The message box of this program."""
    return until(lambda: next((x for x in windows(pid) if x[2] == "#32770"), None), t, 0.3)


def says(h):
    out = []

    def one(c, _):
        b = C.create_unicode_buffer(400)
        u.GetWindowTextW(W.HWND(c), b, 400)
        out.append(b.value)
        return True
    u.EnumChildWindows(W.HWND(h), C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)(one), 0)
    return " | ".join(x for x in out if x)


@part
def by_hand():
    """As most people remove it: asked, Yes, and the last message left open for ten seconds."""
    for v in ("this version", *(["0.1.2"] if OLD_TOO else [])):
        for who, d in PLACES.items():
            before = ours()
            run([str(H[v]), "/S", who, "/NORUN"])
            time.sleep(4)
            p = subprocess.Popen([str(d / "uninstall.exe")])
            q = box(p.pid)
            if not check(q, f"{v} {who}, by hand: it asks first (the check itself works)", [x[2:4] for x in windows()]):
                p.kill()
                continue
            asked = says(q[0])
            u.PostMessageW(W.HWND(q[0]), 0x111, 6, 0)  # Yes
            r = until(lambda: (lambda b: b and b[0] != q[0] and b)(box(p.pid, 1)), 40, 0.3)
            said = r and says(r[0])
            shot(f"again-by-hand-{v.replace(' ', '-')}-{who[1:]}")
            time.sleep(10)
            during = dict(there=sorted(x.name for x in d.glob("*")), command=waiting())
            if r:
                u.PostMessageW(W.HWND(r[0]), 0x111, 2, 0)  # OK: the only button of such a box has Cancel's number
            t0 = time.time()
            until(lambda: p.poll() is not None, 10, 0.1)
            gone = until(lambda: not (ours() - before) and not waiting(), 15, 0.5)
            check(said and "was removed" in said and p.poll() == 0 and gone and not entry(who), f"{v} {who}, by hand, the last message open for 10 s: the file, the folder and the hidden command are gone within a few seconds", dict(asked=asked, said=said, while_open=during, after=round(time.time() - t0, 1), left=sorted(ours() - before), command=waiting(), code=p.poll()))
            p.kill()
            if d.exists():
                shutil.rmtree(d, ignore_errors=True)


@part
def both():
    for v in ("this version", *(["0.1.2"] if OLD_TOO else [])):
        for who in PLACES:
            for pause in (0, 1, 5):
                again(v, who, pause)


if __name__ == "__main__":
    main()
