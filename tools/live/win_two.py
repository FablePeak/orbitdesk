"""Two people on one Windows machine: a second account signed in over Remote Desktop has a clipboard of its own (36), and what comes in over Remote Desktop is not injected, as a person's own hands (66)."""
import base64, secrets
from win32 import *

H = {}
USER, UPW = "livetwo", "Lt-" + secrets.token_hex(8) + "!"
TWO = pathlib.Path(r"C:\two")

AGENT = r'''
# Runs in the second session: does what a file says and answers in another.
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
while ($true) {
  if (Test-Path C:\two\ask.ps1) {
    Start-Sleep -Milliseconds 100
    $s = Get-Content C:\two\ask.ps1 -Raw -Encoding utf8; Remove-Item C:\two\ask.ps1
    try { $r = Invoke-Expression $s | Out-String } catch { $r = "error: $_" }
    [IO.File]::WriteAllText('C:\two\said.tmp', $r, [Text.Encoding]::UTF8); Move-Item C:\two\said.tmp C:\two\said.txt -Force
  }
  Start-Sleep -Milliseconds 80
}
'''


def there(script, t=30):
    """Runs PowerShell in the second session."""
    (TWO / "said.txt").unlink(missing_ok=True)
    (TWO / "ask.tmp").write_text(script, encoding="utf-8-sig")
    (TWO / "ask.tmp").rename(TWO / "ask.ps1")
    ok = until(lambda: (TWO / "said.txt").exists(), t, 0.05)
    time.sleep(0.05)
    return (TWO / "said.txt").read_text(encoding="utf-8-sig").strip() if ok else None


@part
def begin():
    set_resolution(1920, 1080)
    server()
    TWO.mkdir(exist_ok=True)
    sh(["icacls", str(TWO), "/grant", "Everyone:(OI)(CI)F"], quiet=True)
    (TWO / "agent.ps1").write_text(AGENT, encoding="utf-8-sig")
    # An account of this throwaway machine, gone with it.
    sh(["net", "user", USER, UPW, "/add", "/y"], quiet=True)
    sh(f'net localgroup Administrators {USER} /add & net localgroup "Remote Desktop Users" {USER} /add', quiet=True)
    ts = r"HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server"
    sh(rf'reg add "{ts}" /v fDenyTSConnections /t REG_DWORD /d 0 /f & net start TermService', quiet=True)
    # No question about the certificate, and each side keeps its own clipboard.
    sh(r'reg add "HKCU\Software\Microsoft\Terminal Server Client" /v AuthenticationLevelOverride /t REG_DWORD /d 0 /f', quiet=True)
    sh(rf'reg add "{ts}\WinStations\RDP-Tcp" /v fDisableClip /t REG_DWORD /d 1 /f', quiet=True)
    sh(["cmdkey", "/generic:TERMSRV/127.0.0.2", f"/user:{USER}", f"/pass:{UPW}"], quiet=True)
    say(sh(f'schtasks /create /tn live-two /tr "powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\\two\\agent.ps1" /sc onlogon /ru {USER} /it /rl highest /f', quiet=True)[1])
    H["rdp"] = Proc(["mstsc", "/v:127.0.0.2", "/w:1280", "/h:800"], "mstsc")
    until(lambda: USER in sh("query session", quiet=True)[1], 60, 1)
    shot("two-rdp")
    time.sleep(15)
    shot("two-rdp-later")
    say(sh("query session", quiet=True)[1])
    s = there("(Get-Process -Id $PID).SessionId; whoami", 60)
    if not s:
        sh("schtasks /run /tn live-two")
        s = there("(Get-Process -Id $PID).SessionId; whoami", 30)
    if not s:
        raise RuntimeError("nobody in the second session")
    say("the second session:", s.replace("\n", " "))
    H["session"] = int(s.split()[0])


@part
def sessions():
    """The host in the second session, the visitor's window here."""
    d = TWO / "host"
    quiet_config("two")
    shutil.copytree(WORK / "two", d, dirs_exist_ok=True)
    (TWO / "prog").mkdir(exist_ok=True)
    shutil.copy(app(), TWO / "prog" / "orbitdesk.exe")
    sh(["icacls", str(TWO), "/grant", "Everyone:(OI)(CI)F", "/T"], quiet=True)
    there(f"$env:ORBITDESK_CONFIG_DIR='{d}'; $env:ORBITDESK_SERVER='ws://{SERVER}'; $env:RUST_LOG='info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn'; $env:ORBITDESK_TEST_NO_REBOOT='1'; "
          "Start-Process C:\\two\\prog\\orbitdesk.exe host -WindowStyle Hidden -RedirectStandardOutput C:\\two\\host.log -RedirectStandardError C:\\two\\host.err")
    i = until(lambda: json.loads((d / "config.json").read_text(encoding="utf-8")).get("last_id"), 30, 0.5)
    check(i, "a host runs in the second session", there("Get-Content C:\\two\\host.log, C:\\two\\host.err | Select -Last 8"))
    H["id"] = i
    quiet_config("visitor", default_password=PW)
    tesseract()
    H["B"] = Win("visitor", x=780, y=300)
    H["B"].connect(i)
    time.sleep(3)
    shot("two-session")


