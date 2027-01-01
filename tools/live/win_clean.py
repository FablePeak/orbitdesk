"""A Windows nobody has put anything on: no Microsoft C runtime in the system folder, which other programs bring and Windows itself doesn't.
The files are moved away for the time of the check. The released 0.1.2 and this version: does the installer start, does the program?"""
import urllib.request
import live
from win32 import *

SYS = pathlib.Path(os.environ["SystemRoot"]) / "System32"
MINE = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Orbitdesk" / "orbitdesk.exe"
H = {}


def code(c):
    return None if c is None else hex(c & 0xFFFFFFFF)


# As on a computer with nothing but Windows: other programs' folders are in this machine's PATH, with a C runtime in some.
BARE = {**os.environ, "PATH": f"{SYS};{SYS.parent};{SYS}\\Wbem;{SYS}\\WindowsPowerShell\\v1.0"}


def run(args, name, t=90):
    """Starts a program as by a double click; a picture of what stands there when it doesn't end by itself."""
    p = subprocess.Popen([str(a) for a in args], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=BARE)
    try:
        out = p.communicate(timeout=t)[0]
    except subprocess.TimeoutExpired:
        shot(f"clean-{name}")
        said = [(x[3], x[2]) for x in windows() if x[2] == "#32770"]
        p.kill()
        return None, f"still there after {t} s; boxes: {said}"
    return p.returncode, out.decode("utf-8", "replace")[-300:]


@part
def begin():
    server()
    H["old"] = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", H["old"])
    H["new"] = find("*-setup.exe")
    for n in ("old", "new"):
        b = pathlib.Path(H[n]).read_bytes()
        note(f"{'0.1.2' if n == 'old' else 'this version'}: the installer itself names", sorted({m.decode() for m in re.findall(rb"(?i)(?:vcruntime|msvcp|ucrtbase|api-ms-win-crt)[a-z0-9_-]*\.dll", b)}))
    b = pathlib.Path(app()).read_bytes()
    note("this version: the program names", sorted({m.decode() for m in re.findall(rb"(?i)(?:vcruntime|msvcp|ucrtbase)[a-z0-9_-]*\.dll", b)}))


@part
def with_the_runtime():
    """The check itself: with everything there both install and run."""
    for n, v in (("old", "0.1.2"), ("new", "this version")):
        c, out = run([H[n], "/S", "/CURRENTUSER", "/NORUN"], f"{n}-with")
        check(c == 0 and MINE.exists(), f"with the C runtime: {v} is installed", (code(c), out))
        c, out = run([MINE, "help"], f"{n}-with-help", 20)
        check(c == 0, f"with the C runtime: {v} runs", (code(c), out[:120]))
        undo()


def undo():
    u_ = next(MINE.parent.glob("unins*.exe"), None) or next(MINE.parent.glob("*ninstall*.exe"), None)
    if u_:
        run([u_, "/S"], "uninstall", 60)
        time.sleep(3)
    shutil.rmtree(MINE.parent, ignore_errors=True)


def connected(exe, name, what):
    """One session from this copy to this copy, and a look for a camera where Windows has no Media Foundation."""
    was, live.APP = app(), str(exe)
    try:
        p, i = host(f"clean-host-{name}", PATH=BARE["PATH"])
        f = OUT / f"clean-session-{name}.png"
        v = visitor(f"clean-vis-{name}", i, "--snapshot", f, PATH=BARE["PATH"])
        c = v.done(60)
        check(f.exists() and mostly(f)[1] > 5, f"{what}: a session", (c, v.text()[-300:]))
        v = visitor(f"clean-vis-{name}", i, "--camera", log=f"clean-camera-{name}", PATH=BARE["PATH"])
        v.done(60)
        check("no camera" in v.text() and p.alive(), f"{what}: no camera is said, and the host goes on", (v.text()[-300:], p.text()[-300:]))
        p.stop()
    finally:
        live.APP = was


def opens(exe, name, what):
    (WORK / f"clean-{name}").mkdir(exist_ok=True)
    p = Proc([exe], f"clean-{name}", {**BARE, "ORBITDESK_CONFIG_DIR": str(WORK / f"clean-{name}"), "ORBITDESK_SERVER": f"ws://{SERVER}"})
    w = until(lambda: next((w for w in windows(p.pid) if w[3].startswith("Orbitdesk") and w[4][2] > 400), None), 20, 0.5)
    time.sleep(3)
    shot(f"clean-window-{name}")
    check(w and p.alive(), what, (w, p.text()[-300:]))
    p.stop()


