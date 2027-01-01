"""A custom client for Windows, as our own server makes it: the downloaded .zip, its setup for this account, and for everyone with the service; its name everywhere, its settings, and that removing it leaves nothing."""
import io, zipfile
import live
from win32 import *
from admin import *

live.PARTS.clear()
H = {}
APPS = [r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall", r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"]


def traces():
    """What of an installed program can be seen: Settings > Apps, the start menu, the desktop, services."""
    t = ps("foreach ($k in '" + "','".join(APPS) + "') { Get-ChildItem $k -ErrorAction SilentlyContinue | % { $p = Get-ItemProperty $_.PSPath; if (($p.DisplayName + $p.UninstallString) -match 'Acme|rbitdesk') { 'app: ' + $p.DisplayName + ' | ' + $p.DisplayVersion + ' | ' + $p.UninstallString } } }; "
           "Get-ChildItem \"$env:APPDATA\\Microsoft\\Windows\\Start Menu\",\"$env:ProgramData\\Microsoft\\Windows\\Start Menu\",\"$env:USERPROFILE\\Desktop\",\"$env:PUBLIC\\Desktop\" -Recurse -Include *Acme*,*rbitdesk* | % { 'link: ' + $_.FullName }; "
           "Get-Service | ? { $_.Name -match 'Acme|rbitdesk' -or $_.DisplayName -match 'Acme|rbitdesk' } | % { 'service: ' + $_.Name + ' | ' + $_.DisplayName + ' | ' + $_.Status }; "
           "Get-Process | ? { $_.Path -match 'Acme|rbitdesk' -and $_.Path -notmatch 'orbitdesk\\\\(orbitdesk|prog)' } | % { 'program: ' + $_.Path + ' | session ' + $_.SessionId }", quiet=True)
    return (t[1] if isinstance(t, tuple) else t or "").strip()


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    dist = pathlib.Path(find("*-setup.exe")).parent
    ver = re.search(r"orbitdesk-(.+)-windows", find("*-setup.exe")).group(1)
    with zipfile.ZipFile(dist / f"orbitdesk-{ver}-windows-x86_64.zip", "w", zipfile.ZIP_DEFLATED) as z:
        z.write(app(), f"orbitdesk-{ver}-windows-x86_64/orbitdesk.exe")
    server(ORBITDESK_CLIENT_DIR=str(dist))
    a = H["a"] = Admin()
    c = a.api("/custom-clients", dict(name="tills", app_name="Acme Remote", server=f"ws://{SERVER}", password=PW, accent="#c02080", settings="locked"))
    b = a.api(f"/custom-clients/{c['id']}/download/windows", raw=True)
    with zipfile.ZipFile(io.BytesIO(b)) as z:
        note("the package", z.namelist())
        z.extractall(WORK / "pkg")
    H["dir"] = next((WORK / "pkg").iterdir())
    H["setup"] = next(H["dir"].glob("*-setup.exe"))
    check(H["setup"].name == "acme-remote-setup.exe", "the package has a setup under its own name", H["setup"].name)
    quiet_config("v")
    note("before", traces())


def reached(what, cfg):
    i = until(lambda: cfg.exists() and json.loads(cfg.read_text(encoding="utf-8")).get("last_id"), 40, 1)
    for _ in range(4):
        v = visitor("v", i or "000", "--wait", "1", log="v-custom")
        v.done(25)
        if "connected;" in v.text():
            break
        time.sleep(3)
    check("connected;" in v.text(), f"{what}: the password it was made with lets in", (i, v.text()[-200:]))


def install(what, *args):
    e = {k: v for k, v in os.environ.items() if not k.startswith("ORBITDESK")}
    c, out = sh([str(H["setup"]), "/S", *args], 180, e)
    time.sleep(6)
    t = traces()
    note(f"{what}: what is there then", t)
    check(c == 0 and "app: Acme Remote" in t, f"{what}: in Settings > Apps under its name", (c, out[-200:]))
    check(re.search(r"link: .*Start Menu.*Acme Remote", t) and "link: " in t and not re.search(r"link: .*rbitdesk[^\\]*$", t, re.M), f"{what}: in the start menu under its name only", "")
    return t


def removed(what):
    t = traces()
    u_ = re.search(r"app: Acme Remote \| [^|]* \| \"?([^\"\r\n]+?\.exe)\"?", t)
    if not check(u_, f"{what}: it can be removed", t):
        return
    sh([u_.group(1), "/S"], 120)
    left = until(lambda: not re.search("app:|link:|service:|program:", traces()), 30, 1)
    check(left, f"{what}: removed: nothing of it is left", traces())


CFG = pathlib.Path(os.environ["APPDATA"]) / "orbitdesk/config.json"


@part
def for_this_account():
    what = "for this account"
    install(what)
    h = until(lambda: next((w for w in windows() if w[2] == "NshWindow"), None), 30)
    shot("custom-window")
    check(h and "Acme Remote" in h[3], f"{what}: it opens, and its window bears the name", h)
    t = text_of(OUT / "custom-window.png")
    check("orbitdesk" not in t.lower().replace("orbitdesk live", ""), f"{what}: the product's own name isn't to be read", t[:400])
    reached(what, CFG)
    removed(what)


@part
def for_everyone_with_the_service():
    what = "for everyone with the service"
    t = install(what, "/ALLUSERS", "/SERVICE", "/NORUN")
    check("service: " in t and "Running" in t, f"{what}: the service runs", t)
    reached(what, CFG)
    removed(what)


if __name__ == "__main__":
    main()
