"""A person of this throwaway machine, gone with it: an administrator as most people are at home, whose programs have no administrator rights until Windows is asked."""
import secrets
from win32 import *

WHO, WPW = "liveperson", "Lp-" + secrets.token_hex(8) + "!"
HOME = pathlib.Path("C:/Users") / WHO
PUB = pathlib.Path("C:/live-pub")
POLICY = r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"


class STARTUP(C.Structure):
    _fields_ = [("cb", W.DWORD), ("r", W.LPWSTR), ("desk", W.LPWSTR), ("title", W.LPWSTR)] + [(f"n{i}", W.DWORD) for i in range(8)] + [("show", W.WORD), ("r2", W.WORD), ("r3", C.c_void_p), ("i", W.HANDLE), ("o", W.HANDLE), ("e", W.HANDLE)]


class PROC(C.Structure):
    _fields_ = [("p", W.HANDLE), ("t", W.HANDLE), ("pid", W.DWORD), ("tid", W.DWORD)]


def run(line, wait=0, **env):
    """A command of the person's, in their own surroundings, in front of this screen. What it says goes into the file its line names."""
    PUB.mkdir(exist_ok=True)
    bat = PUB / f"run-{secrets.token_hex(4)}.cmd"
    bat.write_text("@echo off\r\ncd /d %USERPROFILE%\r\n" + "".join(f"set {a}={b}\r\n" for a, b in env.items()) + line + "\r\n")
    si, pi = STARTUP(), PROC()
    si.cb, si.n7, si.show = C.sizeof(si), 1, 0
    if not adv.CreateProcessWithLogonW(WHO, ".", WPW, 1, None, C.create_unicode_buffer(f'cmd.exe /c "{bat}"'), 0x08000000, None, "C:\\", C.byref(si), C.byref(pi)):
        raise RuntimeError(f"the person can't start anything: {C.get_last_error()}")
    if wait:
        k.WaitForSingleObject(W.HANDLE(pi.p), int(wait * 1000))


def make():
    PUB.mkdir(exist_ok=True)
    (PUB / "logs").mkdir(exist_ok=True)
    (PUB / "prog").mkdir(exist_ok=True)
    shutil.copy(app(), PUB / "prog" / "orbitdesk.exe")
    sh(["icacls", str(PUB), "/grant", "Everyone:(OI)(CI)M", "/T"], quiet=True)
    sh(["net", "user", WHO, WPW, "/add", "/y"], quiet=True)
    sh(f"net localgroup Administrators {WHO} /add", quiet=True)
    sh("sc start seclogon", quiet=True)
    run("whoami /groups > %USERPROFILE%\\who.txt", 60)
    t = (HOME / "who.txt").read_text(errors="replace")
    check("S-1-16-8192" in t, "the person's programs run without administrator rights, as at home", re.findall(r"S-1-16-\d+", t))
    return PUB / "prog" / "orbitdesk.exe"
