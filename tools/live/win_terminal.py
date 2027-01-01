"""The command line on Windows as a person uses it: typed into cmd's and PowerShell's own window. What is there to read, and whether Ctrl+C ends `orbitdesk host`. This version and 0.1.2."""
from win32 import *

H = {}


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    quiet_config("t")
    # It has an ID once it was with the server.
    host("t")[0].stop()
    c, out = cli("t", "get-id")
    check(c == 0 and re.search(r"\d{3} ?\d{3} ?\d{3}", out), "through a pipe the program says its ID (the check itself works)", out)
    for v, exe in (("this version", app()), ("0.1.2", old_program())):
        d = pathlib.Path(rf"C:\live\{'new' if v[0] == 't' else 'old'}")
        d.mkdir(parents=True, exist_ok=True)
        shutil.copy(exe, d / "orbitdesk.exe")
        H[v] = d


def press_keys(t):
    """By the keys of an American keyboard: PowerShell's line takes no characters that come without one."""
    for c in t:
        r = u.VkKeyScanW(ord(c))
        vk, shift = r & 0xFF, r >> 8 & 1
        scan = u.MapVirtualKeyW(vk, 0)
        if shift:
            send(key_event(0x10, 0x2A))
        send(key_event(vk, scan), key_event(vk, scan, 2))
        if shift:
            send(key_event(0x10, 0x2A, 2))
        time.sleep(0.03)
    time.sleep(0.3)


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


def opened(shell, d):
    """One of Windows' own terminals in front, in the folder of the program."""
    line = 'cmd.exe /k "mode con cols=120 lines=45 & prompt $G"' if shell == "cmd" else "powershell.exe -NoProfile -NoExit -Command \"function prompt { '> ' }\""
    was = {w[0] for w in windows()}
    p = subprocess.Popen(line, cwd=d, env=env_of("t"), creationflags=subprocess.CREATE_NEW_CONSOLE)
    w = until(lambda: next((w for w in windows() if w[2] == "ConsoleWindowClass" and w[0] not in was), None), 20, 0.5)
    say("its window:", w)
    if not w:
        p.kill()
        raise RuntimeError(f"no window of {shell}: " + str([x[2:4] for x in windows()][:12]))
    time.sleep(3)
    u.SetWindowPos(W.HWND(w[0]), None, 0, 0, 0, 0, 0x5)
    click_at(300, 12)
    return p


def typed(p, line, name, wait=5):
    """A line and Return, and at once the next one, as proof of when the prompt is there again: what the window has to read after it."""
    n = len(buffer(p.pid))
    press_keys(line)
    keys("enter")
    time.sleep(wait)
    shot(f"terminal-{name}")
    return buffer(p.pid)[max(0, n - 2):]


@part
def typed_by_a_person():
    """Each command alone: what is there to read."""
    for v, d in H.items():
        my = config("t").get("last_id") or ""
        for shell in ("cmd", "PowerShell"):
            p = opened(shell, d)
            tag = f"{d.name}-{shell}"
            for what, want in (("help", "set-server"), ("get-id", r"\d{3} ?\d{3} ?\d{3}"), (f"set-password {PW}", r"password")):
                got = typed(p, f".\\orbitdesk {what}", f"{tag}-{what.split()[0]}")
                seen = got.replace(f".\\orbitdesk {what}", "", 1)
                check(re.search(want, seen), f"{v}, {shell}: `orbitdesk {what.split()[0]}` says something", got.replace(PW, "<password>")[:500])
            got = typed(p, ".\\orbitdesk host", f"{tag}-host", 9)
            check("one-time password" in got, f"{v}, {shell}: `orbitdesk host` shows the ID and the password", got[:400])
            on_ = running()
            check(on_, f"{v}, {shell}: the host runs (the check itself works)", on_)
            n = typed(p, "echo PROMPT-IS-BACK", f"{tag}-host-then", 2)
            note(f"{v}, {shell}: the prompt is there while the host runs", (n.count("PROMPT-IS-BACK") > 1, n[:200]))
            keys("ctrl+c")
            check(until(lambda: not running(), 10, 0.5), f"{v}, {shell}: Ctrl+C ends the host", running())
            shot(f"terminal-{tag}-after")
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            p.kill()
            time.sleep(1)


@part
def what_helps():
    """Ways around it that somebody may know."""
    for v, d in H.items():
        for shell, lines in (("cmd", (".\\orbitdesk get-id | more", "start /wait orbitdesk get-id", "start /wait /b orbitdesk get-id", ".\\orbitdesk get-id > id.txt & type id.txt", "start /wait orbitdesk get-id > id.txt & type id.txt")),
                             ("PowerShell", (".\\orbitdesk get-id | more", ".\\orbitdesk get-id | Out-Host", "$i = .\\orbitdesk get-id; \"is $i\"", "Start-Process -Wait -NoNewWindow .\\orbitdesk get-id", "cmd /c \".\\orbitdesk get-id | more\""))):
            p = opened(shell, d)
            for n, l in enumerate(lines):
                got = typed(p, l, f"{d.name}-{shell}-way-{n}", 5)
                note(f"{v}, {shell}: {l}", (bool(re.search(r"\d{3} ?\d{3} ?\d{3}", got.replace(l, "", 1))), got[:300]))
            # The same for the host: through a pipe it can be read; can it be ended?
            l = ".\\orbitdesk host | more" if shell == "cmd" else ".\\orbitdesk host | Out-Host"
            got = typed(p, l, f"{d.name}-{shell}-host-pipe", 9)
            keys("ctrl+c")
            time.sleep(6)
            note(f"{v}, {shell}: {l}", ("one-time password" in got, got[:300], "still running after Ctrl+C:", running()))
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            p.kill()
            time.sleep(1)


@part
def when_it_is_done():
    """Whether the next line of a batch file, and the prompt, wait for the command: set-password takes effect before or after."""
    for v, d in H.items():
        b = d / "after.cmd"
        b.write_text("@echo off\r\necho start %TIME%\r\n\"%~dp0orbitdesk.exe\" get-id\r\necho code %ERRORLEVEL% then %TIME%\r\n")
        p = opened("cmd", d)
        got = typed(p, "after.cmd", f"{d.name}-batch", 6)
        note(f"{v}: in a batch file", got[:300])
        got = typed(p, ".\\orbitdesk get-id & echo NEXT %TIME%", f"{d.name}-and", 5)
        note(f"{v}: typed with & and a second command", got[:300])
        p.kill()


if __name__ == "__main__":
    main()
