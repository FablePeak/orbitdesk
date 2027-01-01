"""Ctrl+C in the terminal a host was typed in: in cmd, Windows PowerShell and PowerShell 7, typed plainly and by README's lines that wait; and what the terminal does with Ctrl+C at that moment (the console's own setting)."""
from win_terminal import *
live.PARTS[:] = [f for f in live.PARTS if f.__name__ == "begin"]


def mode(pid):
    """Whether Ctrl+C is a signal in that console just now (ENABLE_PROCESSED_INPUT), or only a key for who reads it."""
    f = WORK / "mode.txt"
    f.unlink(missing_ok=True)
    sh([sys.executable, "-c", f"""
import ctypes as C
k=C.windll.kernel32
k.FreeConsole()
assert k.AttachConsole({pid})
k.CreateFileW.restype=C.c_void_p
h=C.c_void_p(k.CreateFileW('CONIN$',0xC0000000,3,None,3,0,None))
n=C.c_ulong()
assert k.GetConsoleMode(h,C.byref(n))
open(r'{f}','w').write(str(n.value))
"""], 20, quiet=True)
    return ("a signal" if int(f.read_text()) & 1 else "only a key") if f.exists() else None


@part
def ctrl_c():
    d = H["this version"]
    path = os.environ["PATH"]
    os.environ["PATH"] = f"{d};{path}"
    wait = "Start-Process -Wait -NoNewWindow orbitdesk -ArgumentList host"
    lines = [("cmd", "orbitdesk host", True), ("cmd", 'start /wait "" orbitdesk host', True)]
    for s in ("PowerShell", "pwsh"):
        lines += [(s, "orbitdesk host", None), (s, wait, True), (s, "orbitdesk host | Out-Host", True), (s, "Remove-Module PSReadLine; orbitdesk host", None)]
    try:
        for n, (shell, line, must) in enumerate(lines):
            name = f"{shell}, `{line}`"
            p = opened(shell, WORK)
            hears(p, name)
            got = typed(p, line, f"ctrlc-{n}", 9)
            on_ = running()
            check(on_ and "one-time password" in got, f"{name}: the host is there and says its ID", got[:300])
            m = mode(p.pid)
            note(f"{name}: Ctrl+C there is", m)
            keys("ctrl+c")
            ended = until(lambda: not running(), 10, 0.5)
            shot(f"terminal-ctrlc-{n}-after")
            if must:
                check(ended, f"{name}: Ctrl+C ends the host", running())
                back = typed(p, "echo BACK-%OS%" if shell == "cmd" else 'echo "BACK-$env:OS"', f"ctrlc-{n}-back", 2)
                check("BACK-Windows_NT" in back, f"{name}: and the prompt is back", back[-200:])
            else:
                note(f"{name}: Ctrl+C ends the host", bool(ended))
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            p.kill()
            time.sleep(1)
    finally:
        os.environ["PATH"] = path


if __name__ == "__main__":
    main()
