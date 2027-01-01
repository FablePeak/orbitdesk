"""The command line on Windows as a person uses it: typed into cmd's and PowerShell's own window. What is there to read, and whether Ctrl+C ends `orbitdesk host`. This version and 0.1.2."""
from win32 import *

H = {}


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    quiet_config("t")
    for v, exe in (("this version", app()), ("0.1.2", old_program())):
        d = pathlib.Path(rf"C:\live\{'new' if v[0] == 't' else 'old'}")
        d.mkdir(parents=True, exist_ok=True)
        shutil.copy(exe, d / "orbitdesk.exe")
        H[v] = d


def buffer(pid):
    """The words in that console window."""
    code = f"""
import ctypes as C
k=C.windll.kernel32
k.FreeConsole()
assert k.AttachConsole({pid})
k.CreateFileW.restype=C.c_void_p
h=C.c_void_p(k.CreateFileW('CONOUT$',0xC0000000,3,None,3,0,None))
n=C.c_ulong()
s=C.create_unicode_buffer(120*200)
k.ReadConsoleOutputCharacterW(h,s,120*200,0,C.byref(n))
open(r'{WORK}\\buffer.txt','w',encoding='utf-8').write(s.value)
"""
    sh([sys.executable, "-c", code], 20, quiet=True)
    f = WORK / "buffer.txt"
    t = f.read_text(encoding="utf-8", errors="replace") if f.exists() else ""
    return re.sub(r"\s+", " ", t).strip()


def running():
    return ps("(Get-Process orbitdesk -ErrorAction SilentlyContinue).Id -join ' '", quiet=True)[1].split()


@part
def typed_by_a_person():
    for v, d in H.items():
        for shell, line in (("cmd", 'cmd.exe /k "mode con cols=120 lines=40 & prompt $G"'), ("PowerShell", "powershell.exe -NoProfile -NoExit")):
            p = subprocess.Popen(line, cwd=d, env=env_of("t"), creationflags=subprocess.CREATE_NEW_CONSOLE)
            time.sleep(4)
            w = until(lambda: next((w for w in windows() if w[1] == p.pid or (w[2] == "ConsoleWindowClass" and ("powershell" in w[3].lower() if shell != "cmd" else "cmd.exe" in w[3].lower()))), None), 15, 0.5)
            say("its window:", w)
            if not w:
                check(False, f"{v}, {shell}: its window is there (the check itself works)", [x[2:4] for x in windows()][:12])
                p.kill()
                continue
            u.SetWindowPos(W.HWND(w[0]), None, 0, 0, 0, 0, 0x5)
            click_at(300, 12)
            exe = ".\\orbitdesk"
            for what, want in (("help", "set-server"), ("whoami", "ws://")):
                before = buffer(p.pid)
                type_text(f"{exe} {what}")
                keys("enter")
                time.sleep(4)
                now = buffer(p.pid)
                shot(f"terminal-{d.name}-{shell}-{what}")
                check(want in now[max(0, len(before) - 5):] or now.count(want) > before.count(want), f"{v}, {shell}: `orbitdesk {what}` says something", now[-400:])
            before = buffer(p.pid)
            type_text(f"{exe} host")
            keys("enter")
            time.sleep(8)
            now = buffer(p.pid)
            shot(f"terminal-{d.name}-{shell}-host")
            check("one-time password" in now, f"{v}, {shell}: `orbitdesk host` shows the ID and the password", now[-300:])
            on_ = running()
            check(on_, f"{v}, {shell}: the host runs (the check itself works)", on_)
            click_at(300, 12)
            send(key_event(0x11), key_event(0x43))
            time.sleep(0.1)
            send(key_event(0x43, 0, 2), key_event(0x11, 0, 2))
            check(until(lambda: not running(), 10, 0.5), f"{v}, {shell}: Ctrl+C ends it", running())
            shot(f"terminal-{d.name}-{shell}-after")
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            p.kill()
            time.sleep(1)


if __name__ == "__main__":
    main()