@part
def without_it():
    away = []
    try:
        for f in [*SYS.glob("vcruntime140*.dll"), *SYS.glob("msvcp140*.dll"), *SYS.glob("concrt140.dll"), *(SYS / x for x in ("mf.dll", "mfplat.dll", "mfreadwrite.dll"))]:
            if "clr0400" in f.name or not f.exists():
                continue
            sh(["takeown", "/F", str(f), "/A"], quiet=True)
            sh(["icacls", str(f), "/grant", "Administrators:F"], quiet=True)
            to = f.with_name(f.name + ".away")
            os.rename(f, to)
            away.append((f, to))
        note("taken away", [f.name for f, _ in away])
        # What a person sees: by Explorer, which has an error box for it.
        for n in ("old", "new"):
            sh(f'explorer.exe "{H[n]}"', 10, quiet=True)
            time.sleep(5)
            shot(f"clean-seen-{n}")
            note(f"{n}, double-clicked: the windows then", [(x[3], x[2]) for x in windows() if x[3]])
            sh(f'taskkill /F /IM "{pathlib.Path(H[n]).name}"', quiet=True)
            keys("esc")
        for n, v in (("old", "0.1.2"), ("new", "this version")):
            c, out = run([H[n], "/S", "/CURRENTUSER", "/NORUN"], f"{n}-setup", 40)
            if n == "old":
                check(not MINE.exists(), "without the C runtime 0.1.2 can't be installed (the check itself works)", (code(c), out))
            else:
                check(c == 0 and MINE.exists(), f"without the C runtime: {v} is installed", (code(c), out))
            if MINE.exists():
                c, out = run([MINE, "help"], f"{n}-help", 20)
                check(c == 0, f"without the C runtime: {v} runs", (code(c), out[:200]))
                opens(MINE, n, f"without the C runtime: {v}'s window opens")
                connected(MINE, n, f"without the C runtime: {v}")
                c, out = run([next(MINE.parent.glob("unins*.exe")), "/S"], f"{n}-uninstall", 60)
                gone = until(lambda: not MINE.exists(), 20, 1)
                check(c == 0 and gone, f"without the C runtime: {v}'s uninstaller removes it", (code(c), out, [x.name for x in MINE.parent.glob("*")] if MINE.parent.exists() else None))
                undo()
            if n == "new":
                # The program alone, as from the .zip.
                c, out = run([app(), "help"], "new-program", 20)
                check(c == 0, "without the C runtime: the .zip's program runs", (code(c), out[:200]))
                opens(app(), "zip", "without the C runtime: the .zip's window opens")
                connected(app(), "zip", "without the C runtime: the .zip's program")
        m = next(iter(sorted((ROOT / "prog").rglob("*.msi"))), None)
        if check(m, "there is an .msi", m):
            all_ = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk" / "orbitdesk.exe"
            # Its service looks for the server of this machine only.
            d = SYS / "config" / "systemprofile" / "AppData" / "Roaming" / "orbitdesk"
            d.mkdir(parents=True, exist_ok=True)
            (d / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
            c, out = run(["msiexec", "/i", m, "/qn", "/norestart"], "msi", 120)
            time.sleep(6)
            check(c == 0 and all_.exists(), "without the C runtime: the .msi is installed", (code(c), out))
            if all_.exists():
                c, out = run([all_, "help"], "msi-help", 20)
                check(c == 0, "without the C runtime: the .msi's program runs", (code(c), out[:200]))
                connected(all_, "msi", "without the C runtime: the .msi's program")
                q = sh("sc query Orbitdesk", quiet=True)[1]
                check("RUNNING" in q, "without the C runtime: the .msi's service runs (Windows' own PATH may have one from another program)", q[-300:])
            run(["msiexec", "/x", m, "/qn", "/norestart"], "msi-off", 120)
    finally:
        for f, to in away:
            os.rename(to, f)
    c, _ = run([app(), "help"], "again", 20)
    check(c == 0, "the C runtime put back: it runs again", code(c))


if __name__ == "__main__":
    main()
