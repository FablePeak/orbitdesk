"""Who owns what the installer makes, when an administrator's program isn't started through Windows' question: by a deployment tool, over ssh or WinRM,
as the built-in Administrator or with that question switched off. What such a program makes may belong to the person, not to Administrators."""
import urllib.request
from win32 import *

PF = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk"
ALL = PF / "orbitdesk.exe"
NEW = next((ROOT / "prog").rglob("*-setup.exe"))
MSI = next(iter(sorted((ROOT / "prog").rglob("*.msi"))), None)
OLD = WORK / "setup-012.exe"
DIR = WORK / "owner"


def owners(*ps_):
    return [ps(f"$a = Get-Acl -LiteralPath '{p}'; \"$($a.Owner): $(($a.Access | ? {{ $_.IdentityReference -notmatch 'SYSTEM|TrustedInstaller|Administrators|CREATOR' }} | % {{ \"$($_.IdentityReference) $($_.FileSystemRights)\" }}) -join ', ')\"", quiet=True)[1].strip() if pathlib.Path(p).exists() else None for p in ps_]


def service():
    q, c = sh("sc query Orbitdesk", quiet=True)[1], sh("sc qc Orbitdesk", quiet=True)[1]
    m = re.search(r"BINARY_PATH_NAME\s*:\s*(.*)", c)
    return (m.group(1).strip()[:160], "RUNNING" in q) if m else None


def setup(f, *args):
    r = WORK / "result.txt"
    r.unlink(missing_ok=True)
    c = sh([f, "/S", "/ALLUSERS", "/NORUN", *args, f"/RESULT={r}"], 120)[0]
    time.sleep(6)
    return c, r.read_text(encoding="utf-8", errors="replace") if r.exists() else ""


def gone():
    if (PF / "uninstall.exe").exists():
        sh([PF / "uninstall.exe", "/S"], 60)
        until(lambda: not ALL.exists(), 30, 1)
        time.sleep(4)
    sh("sc stop Orbitdesk & sc delete Orbitdesk & taskkill /F /IM orbitdesk.exe", quiet=True)
    time.sleep(2)
    shutil.rmtree(PF, ignore_errors=True)


def state(what, c):
    s = service()
    st = sh([ALL, "service", "status"], 30)[1].strip() if ALL.exists() else None
    note(f"{what}: owner and others' rights: folder, program", owners(PF, ALL))
    return check(s and s[1] and st and "set it up again" not in st, f"{what}: the service is there, runs, and nothing warns", (c, s, st))


@part
def begin():
    server()
    DIR.mkdir(parents=True, exist_ok=True)
    (DIR / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
    c = pathlib.Path(os.environ["APPDATA"]) / "orbitdesk"
    c.mkdir(parents=True, exist_ok=True)
    (c / "config.json").write_text((DIR / "config.json").read_text())
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", OLD)
    note("this program: who, whose what it makes is, elevated, EnableLUA", ps("$i = [Security.Principal.WindowsIdentity]::GetCurrent(); $i.Name; $i.Owner.Translate([Security.Principal.NTAccount]).Value; (New-Object Security.Principal.WindowsPrincipal $i).IsInRole('Administrators'); (Get-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System).EnableLUA", quiet=True)[1].split("\n"))


@part
def new_one():
    gone()
    state("this version, for everyone with /SERVICE", setup(NEW, "/SERVICE"))
    c, out = sh([ALL, "service", "install"], 60)
    check(c == 0, "this version, for everyone: service install", (c, out))


@part
def over_012():
    for again in ((), ("/SERVICE",)):
        what = "0.1.2 for everyone with its service, then this version" + (" with /SERVICE" if again else "")
        gone()
        c = setup(OLD, "/SERVICE")
        check(service() and service()[1], f"{what}: 0.1.2's service runs before", (c, service(), owners(PF, ALL)))
        state(what, setup(NEW, *again))


@part
def by_msi():
    if not check(MSI, "there is an .msi"):
        return
    gone()
    c = sh(["msiexec", "/i", MSI, "/qn", "/norestart", "SERVICE=1"], 120)[0]
    time.sleep(6)
    state("the .msi", c)
    sh(["msiexec", "/x", MSI, "/qn", "/norestart"], 120)


if __name__ == "__main__":
    main()