b64 = lambda t: base64.b64encode(t.encode()).decode()


def put(text):
    """Text on the clipboard here."""
    ps(f"Set-Clipboard -Value ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{b64(text)}')))", quiet=True)


def get():
    o = ps("[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string](Get-Clipboard -Raw)))", quiet=True)[1].strip()
    return base64.b64decode(o).decode("utf-8", "replace")


def there_put(t):
    return there(f"[Windows.Forms.Clipboard]::SetText([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{b64(t)}')))")


def there_get():
    o = there("[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string]([Windows.Forms.Clipboard]::GetText())))")
    return base64.b64decode(o or "").decode("utf-8", "replace")


@part
def clipboard():
    put("only here 1")
    time.sleep(2)
    for n, t in (("plain", "from the host"), ("Vietnamese, emoji, lines", "Xin chào ậ ễ ộ ữ 🖥️\r\nhai dòng\tvà tab")):
        there_put(t)
        check(until(lambda: get() == t, 8, 0.3), f"text ({n}) host to visitor", repr(get()[:80]))
        put(t + " back")
        check(until(lambda: there_get() == t + " back", 8, 0.3), f"text ({n}) visitor to host", repr(there_get()[:80]))
    # Over the limit, at a host without a window: the visitor's window says it. And at the visitor.
    H["B"].front()
    there("[Windows.Forms.Clipboard]::SetText('x' * 1200000)")
    told = says_soon(H["B"], "two-too-big-there", "over 1 MB")
    check(told and len(get()) < 1_000_000, "1.2 MB copied at a host without a window: it doesn't come, and the visitor's window says so", told)
    ps("Set-Clipboard -Value ('y' * 1200000)", quiet=True)
    told = says_soon(H["B"], "two-too-big-here", "over 1 MB")
    check(told, "1.2 MB copied at the visitor: its window says that it isn't sent", told)
    there("$b = New-Object Drawing.Bitmap 900, 600; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::SteelBlue); $g.FillEllipse([Drawing.Brushes]::Gold, 100, 100, 300, 200); [Windows.Forms.Clipboard]::SetImage($b)")
    f = OUT / "two-clip.png"
    got = until(lambda: "True" in ps(f"Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $i = [Windows.Forms.Clipboard]::GetImage(); if ($i) {{ $i.Save('{f}'); $true }}", quiet=True)[1], 12, 0.5)
    im = image(f).convert("RGB") if got else None
    check(got and im.size == (900, 600) and im.getpixel((250, 200)) == (255, 215, 0) and im.getpixel((10, 10)) == (70, 130, 180), "a picture, host to visitor, its colours right", im and (im.size, im.getpixel((250, 200)), im.getpixel((10, 10))))
    there("New-Item -Force -ItemType Directory C:\\two\\copied\\folder | Out-Null; Set-Content C:\\two\\copied\\one.txt 'some words' -Encoding utf8; [IO.File]::WriteAllBytes('C:\\two\\copied\\folder\\two.bin', (New-Object byte[] 2000000)); "
          "$c = New-Object Collections.Specialized.StringCollection; $c.Add('C:\\two\\copied\\one.txt') | Out-Null; $c.Add('C:\\two\\copied\\folder') | Out-Null; [Windows.Forms.Clipboard]::SetFileDropList($c)")

    def came():
        o = ps("Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::GetFileDropList()", quiet=True)[1].strip()
        return o if o and "C:\\two\\copied" not in o else None

    t0 = time.time()
    l = until(came, 40, 0.5)
    note("copied files: after", f"{time.time() - t0:.1f} s")
    ps_ = [pathlib.Path(x.strip()) for x in (l or "").splitlines()]
    ok = {p.name for p in ps_} == {"one.txt", "folder"} and next(p for p in ps_ if p.name == "folder").joinpath("two.bin").stat().st_size == 2000000
    check(ok, "copied files and a folder, host to visitor", l)
    f = ps("Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::GetDataObject().GetFormats() -join ', '", quiet=True)[1]
    check("Bitmap" not in f and "PNG" not in f, "the picture copied before isn't left beside the files", f)
    if not ok:
        note("what is on the host's clipboard", there("[Windows.Forms.Clipboard]::GetFileDropList() -join ', '; [Windows.Forms.Clipboard]::GetDataObject().GetFormats() -join ', '"))
        note("what is on the visitor's clipboard", ps("Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::GetDataObject().GetFormats() -join ', '; [Windows.Forms.Clipboard]::GetFileDropList() -join ', '")[1][:600])
        note("the host's log", there("Get-Content C:\\two\\host.log, C:\\two\\host.err | Select -Last 15"))
        note("the visitor's log", H["B"].p.text()[-900:])


@part
def clipboard_off():
    B = H["B"]
    B.front()
    B.menu("keyboard", "Turn off clipboard sharing")
    shot("two-clip-off")
    there_put("host while off")
    time.sleep(3)
    check(get() != "host while off", "turned off: nothing comes in", repr(get()[:60]))
    put("visitor while off")
    time.sleep(3)
    check(there_get() != "visitor while off", "turned off: nothing goes out")
    B.front()
    B.menu("keyboard", "Turn off clipboard sharing")
    put("visitor on again")
    check(until(lambda: there_get() == "visitor on again", 8, 0.3), "turned on again: it goes again")
    B.front()
    B.tool("disconnect", wait=2)
    there_put("after the end")
    time.sleep(3)
    check(get() != "after the end", "after the session nothing goes over")


def mstsc_window():
    return next((w for w in windows() if "TscShell" in w[2]), None)


def person(fn):
    """Input through the Remote Desktop window: for the second session it comes from a keyboard and a mouse."""
    w = mstsc_window()
    assert w, "no Remote Desktop window"
    send(key_event(0x87), key_event(0x87, flags=2))
    u.SetWindowPos(w[0], W.HWND(0), 0, 0, 0, 0, 0x1)
    u.SetForegroundWindow(w[0])
    time.sleep(0.7)
    return fn(mstsc_window())


def move(dx):
    def f(w):
        x, y, _, _ = w[4]
        u.SetCursorPos(x + 300 + dx, y + 300)
        send(mouse_event(1))
        time.sleep(0.5)
    return person(f)


def pos():
    return there("$p = [Windows.Forms.Cursor]::Position; \"$($p.X),$($p.Y)\"")


@part
def block_input():
    """Blocked: the second session's own mouse and keyboard do nothing; the visitor's still do."""
    H["B"].p.stop()
    move(0)
    a = pos()
    move(150)
    b = pos()
    shot("two-before-block")
    if not check(a != b, "the person's mouse moves in the second session", (a, b)):
        return
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "18", log="v-block")
    check(v.wait_for("BlockInputOn done", 15), "the visitor blocks the mouse and keyboard", v.text()[-300:])
    time.sleep(1)
    a = pos()
    move(0)
    move(250)
    b = pos()
    check(a == b, "blocked: the person's mouse does nothing", (a, b))
    v2 = visitor("v2", H["id"], "--move", "500,400", "--wait", "1", log="v-block2")
    v2.done(30)
    check(pos() == "500,400", "blocked: a visitor's mouse still works", pos())
    shot("two-blocked")
    v.done(40)
    time.sleep(1)
    a = pos()
    move(0)
    move(200)
    check(pos() != a, "after the session the person's mouse works again", (a, pos()))
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "60", log="v-block3")
    v.wait_for("BlockInputOn done", 15)
    there("Get-Process orbitdesk | ? SessionId -eq (Get-Process -Id $PID).SessionId | Stop-Process -Force")
    time.sleep(1)
    a = pos()
    move(0)
    move(220)
    check(pos() != a, "the host's program killed: the person's mouse works again", (a, pos()))
    v.kill()



@part
def locked_when_the_session_ends():
    """"Lock the computer when the session ends", with a desktop that can be unlocked again: the second one, by signing in anew."""
    s = H["session"]
    B = H["B"] if H["B"].p.alive() else None

    def unlocked():
        if session_locked(s):
            H["rdp"].kill()
            time.sleep(3)
            H["rdp"] = Proc(["mstsc", "/v:127.0.0.2", "/w:1280", "/h:800"], "mstsc")
            until(lambda: session_locked(s) is False, 60, 1)
            time.sleep(6)
        return check(session_locked(s) is False, "not locked before (the check itself works)", session_locked(s))

    if not B:
        B = Win("visitor", x=780, y=300)
        B.connect(H["id"])
    B.front()
    B.menu("keyboard", "when the session ends")
    shot("two-lock-ticked")
    for n, (how, do, t) in enumerate((("Disconnect pressed", lambda: B.tool("disconnect", wait=1), 12), ("the visitor's program killed", lambda: B.p.kill(), 60))):
        if n:
            B = Win("visitor", x=780, y=300)
            B.connect(H["id"])
        if not unlocked():
            return
        B.front()
        t0 = time.time()
        do()
        got = until(lambda: session_locked(s), t, 0.5)
        shot(f"two-lock-{n}")
        check(got, f"locked when the session ends: {how}", (f"{time.time() - t0:.1f} s", there("Get-Content C:\\two\\host.log, C:\\two\\host.err | Select -Last 4")))
    B.p.kill()


if __name__ == "__main__":
    main()
