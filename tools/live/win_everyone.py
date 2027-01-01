"""The service only from where administrators alone can change the program: a copy for one person that moves for everyone, and what is refused.
`exe`: the installer and Settings. `msi`: the package for many computers, from the released 0.1.2 on."""
import difflib, unicodedata, urllib.request
import win_update_012 as V
from win_update_012 import *
from win_update import NOW, S

KIND = next((a for a in sys.argv[1:] if a in ("exe", "msi")), "exe")
# "try:01": of the repairs only this one, without a service there (0) or with one (1).
TRY = next((a[4:] for a in sys.argv[1:] if a.startswith("try:")), "")
sys.argv = [a for a in sys.argv if a not in ("exe", "msi") and not a.startswith("try:")]
NEW = D["prog-windows-next"] / "dist"
PF = ALL.parent
PLAIN = "liveplain"
H = {}


class Admin:
    """The administrator in the server's console."""

    def __init__(self):
        import http.cookiejar, urllib.parse
        self.b = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.base = f"http://{SERVER}"
        self.post("/login", "/login", username="admin", password="live-admin-pass-9")
        self.post("/account/password", "/account/password", current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")

    def post(self, p, page, **f):
        import urllib.parse
        csrf = re.search(r'name="csrf" value="([^"]+)"', self.b.open(self.base + page).read().decode()).group(1)
        r = self.b.open(self.base + p, urllib.parse.urlencode(dict(f, csrf=csrf)).encode())
        return r.geturl(), r.read().decode()


# --- who, and how Windows asks ---------------------------------------------------
def be(who, scope):
    """Whose program the checks of win_update_012 look at, and for whom it is installed."""
    V.WHO = who
    V.HOME = pathlib.Path("C:/Users") / who
    V.SETTINGS = V.HOME / "AppData" / "Roaming" / "orbitdesk"
    V.MINE = V.HOME / "AppData" / "Local" / "Programs" / "Orbitdesk" / "orbitdesk.exe"
    V.SCOPE, V.FLAG = scope, "/CURRENTUSER" if scope == "me" else "/ALLUSERS"
    V.EXE = V.MINE if scope == "me" else ALL


def uac(asks):
    """5: Windows asks on its own screen, as at home. 0: it says yes without a word."""
    ps(f"Set-ItemProperty '{POLICY}' ConsentPromptBehaviorAdmin {asks}; Set-ItemProperty '{POLICY}' PromptOnSecureDesktop {1 if asks else 0}", quiet=True)


def as_system(what, name):
    """winlogon.py on the screen that takes the keys now."""
    o = OUT / name
    pathlib.Path(f"{o}.txt").unlink(missing_ok=True)
    t = f"live-{what}"
    sh(f'schtasks /create /tn {t} /tr "\\"{sys.executable}\\" \\"{ROOT}\\tools\\live\\winlogon.py\\" spawn {this_session()} {o} {what}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn {t}', quiet=True)
    return until(lambda: pathlib.Path(f"{o}.txt").exists() and pathlib.Path(f"{o}.txt").read_text(encoding="utf-8", errors="replace"), 15, 0.3)


class Asked:
    """Counts Windows' questions for administrator rights while it is open, takes a picture of each and answers it: yes or no."""

    def __init__(self, answer, name):
        self.answer, self.name, self.seen, self.said, self.on = answer, name, [], [], True

    def __enter__(self):
        self.t = threading.Thread(target=self.watch, daemon=True)
        self.t.start()
        return self

    def watch(self):
        while self.on:
            for pid in re.findall(r"consent\.exe\s+(\d+)", sh('tasklist /FI "IMAGENAME eq consent.exe"', quiet=True)[1]):
                if pid in self.seen:
                    continue
                self.seen.append(pid)
                time.sleep(3)
                self.said.append(str(as_system("look", f"uac-{self.name}-{len(self.seen)}"))[:400])
                # While the question is on Windows' own screen, this one can't be looked at.
                try:
                    shot(f"uac-{self.name}-{len(self.seen)}-desktop")
                except OSError as e:
                    say("no picture of the desktop meanwhile:", e)
                for _ in range(3):
                    self.said.append(as_system(self.answer, f"uac-{self.name}-{self.answer}"))
                    if until(lambda: pid not in sh('tasklist /FI "IMAGENAME eq consent.exe"', quiet=True)[1], 6, 0.5):
                        break
            time.sleep(0.4)

    def __exit__(self, *_):
        self.on = False
        self.t.join(60)
        sh("taskkill /F /IM consent.exe", quiet=True)


def said(line, t=40):
    """A command of the person's: (exit code, what it says)."""
    f = V.HOME / "said.txt"
    f.unlink(missing_ok=True)
    as_person(f'{line} > "%USERPROFILE%\\said.txt" 2>&1\r\necho exit %errorlevel% >> "%USERPROFILE%\\said.txt"', t)
    x = f.read_text(encoding="utf-8", errors="replace") if f.exists() else "nothing came"
    m = re.search(r"exit (-?\d+)\s*$", x)
    return int(m.group(1)) if m else None, x[:m.start()].strip() if m else x


def as_admin(line, t=90):
    """The same with administrator rights, given without a word: only while `uac(0)`."""
    n = secrets.token_hex(4)
    bat, f = PUB / f"admin-{n}.cmd", PUB / f"admin-{n}.txt"
    bat.write_text(f"@echo off\r\nset ORBITDESK_SERVER=ws://{SERVER}\r\n{line} > {f} 2>&1\r\necho exit %errorlevel% >> {f}\r\n")
    as_person(f'powershell -NoProfile -Command "Start-Process -Wait -WindowStyle Hidden -Verb RunAs cmd.exe \'/c {bat}\'"', t)
    x = f.read_text(encoding="utf-8", errors="replace") if f.exists() else "nothing came"
    m = re.search(r"exit (-?\d+)\s*$", x)
    return int(m.group(1)) if m else None, x[:m.start()].strip() if m else x


# --- what is there -----------------------------------------------------------------
def service():
    """The registered service: program, settings folder, start type, state; None when there is none."""
    t = ps(r"$s = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Services\Orbitdesk' -ErrorAction SilentlyContinue; if ($s) { $s.ImagePath; $s.Start; (Get-Service Orbitdesk -ErrorAction SilentlyContinue).Status }", quiet=True)[1].strip().splitlines()
    if len(t) < 3:
        return None
    m = re.match(r'"?(?:\\\\\?\\)?(.*?orbitdesk\.exe)"?\s+(.*)', t[0], re.I)
    d = re.search(r'--config-dir\s+"?([^"]+)"?', t[0])
    return dict(exe=m.group(1) if m else t[0], dir=d.group(1).strip() if d else None, auto=t[1].strip() == "2", state=t[2].strip())


def from_(s, folder):
    return bool(s) and pathlib.Path(s["exe"]).parent == pathlib.Path(folder)


def close_apps():
    """The person's programs; the service's stay."""
    for p in now():
        if "service run" not in p[2] and "--service" not in p[2]:
            sh(f"taskkill /F /PID {p[0]}", quiet=True)
    time.sleep(4)


def unattended(i, what):
    """The app closed: the service alone answers, also started once more the way Windows does it."""
    close_apps()
    r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3)
    check(r, f"{what}: with the app closed the service answers with the same ID and password", r or reachable(i)[1])
    sh("sc stop Orbitdesk", quiet=True)
    until(lambda: (service() or {}).get("state") == "Stopped", 30, 1)
    sh("sc start Orbitdesk", quiet=True)
    r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3)
    s = service()
    check(r and s and s["auto"], f"{what}: and when it is started anew, which Windows does by itself at its start", (bool(r), s))


def nothing_left(what):
    """Uninstalls whatever is there, then looks."""
    uac(0)
    close_apps()
    V.clean()
    if (PF / "uninstall.exe").exists():
        sh([PF / "uninstall.exe", "/S"], quiet=True)
    time.sleep(6)
    left = ps(r"""
"service: " + [bool](Get-Service Orbitdesk -ErrorAction SilentlyContinue)
"printer: " + (Get-Printer -ErrorAction SilentlyContinue | ? Name -like '*rbitdesk*' | % Name)
"port: " + (Get-PrinterPort -ErrorAction SilentlyContinue | ? Name -like '*rbitdesk*' | % Name)
"ProgramData: " + (Get-ChildItem -Recurse "$env:ProgramData\Orbitdesk" -ErrorAction SilentlyContinue | % FullName)
"programs: " + (Get-ChildItem 'C:\Program Files\Orbitdesk','C:\Users\*\AppData\Local\Programs\Orbitdesk' -ErrorAction SilentlyContinue | % FullName)
"entries: " + (Get-ChildItem HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall | ? { (Get-ItemProperty $_.PSPath).DisplayName -like '*rbitdesk*' } | % Name)
"menu: " + (Get-ChildItem -Recurse 'C:\ProgramData\Microsoft\Windows\Start Menu','C:\Users\*\AppData\Roaming\Microsoft\Windows\Start Menu' -Filter '*rbitdesk*' -ErrorAction SilentlyContinue | % FullName)
"SASGeneration: " + (Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System -Name SoftwareSASGeneration -ErrorAction SilentlyContinue).SoftwareSASGeneration
""", 240, quiet=True)[1]
    ok = "service: False" in left and all(re.search(rf"{x}:\s*$", left, re.M) for x in ("printer", "port", "ProgramData", "programs", "entries", "menu", "SASGeneration"))
    check(ok and not now(), f"{what}, uninstalled: no service, no program, no printer, no entry left", (left.strip(), now()) if not ok else "")
    # The next part begins clean even then.
    sh("sc stop Orbitdesk & sc delete Orbitdesk", quiet=True)
    stop_all()
    shutil.rmtree(PF, ignore_errors=True)


# --- the program's window ----------------------------------------------------------
def bare(t):
    t = unicodedata.normalize("NFD", t.lower().replace("đ", "d"))
    return re.sub(r"[^a-z0-9]", "", "".join(c for c in t if not unicodedata.combining(c)))


def near(f, phrase, box=None, least=0.72, lowest=False):
    """Where a phrase stands, read with letters that may be wrong: marks of Vietnamese are."""
    ws, want, best = words(f, box=box), bare(phrase), (0, None)
    for n in range(1, len(phrase.split()) + 2):
        for i in range(len(ws) - n + 1):
            seg = ws[i:i + n]
            if len({s[5] for s in seg}) > 1:
                continue
            r = difflib.SequenceMatcher(None, want, bare("".join(s[0] for s in seg))).ratio()
            # A button's words may also stand in the sentence above it.
            if r > best[0] + (-0.04 if lowest and best[1] and min(s[2] for s in seg) > best[1][1] + 15 else 0):
                x0, y0 = min(s[1] for s in seg), min(s[2] for s in seg)
                x1, y1 = max(s[1] + s[3] for s in seg), max(s[2] + s[4] for s in seg)
                best = (r, ((x0 + x1) // 2, (y0 + y1) // 2))
    return best[1] if best[0] >= least else None


L = {"en": dict(switch="Run as a service", again="Set up again", title="for everyone?", go="Install", no="Cancel", needs="has to be installed for everyone"),
     "vi": dict(switch="Chạy như dịch vụ", again="Thiết lập lại", title="cho mọi người?", go="Cài đặt", no="Hủy", needs="phải được cài cho mọi người")}


def settings_page(exe, lang="en", theme="light"):
    """Opens the person's program at Settings, General, with the service in view."""
    close_apps()
    c = settings_now()
    c.update(language=lang, theme=theme, check_updates=False)
    (V.SETTINGS / "config.json").write_text(json.dumps(c), encoding="utf-8")
    pid = person(exe)
    w = Win.__new__(Win)
    w.name, w.p, w.pid = "person", None, pid
    w.attach(40, 40, pid=pid)
    w.click(36, w.size()[1] - 100, wait=3)
    return w


def scroll(w, by):
    x, y = w.origin()
    u.SetCursorPos(x + 600, y + 400)
    for _ in range(abs(by)):
        u.mouse_event(0x800, 0, 0, C.c_ulong((-120 if by > 0 else 120) & 0xFFFFFFFF), 0)
        time.sleep(0.1)
    time.sleep(0.8)


def press_word(w, word, name, tries=3):
    for n in range(tries):
        f = shot(name)
        p = near(f, word, w.box(), lowest=True)
        if p:
            click_at(*p, wait=1.2)
            return p
        scroll(w, 3)
    return None


def dialog_of(w, lang, name):
    """The question: its picture, and where its two buttons are, right of each other at the bottom of the card."""
    time.sleep(1)
    f = shot(name)
    # The orange button of the card; what lies behind the card is darker.
    im, (x0, y0, x1, y1) = image(f).convert("RGB"), w.box()
    px = im.load()
    pts = [(x, y) for y in range(y0 + 150, min(y1, im.height) - 60, 3) for x in range(x0 + 300, min(x1, im.width) - 260, 3) if px[x, y][0] > 240 and 100 < px[x, y][1] < 140 and 70 < px[x, y][2] < 110]
    if len(pts) < 60:
        return None, None
    go = (min(p[0] for p in pts) + max(p[0] for p in pts)) // 2, (min(p[1] for p in pts) + max(p[1] for p in pts)) // 2
    say("the card's button at", go, "of", len(pts), "points")
    card = (go[0] - 380, go[1] - 220, go[0] + 70, go[1] + 60)
    say("the card says:", text_of(f, box=card))
    return near(f, L[lang]["title"], card, 0.6), (min(p[0] for p in pts) - 48, go[1])


def switch(w, lang="en"):
    p = near(shot("look"), L[lang]["switch"], w.box())
    w.click(884, p[1] - w.origin()[1] if p else 385, wait=1.5)


def install_button(w, no):
    """Right of Cancel."""
    click_at(no[0] + 78, no[1], wait=1)


def says_within(w, phrase, t, name):
    """A message that stays for some seconds: pictures first, then reading."""
    fs, end, hidden = [], time.time() + t, 0
    while time.time() < end and len(fs) < 12 and hidden < 40:
        try:
            fs.append(shot(f"{name}-{len(fs)}"))
        except OSError:
            # Windows' own screen is still in front.
            end += 1
            hidden += 1
        time.sleep(1)
    hit = next((f for f in fs if says_dark(f, phrase, box=w.box())), None)
    for f in fs:
        if f != (hit or fs[min(1, len(fs) - 1)]):
            pathlib.Path(f).unlink()
    return hit is not None


# --- the parts ---------------------------------------------------------------------
def fetch():
    """The released files, before this machine's GitHub is ours."""
    for end in ("windows-x86_64.msi", "windows-x86_64-setup.exe"):
        urllib.request.urlretrieve(f"https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-{end}", WORK / f"released-0.1.2-{end}")
    S["control"] = True


def ready():
    be(WHO, "me")
    shutil.copy(next(NEW.glob("*-setup.exe")), PUB / "setup-new.exe")
    shutil.copy(next(NEW.glob("*.msi")), PUB / "new.msi")
    # The same program under the number it has now.
    shutil.copy(next((D["prog-windows"] / "dist").glob("*-setup.exe")), PUB / "setup-now.exe")
    shutil.copy(next((D["prog-windows"] / "dist").glob("*.msi")), PUB / "new-before.msi")
    shutil.copy(WORK / "released-0.1.2-windows-x86_64.msi", PUB / "012.msi")
    sh(["net", "user", PLAIN, WPW, "/add", "/y"], quiet=True)
    note("accounts", sh("net localgroup Administrators", quiet=True)[1][-200:])


PARTS[:] = [fetch, *([p for p in PARTS if p.__name__ in ("begin", "whose")]), ready]


def turned_on_in_012(what):
    """As 0.1.2's Settings did it: the program itself, with administrator rights."""
    c, out = as_admin(f'"{V.EXE}" service install')
    time.sleep(5)
    s = service()
    return check(s and s["state"] == "Running" and s["dir"] and pathlib.Path(s["dir"]) == V.SETTINGS, f"{what}: 0.1.2's service runs, with the person's settings", (c, out, s))


def moved(what, c0, i, asked=None):
    """After the move: one copy, in Program Files, with the service and everything the person had."""
    done = until(lambda: version(ALL) == NEXT and not V.MINE.exists(), 90, 1)
    time.sleep(8)
    shot("moved-" + re.sub(r"[^a-z]+", "-", what.lower()).strip("-"))
    check(done, f"{what}: the program is in Program Files and the old copy is gone", (version(ALL), [x.name for x in V.MINE.parent.glob("*")] if V.MINE.parent.exists() else "no folder"))
    if asked is not None:
        check(len(asked.seen) == 1, f"{what}: Windows asked once", (len(asked.seen), asked.said))
    s = service()
    check(from_(s, PF) and s["state"] == "Running", f"{what}: the service runs from Program Files", s)
    check(s and s["dir"] and pathlib.Path(s["dir"]) == V.SETTINGS, f"{what}: with the settings it had", s and s["dir"])
    runs = [p for p in now() if "service run" not in p[2] and "--service" not in p[2]]
    check(len(runs) == 1 and runs[0][1].lower() == str(ALL).lower() and runs[0][3].lower() == V.WHO and runs[0][4] is False and runs[0][6], f"{what}: its window opens again, once, as the person, without administrator rights", now())
    V.same(c0, what)
    c, out = said(f'"{ALL}" service status')
    check("running" in out and "set it up again" not in out, f"{what}: service status is content", (c, out))
    left = ps(f"Get-ItemProperty 'Registry::HKEY_USERS\\*\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' -ErrorAction SilentlyContinue | ? DisplayName -like '*rbitdesk*' | % InstallLocation; Get-ChildItem -Recurse '{V.HOME}\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu' -Filter '*rbitdesk*' | % FullName", quiet=True)[1].strip()
    check(not left, f"{what}: no entry and no shortcut of the old copy", left)
    unattended(i, what)


def entries():
    """What Settings, Apps lists: the folders written down for everyone and for each person."""
    return ps("Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','Registry::HKEY_USERS\\*\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' -ErrorAction SilentlyContinue | ? DisplayName -like '*rbitdesk*' | % { \"$($_.InstallLocation) $($_.DisplayVersion)\" }", quiet=True)[1].split("\n")[:-1]


def rights_of_the_folder(what):
    t = ps(f"foreach ($p in '{PF}', '{ALL}') {{ $a = Get-Acl $p; $p + ' owner ' + $a.Owner; $a.Access | % {{ '  ' + $_.IdentityReference + ' ' + $_.FileSystemRights + ' ' + $_.AccessControlType }} }}", quiet=True)[1]
    note(f"{what}: owner and rights in Program Files", t.strip())


if KIND == "exe":

    @part
    def set_up_again():
        """1, 2: the released 0.1.2 for one person with its service, updated; then Set up again: looked at, refused, done."""
        what = "me, 0.1.2 with the service, updated"
        S["mode"] = "newer"
        uac(0)
        have_012(False)
        if not turned_on_in_012(what):
            return
        pid = person(V.EXE)
        V.window(pid)
        time.sleep(5)
        c0 = settings_now()
        i = c0["last_id"]
        V.press(pid)
        check(until(lambda: version(V.EXE) == NEXT, 90, 1), f"{what}: the new version is in place", version(V.EXE))
        time.sleep(8)
        s = service()
        check(from_(s, V.MINE.parent) and s["state"] == "Running", f"{what}: its service goes on from where it was", s)
        c, out = said(f'"{V.EXE}" service status')
        check("running" in out and "set it up again" in out, f"{what}: service status says to set it up again", (c, out))
        for lang, theme in (("vi", "light"), ("vi", "dark"), ("en", "dark"), ("en", "light")):
            w = settings_page(V.EXE, lang, theme)
            f = shot(f"exposed-{lang}-{theme}")
            p = press_word(w, L[lang]["again"], f"exposed-{lang}-{theme}-button")
            check(p, f"Settings warns and has its button, {lang}, {theme}", text_of(f, box=w.box())[:500] if not p else p)
            if p:
                t, no = dialog_of(w, lang, f"question-{lang}-{theme}")
                check(t and no, f"the question before it, {lang}, {theme}", (t, no))
                if no and (lang, theme) != ("en", "light"):
                    click_at(*no, wait=1)
                    check(not near(shot("look"), L[lang]["title"], w.box(), 0.6), f"Cancel closes it, {lang}, {theme}")
        c0 = dict(settings_now(), last_id=i)
        # No, to Windows' question.
        what = "Set up again, refused"
        uac(5)
        with Asked("no", "refused") as a:
            install_button(w, no)
            until(lambda: a.seen, 20, 0.5)
            told = says_within(w, "nothing changed", 14, "refused-said")
        note(f"{what}: what Windows showed", a.said)
        check(len(a.seen) == 1, f"{what}: Windows asked once", len(a.seen))
        note(f"{what}: it says that nothing changed", told)
        s = service()
        check(V.MINE.exists() and not ALL.exists() and from_(s, V.MINE.parent) and s["state"] == "Running", f"{what}: everything is as it was", (V.MINE.exists(), PF.exists() and [x.name for x in PF.glob("*")], s))
        check(w.pid in [p[0] for p in now()], f"{what}: the window is still there", now())
        V.same(c0, what)
        close_apps()
        r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3)
        check(r, f"{what}: the service still answers", r or reachable(i)[1])
        # And yes.
        what = "Set up again"
        w = settings_page(V.EXE)
        press_word(w, L["en"]["again"], "again-button")
        t, no = dialog_of(w, "en", "again-question")
        with Asked("yes", "again") as a:
            install_button(w, no)
            until(lambda: version(ALL) == NEXT and not V.MINE.exists(), 90, 1)
            time.sleep(4)
        moved(what, c0, i, a)
        rights_of_the_folder(what)
        w = settings_page(ALL)
        f = shot("set-up-again-settings")
        check(not near(f, L["en"]["again"], w.box()), "afterwards Settings no longer warns", text_of(f, box=w.box())[:500])
        nothing_left(what)

    @part
    def uninstalled_with_its_old_service():
        """8: the released 0.1.2 for one person with its service, updated, and uninstalled as it is."""
        what = "me, 0.1.2 with the service, updated, never set up again"
        uac(0)
        have_012(False)
        if turned_on_in_012(what):
            c = as_person(f'"{PUB}\\setup-new.exe" /S /CURRENTUSER /NORUN', 90)
            time.sleep(4)
            s = service()
            check(c == 0 and version(V.MINE) == NEXT and from_(s, V.MINE.parent), f"{what}: the new version, its service still from there", (c, version(V.MINE), s))
            nothing_left(what)

    @part
    def installed_for_everyone_beside_it():
        """3: the released 0.1.2 for one person with its service, then the new installer for everyone."""
        what = "me, 0.1.2 with the service, then the new one for everyone"
        uac(0)
        have_012(False)
        if not turned_on_in_012(what):
            return
        c0 = settings_now()
        i = c0["last_id"]
        c, out = as_admin(f'"{PUB}\\setup-new.exe" /S /ALLUSERS /NORUN')
        time.sleep(6)
        s = service()
        check(c == 0 and from_(s, PF) and s["state"] == "Running" and pathlib.Path(s["dir"]) == V.SETTINGS, f"{what}: the service moved there with its settings", (c, out, s))
        note(f"{what}: the copy for one person", version(V.MINE))
        c, out = said(f'"{ALL}" service status')
        check("running" in out and "set it up again" not in out, f"{what}: service status is content", (c, out))
        unattended(i, what)
        w = settings_page(ALL)
        f = shot("beside-settings")
        check(not near(f, L["en"]["again"], w.box()), f"{what}: Settings doesn't warn", text_of(f, box=w.box())[:500])
        close_apps()
        V.same(c0 | dict(language="en", theme="light", check_updates=False), what)
        nothing_left(what)

    @part
    def everyone_updated():
        """4: the released 0.1.2 for everyone with its service, updated."""
        what = "everyone, 0.1.2 with the service, updated"
        be(WHO, "everyone")
        uac(0)
        S["mode"] = "newer"
        have_012(False, "/SERVICE")
        sh("sc start Orbitdesk", quiet=True)
        time.sleep(4)
        pid = person(ALL)
        V.window(pid)
        time.sleep(5)
        c0 = settings_now()
        V.press(pid)
        check(until(lambda: version(ALL) == NEXT, 90, 1), f"{what}: the new version is in place", version(ALL))
        time.sleep(8)
        rights_of_the_folder(what)
        s = service()
        check(from_(s, PF) and s["state"] == "Running" and pathlib.Path(s["dir"]) == V.SETTINGS, f"{what}: the service runs as before", s)
        c, out = said(f'"{ALL}" service status')
        check("running" in out and "set it up again" not in out, f"{what}: service status is content", (c, out))
        w = settings_page(ALL)
        f = shot("everyone-settings")
        check(not near(f, L["en"]["again"], w.box()), f"{what}: Settings doesn't warn", text_of(f, box=w.box())[:500])
        # Off and on again there: asked by Windows, not by the program. A person presses again after 3 s, or at once, whatever it says by then. A press while it says "Working…" doesn't count, by design; what is shown at the end has to be so.
        read = lambda x: re.sub(r"\s+", " ", text_of(x, box=w.box()))[:700]
        running = lambda t=30: until(lambda: (service() or {}).get("state") == "Running", t, 0.5)
        for n in ("1", "2", "3", "at once 1", "at once 2"):
            p = near(shot("look"), L["en"]["switch"], w.box())
            y = p[1] - w.origin()[1] if p else 385
            t0 = time.time()
            w.click(884, y, wait=0.15 if "once" in n else 3)
            f, s1 = ("once" not in n and shot(f"everyone-settings-off-{n}")), ("once" not in n and service())
            w.click(884, y, wait=3)
            k = n.replace(" ", "-")
            g, s2 = shot(f"everyone-settings-on-{k}"), service()
            settled = until(lambda: not re.search("working", read(shot("look")), re.I), 60, 1)
            took = round(time.time() - t0, 1)
            time.sleep(3)
            e, s3 = shot(f"everyone-settings-end-{k}"), service()
            says = [read(x) if x else None for x in (f, g, e)]
            off = bool(re.search("not installed", says[2], re.I))
            note(f"{what}: off and on again, {n}: until it was done, and what the service was after each press and at the end", (took, s1 and s1["state"], s2 and s2["state"], s3 and s3["state"]))
            check(settled and off == (not s3) and (off or s3["state"] == "Running" and from_(s3, PF)) and not re.search("marked for|cancelled or failed|has not removed", " ".join(x or "" for x in says), re.I), f"{what}: switched off in Settings and pressed again, {n}: no error, and it says what is so", (s3, says))
            if off:
                switch(w)
                check(running(40) and from_(service(), PF), f"{what}: switched off in Settings and pressed again, {n}: then on, and it runs", (service(), read(shot(f"everyone-settings-then-on-{k}"))))
                until(lambda: not re.search("working", read(shot("look")), re.I), 30, 1)
        quick(what)
        unattended(c0["last_id"], what)
        mended_in_place()
        nothing_left(what)
        be(WHO, "me")

    def quick(what):
        """One thing right after another, as a script of an administrator does it."""
        before = service()
        plain = lambda x: x.replace("\\\\?\\", "").replace('"', "").strip().lower()
        real = ps(r"(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Services\Orbitdesk').ImagePath", quiet=True)[1].strip()
        c, out = sh([ALL, "service", "install", "--print"], 30, dict(os.environ, ORBITDESK_CONFIG_DIR=before["dir"]))
        check(c == 0 and plain(out) == plain(real) and service() == before, f"{what}: service install --print shows the line that is registered, and changes nothing", (c, out, real))
        runs = lambda t=25: until(lambda: (service() or {}).get("state") == "Running", t, 0.5)
        for n in range(1, 4):
            c1, o1 = sh([ALL, "service", "stop"], 60)
            c2, o2 = sh([ALL, "service", "start"], 60)
            time.sleep(1)
            check(c1 == 0 and c2 == 0 and runs(), f"{what}: service stop and at once start, time {n}: it runs", (c1, o1[-200:], c2, o2[-200:], service()))
            runs(1) or sh("sc start Orbitdesk", quiet=True)
            runs()
            time.sleep(3)
        for n in range(1, 4):
            c1, o1 = sh([ALL, "service", "uninstall"], 60)
            gone = service()
            c2, o2 = sh([ALL, "service", "install", "--config-dir", before["dir"]], 60)
            s = runs() and service()
            check(c1 == 0 and not gone and c2 == 0 and s and s["dir"] == before["dir"], f"{what}: service uninstall and at once install, time {n}: it runs", (c1, o1[-200:], gone, c2, o2[-300:], s))
            s or sh([ALL, "service", "install", "--config-dir", before["dir"]], 60)
            runs()
            time.sleep(3)
        for n in range(1, 3):
            if not (ALL.parent / "uninstall.exe").exists():
                # The removal before deletes it a moment late, the new one: win_again.py looks at that.
                note(f"{what}: uninstall.exe is missing from the copy installed right after a removal", "")
                subprocess.run(f'start /wait "" "{PUB}\\setup-new.exe" /S /ALLUSERS /SERVICE /NORUN', shell=True, timeout=120)
                runs()
            t0 = time.time()
            c1 = subprocess.run(f'start /wait "" "{ALL.parent}\\uninstall.exe" /S', shell=True, timeout=120).returncode
            took = round(time.time() - t0, 1)
            left, gone = ALL.exists(), service()
            c2 = subprocess.run(f'start /wait "" "{PUB}\\setup-new.exe" /S /ALLUSERS /SERVICE /NORUN', shell=True, timeout=120).returncode
            s = runs() and service()
            time.sleep(8)
            s2 = service()
            check(c1 == 0 and not gone and c2 == 0 and version(ALL) == NEXT and s and s2 and s2["state"] == "Running" and s2["auto"] and from_(s2, PF), f"{what}: removed and at once installed for everyone with its service, time {n}: all there, it runs", (c1, took, left, gone, c2, version(ALL), s, s2))
            note(f"{what}: the settings folder of that service", s2 and s2["dir"])
            if not s2:
                sh([ALL, "service", "install", "--config-dir", before["dir"]], 60)
        # As it was for what comes next. One that is there keeps its settings folder whatever is given, so it goes first.
        sh([ALL, "service", "uninstall"], 60)
        sh([ALL, "service", "install", "--config-dir", before["dir"]], 60)
        runs()
        now_ = service()
        say("after all that:", now_)

    def mended_in_place():
        """The folder in Program Files belongs to the person, as a deployment tool under their account left it with 0.1.2: Set up again makes it right where it is."""
        what = "for everyone, in a folder of the person's own, Set up again"
        sh(["icacls", str(PF), "/setowner", WHO, "/T"], quiet=True)
        sh(["icacls", str(PF), "/grant", f"{WHO}:(OI)(CI)F"], quiet=True)
        before = service()
        w = settings_page(ALL)
        c0 = settings_now()
        uac(5)
        with Asked("yes", "mended") as a:
            p = press_word(w, L["en"]["again"], "mended-button")
            check(p, f"{what}: Settings warns and has its button", p)
            try:
                f = shot("mended-question")
                check(not near(f, L["en"]["title"], w.box(), 0.6), f"{what}: the program itself asks nothing")
            except OSError:
                note(f"{what}: Windows' question came at once", a.said)
            until(lambda: a.seen, 20, 0.5)
            until(lambda: "set it up again" not in said(f'"{ALL}" service status')[1], 40, 2)
            time.sleep(4)
        uac(0)
        check(len(a.seen) == 1, f"{what}: Windows asked once", (len(a.seen), a.said))
        c, out = said(f'"{ALL}" service status')
        check("running" in out and "set it up again" not in out, f"{what}: service status is content", (c, out))
        s = service()
        check(from_(s, PF) and s["state"] == "Running" and s["dir"] == before["dir"], f"{what}: the service runs with the settings it had", (before, s))
        check(w.pid in [x[0] for x in now()], f"{what}: the window stays open", now())
        check(not near(shot("mended-settings"), L["en"]["again"], w.box()), f"{what}: and doesn't warn any more")
        rights_of_the_folder(what)
        V.same(c0, what)
        unattended(c0["last_id"], what)

    @part
    def for_everyone_in_another_folder():
        """/D= for everyone with the service, then a setup without /D=, an update by itself, and Set up again."""
        global PF, ALL
        was, what = (PF, ALL), "for everyone in C:\\Apps\\Orbitdesk"
        uac(0)
        V.clean()
        PF = pathlib.Path("C:/Apps/Orbitdesk")
        ALL = PF / "orbitdesk.exe"
        shutil.rmtree(PF.parent, ignore_errors=True)
        try:
            be(WHO, "everyone")
            as_person(f'"{PUB}\\setup-now.exe" /S /CURRENTUSER /NORUN', 90)
            as_person(f'"{V.MINE}" set-password {PW}', 30)
            V.clean()
            x = settings_now()
            x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, auto_update=False, peers={"123456789": PEER})
            (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
            r = PUB / "apps.txt"

            def setup_(n, *more):
                r.unlink(missing_ok=True)
                c, out = as_admin(f'"{PUB}\\{n}.exe" /S /ALLUSERS /NORUN {" ".join(more)} /RESULT={r}', 120)
                time.sleep(6)
                return c, r.read_text(encoding="utf-8", errors="replace") if r.exists() else ""

            c = setup_("setup-now", "/SERVICE", f"/D={PF}")
            note(f"{what}, as C:\\ hands its rights down: what came of it", (c, service(), sh(["icacls", str(PF.parent)], quiet=True)[1].strip()[:600]))
            if not service():
                # A folder that an administrator has kept for programs.
                sh(["icacls", str(PF.parent), "/inheritance:r", "/grant", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX"], quiet=True)
                c = setup_("setup-now", "/SERVICE", f"/D={PF}")
            s = service()
            check(c[0] == 0 and from_(s, PF) and s["state"] == "Running", f"{what}: installed with the service", (c, s))
            i = until(lambda: settings_now().get("last_id"), 40, 1)
            c = setup_("setup-now")
            s, e = service(), entries()
            check(c[0] == 0 and version(ALL) == NOW and not was[1].exists() and len(e) == 1 and from_(s, PF) and s["state"] == "Running", f"{what}, then setup without /D=: the same folder, one entry, the service runs", (c, version(ALL), was[1].exists(), e, s))
            unattended(i, f"{what}, then setup without /D=")
            # By itself.
            S["mode"] = "newer"
            x = settings_now()
            x.update(check_updates=True, auto_update=True)
            (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
            person(ALL)
            ok = until(lambda: version(ALL) == NEXT, 90, 1)
            time.sleep(10)
            s, e = service(), entries()
            runs = [p[1] for p in now() if "service run" not in p[2] and "--service" not in p[2]]
            check(ok and not was[1].exists() and not V.MINE.exists() and len(e) == 1 and from_(s, PF) and s["state"] == "Running" and [x.lower() for x in runs] == [str(ALL).lower()], f"{what}, updated by itself: the same folder, one entry, the service runs, the program is open again", (version(ALL), e, s, runs))
            mended_in_place()
            close_apps()
            sh([PF / "uninstall.exe", "/S"], quiet=True)
            time.sleep(8)
            check(not service() and not ALL.exists() and not entries(), f"{what}, uninstalled: no service, no program, no entry", (service(), [x.name for x in PF.glob("*")] if PF.exists() else None, entries()))
        finally:
            sh("sc stop Orbitdesk & sc delete Orbitdesk", quiet=True)
            stop_all()
            shutil.rmtree(PF.parent, ignore_errors=True)
            PF, ALL = was
            be(WHO, "me")

    @part
    def for_one_in_another_folder():
        """/D= for one person, updated by itself and by a setup without /D=."""
        what = "for one person in a folder of their own"
        uac(0)
        V.clean()
        exe = V.HOME / "Apps" / "Orbitdesk" / "orbitdesk.exe"
        as_person(f'"{PUB}\\setup-now.exe" /S /CURRENTUSER /NORUN /D={exe.parent}', 90)
        as_person(f'"{exe}" set-password {PW}', 30)
        x = settings_now()
        x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=True, auto_update=True, peers={"123456789": PEER})
        (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
        check(version(exe) == NOW and not V.MINE.exists(), f"{what}: installed", (version(exe), V.MINE.exists()))
        S["mode"] = "newer"
        pid = person(exe)
        c0 = settings_now()
        ok = until(lambda: version(exe) == NEXT, 90, 1)
        time.sleep(10)
        e, runs = entries(), [(p[1], p[3], p[4]) for p in now()]
        check(ok and not V.MINE.exists() and not ALL.exists() and len(e) == 1 and len(runs) == 1 and runs[0][0].lower() == str(exe).lower() and runs[0][2] is False, f"{what}, updated by itself: the same folder, one entry, open again as the person", (version(exe), e, runs))
        V.same(c0, what)
        close_apps()
        as_person(f'"{PUB}\\setup-new.exe" /S /CURRENTUSER /NORUN', 90)
        check(version(exe) == NEXT and not V.MINE.exists() and len(entries()) == 1, f"{what}, then setup without /D=: the same folder", (V.MINE.exists(), entries()))
        as_person(f'"{exe.parent}\\uninstall.exe" /S', 60)
        time.sleep(6)
        check(not exe.exists() and not entries(), f"{what}, uninstalled", entries())
        shutil.rmtree(exe.parent.parent, ignore_errors=True)

    @part
    def turned_on_from_a_copy_for_one():
        """6: this version for one person, no service yet."""
        what = "this version for one person"
        uac(0)
        V.clean()
        c = as_person(f'"{PUB}\\setup-new.exe" /S /CURRENTUSER /NORUN', 90)
        as_person(f'"{V.MINE}" set-password {PW}', 30)
        x = settings_now()
        x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, peers={"123456789": PEER})
        (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
        check(c == 0 and version(V.MINE) == NEXT, f"{what} is installed", (c, version(V.MINE)))
        c, out = as_admin(f'"{V.MINE}" service install')
        check(c not in (0, None) and "Program Files" in out and not service(), f"{what}: service install on the command line is refused, with the reason", (c, out, service()))
        # As from the .zip: the program alone.
        z = V.HOME / "Downloads" / "orbitdesk" / "orbitdesk.exe"
        z.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(V.MINE, z)
        c, out = as_admin(f'"{z}" service install')
        check(c not in (0, None) and "Program Files" in out and not service(), "the .zip's program: service install is refused, with the reason", (c, out))
        for lang in ("vi", "en"):
            w = settings_page(z, lang)
            shot(f"zip-settings-{lang}")
            switch(w, lang)
            told = says_within(w, "installed for everyone" if lang == "en" else "cho m", 5, f"zip-said-{lang}")
            check(not service() and told, f"the .zip's program, switched on in Settings: it says what to do, {lang}", told)
        w = settings_page(V.MINE)
        i = until(lambda: settings_now().get("last_id"), 30, 1)
        time.sleep(2)
        c0 = settings_now()
        switch(w)
        t, no = dialog_of(w, "en", "first-time-question")
        if check(t and no, f"{what}, switched on in Settings: it asks first", (t, no)):
            uac(5)
            with Asked("yes", "first") as a:
                install_button(w, no)
                until(lambda: version(ALL) == NEXT and not V.MINE.exists(), 90, 1)
                time.sleep(4)
            moved(what + ", switched on in Settings", c0, i, a)
        shutil.rmtree(z.parent, ignore_errors=True)
        nothing_left(what)

    @part
    def a_folder_everybody_can_write():
        """7: /D= with such a folder and /SERVICE, with and without a service that was there."""
        uac(0)
        V.clean()
        open_ = pathlib.Path("C:/live-open/Orbitdesk")
        for before in (False, True):
            what = "a folder everybody can write" + (", with a service that was there" if before else "")
            if before:
                c, out = as_admin(f'"{PUB}\\setup-new.exe" /S /ALLUSERS /SERVICE /NORUN')
                time.sleep(5)
                check(from_(service(), PF) and service()["state"] == "Running", f"{what}: first the ordinary way", (c, out, service()))
            open_.mkdir(parents=True, exist_ok=True)
            sh(["icacls", str(open_.parent), "/grant", "Everyone:(OI)(CI)M", "/T"], quiet=True)
            r = PUB / "why.txt"
            r.unlink(missing_ok=True)
            c, out = as_admin(f'"{PUB}\\setup-new.exe" /S /ALLUSERS /SERVICE /NORUN /D={open_} /RESULT={r}')
            time.sleep(6)
            s = service()
            why = r.read_text(encoding="utf-8", errors="replace") if r.exists() else ""
            check(c not in (0, None) and "service" in why, f"{what}: refused, with the reason", (c, why, out))
            check((from_(s, PF) and s["state"] == "Running") if before else not s, f"{what}: " + ("the service goes on from where it was" if before else "no service"), s)
            note(f"{what}: what is installed now", dict(there=[x.name for x in open_.glob("*")], program_files=[x.name for x in PF.glob("*")] if PF.exists() else None))
            if (open_ / "uninstall.exe").exists():
                sh([open_ / "uninstall.exe", "/S"], quiet=True)
                time.sleep(6)
                note(f"{what}: after uninstalling that copy", dict(there=[x.name for x in open_.glob("*")] if open_.exists() else None, service=service()))
        nothing_left("the folder everybody can write")
        shutil.rmtree(open_.parent, ignore_errors=True)

    @part
    def an_ordinary_account():
        """5: somebody who is no administrator turns it on. What Windows asks is looked at and refused; an administrator's half then runs as it would after the password."""
        what = "an ordinary account"
        be(PLAIN, "me")
        uac(5)
        try:
            as_person("whoami /groups > %USERPROFILE%\\who.txt", 60)
            g = (V.HOME / "who.txt").read_text(errors="replace")
            check("S-1-5-32-544" not in g, f"{what}: no administrator (the check itself works)", re.findall(r"S-1-5-32-\d+", g))
            c = as_person(f'"{PUB}\\setup-new.exe" /S /CURRENTUSER /NORUN', 90)
            as_person(f'"{V.MINE}" set-password {PW}', 30)
            x = settings_now()
            x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
            (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
            w = settings_page(V.MINE)
            i = until(lambda: settings_now().get("last_id"), 30, 1)
            switch(w)
            t, no = dialog_of(w, "en", "plain-question")
            if check(t and no, f"{what}, switched on in Settings: it asks first", (t, no)):
                with Asked("no", "plain") as a:
                    install_button(w, no)
                    until(lambda: a.seen, 20, 0.5)
                    told = says_within(w, "nothing changed", 14, "plain-refused-said")
                note(f"{what}: what Windows showed", a.said)
                check(len(a.seen) == 1 and not service() and V.MINE.exists() and not ALL.exists(), f"{what}, no password given: nothing changed", (len(a.seen), service(), told))
            r = PUB / "half.txt"
            r.unlink(missing_ok=True)
            mine, theirs = V.MINE, V.SETTINGS
            be(WHO, "me")
            uac(0)
            c, out = as_admin(f'"{mine.parent}\\uninstall.exe" /PROMOTE "/CONFIG={theirs}" /RESULT={r}')
            be(PLAIN, "me")
            time.sleep(6)
            s = service()
            check(c == 0 and from_(s, PF) and s["state"] == "Running", f"{what}: the administrator's half sets it up in Program Files", (c, out, r.read_text(errors="replace") if r.exists() else "", s))
            check(s and s["dir"] and pathlib.Path(s["dir"]) == theirs, f"{what}: with the ordinary account's settings, not the administrator's", s and s["dir"])
            unattended(i, what)
        finally:
            uac(0)
            nothing_left(what)
            be(WHO, "me")


if KIND == "msi":
    SYS = pathlib.Path(r"C:\Windows\System32\config\systemprofile\AppData\Roaming\orbitdesk")

    def msi(file, *more, do="/i", norestart=True):
        log = OUT / f"msi-{len(list(OUT.glob('msi-*.log')))}.log"
        r = subprocess.run(f'msiexec {do} "{PUB}\\{file}" /qn {"/norestart" if norestart else ""} {" ".join(more)} /l*v "{log}"', shell=False, timeout=300)
        time.sleep(6)
        t = log.read_text(encoding="utf-16", errors="replace") if log.exists() else ""
        log.write_text("\n".join(l for l in t.splitlines() if re.search(r"CustomAction|Service|Return value|RemoveExisting|error", l))[:60000], encoding="utf-8")
        return r.returncode

    def config_of(s):
        f = pathlib.Path(s["dir"]) / "config.json" if s and s["dir"] else None
        return json.loads(f.read_text(encoding="utf-8")) if f and f.exists() else {}

    def set_up_as_deployed():
        """An administrator who deploys it gives the service its server and a password."""
        s = service()
        sh("sc stop Orbitdesk", quiet=True)
        until(lambda: (service() or {}).get("state") == "Stopped", 30, 1)
        sh([ALL, "set-password", PW], 30, dict(os.environ, ORBITDESK_CONFIG_DIR=s["dir"]))
        c = config_of(s)
        c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
        (pathlib.Path(s["dir"]) / "config.json").write_text(json.dumps(c), encoding="utf-8")
        sh("sc start Orbitdesk", quiet=True)
        return until(lambda: config_of(service()).get("last_id"), 40, 1)

    def removed(what):
        c = msi(("new.msi" if version(ALL) == NEXT else "012.msi") if not (PUB / "kept.msi").exists() else "kept.msi", do="/x")
        s, left = service(), [x.name for x in PF.glob("*")] if PF.exists() else []
        check(c == 0 and not s and not left, f"{what}, removed: no service, no program", (c, s, left))
        sh("sc stop Orbitdesk & sc delete Orbitdesk", quiet=True)
        stop_all()
        shutil.rmtree(PF, ignore_errors=True)
        shutil.rmtree(SYS, ignore_errors=True)

    def with_its_window(file, name):
        """As a person does it: a double click, and Windows' question."""
        as_person(f'start "" msiexec /i "{PUB}\\{file}"')
        end, seen = time.time() + 150, []
        time.sleep(4)
        while time.time() < end:
            w = [x for x in windows() if re.search(r"Orbitdesk|Installer", x[3]) and x[2] in ("#32770", "MsiDialogCloseClass", "MsiDialogNoCloseClass")]
            if not w:
                break
            if len(seen) < 3:
                shot(f"msi-window-{name}-{len(seen)}")
            seen.append([x[3] for x in w])
            time.sleep(1.5)
        time.sleep(8)
        note(f"{name}: its windows", seen[:4])
        return 0

    def upgraded(what, i, before, *more, window=False):
        c = with_its_window("new.msi", "upgrade") if window else msi("new.msi", *more)
        s = service()
        check(c == 0 and version(ALL) == NEXT, f"{what}: upgraded", (c, version(ALL)))
        note(f"{what}: the service before and after", (before, s))
        rights_of_the_folder(what)
        ok = check(s and s["state"] == "Running", f"{what}: the service is there and runs", s)
        if ok:
            check(s["dir"] == before["dir"], f"{what}: with the settings it had", (before["dir"], s["dir"]))
            j = until(lambda: config_of(service()).get("last_id"), 30, 1)
            check(j == i, f"{what}: with the same ID", "" if j == i else "another one" if j else "none")
            r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3)
            check(r, f"{what}: reachable with the same ID and password", r or reachable(i)[1])
            c, out = said(f'"{ALL}" service status')
            check("running" in out and "set it up again" not in out, f"{what}: service status is content", (c, out))

    def have_msi(*more):
        fresh()
        # A service of SYSTEM's own looks for its server here, and only for ours.
        SYS.mkdir(parents=True, exist_ok=True)
        (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
        c = msi("012.msi", *more)
        check(c == 0 and version(ALL) == "0.1.2", "the released .msi is installed", (c, version(ALL), service()))

    @part
    def msi_with_its_service():
        for more in ((), ("SERVICE=0",)):
            what = "the .msi with its service, upgraded" + (" with SERVICE=0" if more else "")
            have_msi()
            i = set_up_as_deployed()
            r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3) if i else None
            check(r, f"{what}: 0.1.2 answers before (the check itself works)", (bool(i), service()))
            upgraded(what, i, service(), *more)
            removed(what)

    @part
    def msi_and_settings():
        """Deployed without the service; the person turned it on in Settings, with their own ID and password."""
        be(WHO, "everyone")
        for more in ((), ("SERVICE=0",)):
            what = "the .msi without a service, turned on in Settings, upgraded" + (" with SERVICE=0" if more else "")
            have_msi("SERVICE=0")
            check(not service(), f"{what}: none at first", service())
            as_person(f'"{ALL}" set-password {PW}', 30)
            x = settings_now()
            x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
            (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
            if turned_on_in_012(what):
                i = until(lambda: settings_now().get("last_id"), 40, 1)
                check(until(lambda: reachable(i)[0], 45, 3), f"{what}: 0.1.2 answers before (the check itself works)", service())
                upgraded(what, i, service(), *more)
            removed(what)
        be(WHO, "me")

    def product():
        return ps(r"Get-ChildItem HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall | ? { $p = Get-ItemProperty $_.PSPath; $p.DisplayName -like '*rbitdesk*' -and $p.WindowsInstaller -eq 1 } | % PSChildName", quiet=True)[1].strip()

    def says_so(file, add=False):
        """What the .msi has for REBOOT in its Property table; `add`: written into it."""
        put = "$v = $d.OpenView('INSERT INTO `Property` (`Property`, `Value`) VALUES (''REBOOT'', ''ReallySuppress'')'); $v.Execute(); $v.Close(); $d.Commit(); " if add else ""
        out = ps(f"$i = New-Object -ComObject WindowsInstaller.Installer; $d = $i.OpenDatabase('{file}', {1 if add else 0}); {put}" + "$v = $d.OpenView('SELECT `Value` FROM `Property` WHERE `Property` = ''REBOOT'''); $v.Execute(); $r = $v.Fetch(); if ($r) { $r.StringData(1) }")[1]
        return "ReallySuppress" in out

    def fresh():
        """No package left from the part before: over one that is there an .msi only mends, and nobody starts a service that was killed."""
        V.clean()
        for _ in range(2):
            code = product()
            if not str(code).startswith("{"):
                break
            subprocess.run(f"msiexec /x {code} /qn /norestart", shell=False, timeout=300)
            time.sleep(3)
        sh("sc stop Orbitdesk & sc delete Orbitdesk", quiet=True)

    def new_msi(*more, file="new.msi"):
        fresh()
        SYS.mkdir(parents=True, exist_ok=True)
        (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
        if file == "kept.msi":
            shutil.copy(PUB / "new.msi", PUB / file)
            check(says_so(PUB / file, add=True), "REBOOT=ReallySuppress is in this copy of the .msi")
        c = msi(file, *more)
        check(c == 0 and version(ALL) == NEXT, "the new .msi is installed", (c, version(ALL), service()))

    @part
    def repaired_by_an_ordinary_account():
        """10: a repair, which anybody may ask for, with a settings folder or a program folder of that account's choice."""
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine %USERPROFILE%\\prog", 60)
        mine, prog = V.HOME / "mine", V.HOME / "prog"
        shutil.copy(app(), prog / "orbitdesk.exe")
        as_person(f'set ORBITDESK_CONFIG_DIR={mine}\r\n"{prog}\\orbitdesk.exe" set-password {PW}', 30)
        for with_service in (False, True):
            if TRY and TRY[0] != "01"[with_service]:
                continue
            # With a service there Windows restarts the machine at once, /norestart or not (see `watched`): tried with an .msi that says it may not.
            new_msi("SERVICE=1" if with_service else "SERVICE=0", file="kept.msi" if with_service and not says_so(PUB / "new.msi") else "new.msi")
            before, code = service(), product()
            check(bool(before) == with_service and code.startswith("{"), "the service before the repairs", (before, code))
            tries = {"SERVICEWAS": f'SERVICE=1 SERVICEWAS="x --config-dir {mine}"', "SERVICEWAS, SERVICE=0": f'SERVICE=0 SERVICEWAS="x --config-dir {mine}"', "INSTALLFOLDER": f'SERVICE=1 INSTALLFOLDER="{prog}\\\\"', "CONFIG": f'SERVICE=1 INSTALLFOLDER="{prog}\\\\" SERVICEWAS="x --config-dir {mine}"'}
            for k, (n, more) in enumerate(tries.items()):
                if TRY and TRY[1] != str(k):
                    continue
                what = f"repaired by an ordinary account, {n}, " + ("a service there" if with_service else "no service there")
                c, out = said(f'start /wait msiexec /fa {code} /qn /norestart {more} /l*v "%USERPROFILE%\\repair.log"', 120)
                time.sleep(8)
                log = V.HOME / "repair.log"
                if log.exists():
                    x = log.read_text(encoding="utf-16", errors="replace")
                    (OUT / f"repair-{re.sub(r'[^a-z]+', '-', what.lower())}.log").write_text("\n".join(l for l in x.splitlines() if re.search(r"Service|INSTALLFOLDER|return|1730|rror", l))[:40000], encoding="utf-8")
                s, runs = service(), now()
                mark = PLAIN.lower()
                bad = (s and mark in (s["exe"] + str(s["dir"])).lower()) or [p for p in runs if mark in (p[1] + p[2]).lower()]
                check(not bad, f"{what}: no service with that account's folder, nothing runs from there", (c, s, runs))
                note(f"{what}: what the repair answered, and the service then", (c, s))
                if with_service:
                    check(s and s["dir"] == before["dir"] and from_(s, PF), f"{what}: the service is as before", (before, s))
                else:
                    check(not s, f"{what}: still no service", s)
                    sh([ALL, "service", "uninstall"], 60)
            removed("the .msi after an ordinary account's repairs")
        be(WHO, "me")

    def watched(old, norestart=True, privilege=True):
        """A repair by an ordinary account while the service runs. The machine was gone after it: so Windows Installer may not restart this one, and what it wanted is written down."""
        what = ("0.1.2" if old else "this version") + ", a plain repair by an ordinary account while the service runs" + ("" if norestart else ", without /norestart")
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine", 60)
        if old:
            have_msi("SERVICE=1")
        else:
            new_msi("SERVICE=1")
        before, code = service(), product()
        say("READY")
        time.sleep(4)
        q = sh("sc qprivs msiserver", quiet=True)[1]
        privs = re.findall(r"Se\w+Privilege", q)
        say("Windows Installer's rights:", privs)
        if not privs:
            privs = ["Se" + p + "Privilege" for p in "AssignPrimaryToken Audit Backup ChangeNotify CreateGlobal CreatePagefile CreatePermanent CreateSymbolicLink Debug Impersonate IncreaseBasePriority IncreaseQuota LoadDriver LockMemory ManageVolume ProfileSingleProcess Restore Security SystemEnvironment Systemtime TakeOwnership Tcb Undock".split()]
        if privs:
            sh(f"sc stop msiserver & sc privs msiserver {'/'.join(p for p in privs if p != 'SeShutdownPrivilege')}", quiet=True)
        say(sh("sc qprivs msiserver", quiet=True)[1])
        t0 = time.time()
        stopped, on = [], [True]

        def no_restart():
            while on[0]:
                if subprocess.run(["shutdown", "/a"], capture_output=True).returncode == 0:
                    stopped.append(round(time.time() - t0, 1))
                time.sleep(0.3)
        def ticks():
            """Each second: which programs came and went, and the installer's log so far. Kept outside while it goes on, as the machine may be gone afterwards."""
            was = None
            while on[0]:
                r = subprocess.run(["tasklist", "/fo", "csv", "/nh"], capture_output=True, text=True, errors="replace").stdout
                p = {tuple(x.strip('"') for x in l.split('","')[:2]) for l in r.splitlines() if l.startswith('"')}
                with open(OUT / "ticks.txt", "a", encoding="utf-8") as f:
                    f.write(f"{time.strftime('%H:%M:%S')} {round(time.time() - t0, 1)} {len(p)}" + ("" if was is None else f" came {sorted(p - was)} went {sorted(was - p)}") + "\n")
                was = p
                e = subprocess.run(["wevtutil", "qe", "System", "/c:4", "/rd:true", "/f:text", "/q:*[System[(EventID=1074 or EventID=1073 or EventID=6006 or EventID=109 or EventID=7036 or EventID=7034 or EventID=7031)]]"], capture_output=True, text=True, errors="replace").stdout
                (OUT / "events-so-far.txt").write_text(e, encoding="utf-8")
                try:
                    shutil.copy(log, OUT / "repair-so-far.log")
                except OSError:
                    pass
                time.sleep(0.6)
        import threading
        log = V.HOME / "repair.log"
        threading.Thread(target=no_restart, daemon=True).start()
        threading.Thread(target=ticks, daemon=True).start()
        as_person(f'msiexec /fa {code} /qn {"/norestart" if norestart else ""} /l*v "%USERPROFILE%\\repair.log"\r\necho ended %errorlevel% > "%USERPROFILE%\\ended.txt"')
        done = until(lambda: (V.HOME / "ended.txt").exists(), 150, 1)
        say("ended after", round(time.time() - t0), "s:", (V.HOME / "ended.txt").read_text(errors="replace") if done else "not yet")
        time.sleep(15)
        on[0] = False
        say("restarts called off, seconds after the start:", stopped)
        x = log.read_text(encoding="utf-16", errors="replace") if log.exists() else ""
        (OUT / "repair-watched.log").write_text(x[-400000:], encoding="utf-8")
        for l in x.splitlines():
            if re.search(r"reboot|restart|in use|3010|1641|RESTART|disallowed|shut ?down|Return value 3|status: \d|hold", l, re.I):
                say("   ", l[:260])
        say(ps("Get-WinEvent -FilterHashtable @{LogName='System'; StartTime=(Get-Date).AddMinutes(-6)} -ErrorAction SilentlyContinue | ? { $_.Id -in 1074,1076,6006,6008,7036,7040,7034,7031 -or $_.ProviderName -like '*Restart*' } | select -First 30 | % { \"$($_.TimeCreated.ToString('HH:mm:ss')) $($_.ProviderName) $($_.Id) $($_.Message)\" }", quiet=True)[1][:4000])
        say(ps("Get-WinEvent -FilterHashtable @{LogName='Application'; StartTime=(Get-Date).AddMinutes(-6)} -ErrorAction SilentlyContinue | ? { $_.ProviderName -in 'MsiInstaller','Microsoft-Windows-RestartManager' } | select -First 30 | % { \"$($_.TimeCreated.ToString('HH:mm:ss')) $($_.ProviderName) $($_.Id) $($_.Message)\" }", quiet=True)[1][:5000])
        wants = re.search(r"initiat\w* (?:a )?(?:system )?(?:reboot|restart|shutdown)|1641|Restarting the system|InitiateSystemShutdown", x, re.I)
        s = service()
        check(done and not wants and not stopped, f"{what}: the computer isn't restarted", (done, wants and wants.group(0), stopped))
        check(s and s["state"] == "Running" and s["dir"] == before["dir"], f"{what}: the service runs as before", (before, s))
        be(WHO, "me")

    @part
    def repaired_with_the_restart_put_off_in_the_package():
        """The same repair, with one line more in the .msi: REBOOT=ReallySuppress in its Property table."""
        what = "a plain repair by an ordinary account while the service runs, the .msi says REBOOT=ReallySuppress itself"
        shutil.copy(PUB / "new.msi", PUB / "kept.msi")
        check(says_so(PUB / "kept.msi", add=not says_so(PUB / "new.msi")), "the line is in the .msi")
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine", 60)
        V.clean()
        SYS.mkdir(parents=True, exist_ok=True)
        (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
        check(msi("kept.msi", "SERVICE=1") == 0 and service(), "that .msi is installed, with the service", service())
        before = service()
        c, out = said(f'start /wait msiexec /fa {product()} /qn /l*v "%USERPROFILE%\\repair.log"', 120)
        time.sleep(20)
        s = service()
        check(s and s["state"] == "Running" and s["dir"] == before["dir"], f"{what}: the computer goes on, and so does the service", (c, before, s))
        c = msi("kept.msi", do="/x")
        check(c in (0, 3010) and not service(), f"{what}: and it can be removed", (c, service()))
        be(WHO, "me")

    def may_not_restart():
        """The .msi with REBOOT=ReallySuppress: as built, or a copy with that line."""
        if says_so(PUB / "new.msi"):
            return "new.msi"
        shutil.copy(PUB / "new.msi", PUB / "kept.msi")
        check(says_so(PUB / "kept.msi", add=True), "REBOOT=ReallySuppress is in this copy of the .msi")
        return "kept.msi"

    def with_service_on(file="new.msi"):
        fresh()
        SYS.mkdir(parents=True, exist_ok=True)
        (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
        check(msi(file, "SERVICE=1") == 0 and service(), "installed, with the service", service())
        return service(), product()

    def started_anew():
        """So that the service holds the program's file as it lies there now: a repair before it has put a new one there."""
        sh("sc stop Orbitdesk", quiet=True)
        until(lambda: (service() or {}).get("state") == "Stopped", 30, 1)
        sh("sc start Orbitdesk", quiet=True)
        until(lambda: (service() or {}).get("state") == "Running", 30, 1)
        time.sleep(3)

    def asked_by_the_plain_one(line, name, t=120):
        """One msiexec line of the ordinary account's: its exit code and what the installer's log has of it."""
        (V.HOME / "repair.log").unlink(missing_ok=True)
        c, out = said(f'start /wait msiexec {line} /l*v "%USERPROFILE%\\repair.log"', t)
        log = V.HOME / "repair.log"
        x = log.read_text(encoding="utf-16", errors="replace") if log.exists() else ""
        l = [m[:300] for m in x.splitlines() if re.search(r"Command Line:|gnoring disallowed|REBOOT|critical application|SERVICEWAS|INSTALLFOLDER|Error \d|MainEngineThread|RebootAction|SetREBOOT|InstallService|Return value 3", m)]
        (OUT / f"asked-{re.sub(r'[^a-zA-Z0-9]+', '-', name)}.log").write_text("\n".join(l), encoding="utf-8")
        return c, l

    @part
    def repaired_every_way():
        """An ordinary account's repairs while the service runs. /f drops what is said after it, /i with REINSTALL passes it on."""
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine %USERPROFILE%\\prog", 60)
        mine, prog = V.HOME / "mine", V.HOME / "prog"
        shutil.copy(app(), prog / "orbitdesk.exe")
        check(says_so(PUB / "new.msi"), "the .msi as built says REBOOT=ReallySuppress")
        before, code = with_service_on()
        again = f"/i {code} REINSTALL=ALL REINSTALLMODE=a /qn"
        own = {"SERVICEWAS": f'SERVICE=1 SERVICEWAS="x --config-dir {mine}"', "SERVICE=0": f'SERVICE=0 SERVICEWAS="x --config-dir {mine}"', "INSTALLFOLDER": f'SERVICE=1 INSTALLFOLDER="{prog}\\\\"', "both": f'SERVICE=1 INSTALLFOLDER="{prog}\\\\" SERVICEWAS="x --config-dir {mine}"'}
        lines = {"/fa /qn": f"/fa {code} /qn", "/fa /qn /norestart": f"/fa {code} /qn /norestart", "/fa /qn REBOOT=Force": f"/fa {code} /qn REBOOT=Force"}
        lines |= {f"/i REINSTALL, {n}": f"{again} {m}" for n, m in own.items()}
        lines |= {"/i SERVICE=1 alone": f'/i {code} /qn {own["both"]}', "/x": f"/x {code} /qn", "/i REMOVE=Main": f"/i {code} /qn REMOVE=Main"}
        for n, line in lines.items():
            what = f"an ordinary account, {n}, the service on"
            started_anew()
            c, l = asked_by_the_plain_one(line, n)
            time.sleep(6)
            s, runs, mark = service(), now(), PLAIN.lower()
            bad = (s and mark in (s["exe"] + str(s["dir"])).lower()) or [p for p in runs if mark in (p[1] + p[2]).lower()]
            check(s and s == before and not bad and version(ALL) == NEXT, f"{what}: no restart, the service and its settings as before, nothing from that account's folder", (c, s, bad, version(ALL)))
            note(f"{what}: what arrived, and what the installer says", [x[-200:] for x in l if re.search(r"Command Line:|gnoring|critical|Error|MainEngine", x)])
        # With a window.
        started_anew()
        V.HOME.joinpath("asked.txt").unlink(missing_ok=True)
        as_person(f'start /wait msiexec /fa {code} /qb\r\necho %errorlevel% > "%USERPROFILE%\\asked.txt"')
        for n in range(3):
            time.sleep(6)
            shot(f"qb-{n}")
        f = V.HOME / "asked.txt"
        check(f.exists() and f.read_text().strip() in ("3010", "0") and service() == before, "an ordinary account, /fa /qb, the service on: it ends by itself without a question, no restart, the service as before", (f.read_text() if f.exists() else "still open", [x[3] for x in windows() if re.search(r"Orbitdesk|Installer", x[3])], service()))
        removed("the .msi after all that")
        # And without a service: what arrives this way must not make one.
        check(msi("new.msi", "SERVICE=0") == 0 and not service(), "installed without a service", service())
        for n, m in own.items():
            c, l = asked_by_the_plain_one(f"{again} {m}", f"none there, {n}")
            time.sleep(6)
            runs = [p for p in now() if PLAIN.lower() in (p[1] + p[2]).lower()]
            check(not service() and not runs, f"an ordinary account, /i REINSTALL, {n}, no service there: still none, nothing from that account's folder", (c, service(), runs))
            note(f"none there, {n}: what arrived, and what the installer says", [x[-200:] for x in l if re.search(r"Command Line:|gnoring|critical|Error|MainEngine", x)])
        removed("the .msi without a service after all that")
        be(WHO, "me")

    def forced(control):
        """REBOOT=Force by way of /i with REINSTALL, which passes it on. `control`: the .msi without the action that sets it again, to see that the word arrives and counts."""
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine", 60)
        f = "new.msi"
        check(says_so(PUB / f), "the .msi as built says REBOOT=ReallySuppress")
        if control:
            f = "kept.msi"
            shutil.copy(PUB / "new.msi", PUB / f)
            c, out = ps(f"$i = New-Object -ComObject WindowsInstaller.Installer; $d = $i.OpenDatabase('{PUB / f}', 1); $v = $d.OpenView('DELETE FROM `InstallExecuteSequence` WHERE `Action` = ''SetREBOOT'''); $v.Execute(); $v.Close(); $d.Commit(); $v = $d.OpenView('SELECT `Action` FROM `InstallExecuteSequence` WHERE `Action` = ''SetREBOOT'''); $v.Execute(); 'left: ' + [bool]$v.Fetch()")
            check("left: False" in out, "the action that sets it again is taken out of this copy", (c, out[-300:]))
        before, code = with_service_on(f)
        say("READY")
        time.sleep(4)
        for word in ("Force", "F"):
            say(f"now REBOOT={word}")
            c, l = asked_by_the_plain_one(f"/i {code} REINSTALL=ALL REINSTALLMODE=a /qn REBOOT={word}", f"REBOOT {word}")
            say(f"REBOOT={word}: still here, exit code", c)
            for x in l:
                say("   ", x[:260])
            time.sleep(7)
            s = service()
            check(s and s == before, f"an ordinary account, /i REINSTALL REBOOT={word}, the service on: the computer and the service go on", (c, s))
        be(WHO, "me")

    @part
    def forced_as_built():
        forced(False)

    @part
    def forced_without_the_action():
        forced(True)

    @part
    def repaired_with_force():
        """An ordinary account says REBOOT=Force itself. The machine may be gone afterwards, so this one is kept from outside."""
        f = may_not_restart()
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine", 60)
        V.clean()
        SYS.mkdir(parents=True, exist_ok=True)
        (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
        check(msi(f, "SERVICE=1") == 0 and service(), "installed, with the service", service())
        before, code = service(), product()
        on = [True]

        def keep():
            while on[0]:
                for g in V.HOME.glob("repair-*.log"):
                    try:
                        (OUT / g.name).write_text(g.read_text(encoding="utf-16", errors="replace"), encoding="utf-8")
                    except OSError:
                        pass
                time.sleep(0.2)
        import threading
        threading.Thread(target=keep, daemon=True).start()
        say("READY")
        time.sleep(4)
        for n, word in enumerate(("Force", "F")):
            say(f"now REBOOT={word}")
            c, out = said(f'start /wait msiexec /fa {code} /qn REBOOT={word} /l*v "%USERPROFILE%\\repair-{n}.log"', 120)
            say(f"REBOOT={word}: still here, exit code", c)
            time.sleep(12)
            s = service()
            check(s and s["state"] == "Running" and s["dir"] == before["dir"], f"a repair by an ordinary account with REBOOT={word}: the computer and the service go on", (c, s))
        on[0] = False
        be(WHO, "me")

    def silently_as(who, file, *more, do="/i"):
        """Without /norestart, as an administrator or as SYSTEM, which is what deployment tools are."""
        if who == "administrator":
            return msi(file, *more, do=do, norestart=False)
        r = PUB / "system.txt"
        r.unlink(missing_ok=True)
        b = PUB / "system.cmd"
        b.write_text(f'@echo off\r\nset > "{PUB}\\system-env.txt"\r\nmsiexec {do} "{PUB}\\{file}" /qn {" ".join(more)} /l*v "{PUB}\\system.log"\r\necho %errorlevel% > "{r}"\r\n')
        sh(f'schtasks /create /tn live-msi /tr "cmd /c {b}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn live-msi', quiet=True)
        until(lambda: r.exists() and r.read_text().strip(), 240, 1)
        time.sleep(6)
        return int(r.read_text().strip()) if r.exists() and r.read_text().strip() else None

    def started():
        """When the service's process began, and how many of them there are."""
        return ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | ? CommandLine -match 'service run' | % { ([DateTimeOffset]$_.CreationDate).ToUnixTimeSeconds() }", quiet=True)[1].split()

    def whose(what, s):
        """Whose folder holds the service's settings, and who may read them."""
        d = s and s["dir"]
        note(f"{what}: the service's settings folder, and who may read it", (d, sh(f'icacls "{d}\\config.json"', quiet=True)[1].strip()[:600] if d else None))

    def silently(who):
        what = f"silently, as {'an administrator' if who == 'administrator' else 'SYSTEM'}, without /norestart"
        f = may_not_restart()
        be(WHO, "everyone")
        # New.
        V.clean()
        SYS.mkdir(parents=True, exist_ok=True)
        (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
        c = silently_as(who, f, "SERVICE=1")
        s = service()
        check(c == 0 and version(ALL) == NEXT and s and s["state"] == "Running", f"{what}: a new install", (c, version(ALL), s))
        whose(what, s)
        if who != "administrator":
            silently_as(who, f, do="/x")
            have = silently_as(who, "012.msi", "SERVICE=1")
            whose(f"{what}: 0.1.2", service())
            silently_as(who, "012.msi", do="/x")
            c = silently_as(who, f, "SERVICE=1")
        c = silently_as(who, f, do="/x")
        check(c == 0 and not service() and not ALL.exists(), f"{what}: and removed", (c, service(), ALL.exists()))
        # From 0.1.2, its service on and its window open.
        have_msi("SERVICE=0")
        as_person(f'"{ALL}" set-password {PW}', 30)
        x = settings_now()
        x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
        (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
        if not turned_on_in_012(what):
            return
        i = until(lambda: settings_now().get("last_id"), 40, 1)
        pid = person(ALL)
        check(V.window(pid), f"{what}: 0.1.2's window is open", now())
        before, t = service(), time.time()
        c = silently_as(who, f)
        s, began = service(), started()
        check(c == 0 and version(ALL) == NEXT, f"{what}: 0.1.2 with its service and its window open, upgraded", (c, version(ALL)))
        check(s and s["state"] == "Running" and s["dir"] == before["dir"] and len(began) == 1 and int(began[0]) >= t - 1, f"{what}: the service runs the new version, with the settings it had", (before, s, began, round(t)))
        note(f"{what}: what runs then", [p[1:] for p in now()])
        check(settings_now().get("last_id") == i, f"{what}: the same ID")
        unattended(i, what)
        pid = person(ALL)
        V.window(pid)
        c = silently_as(who, f, do="/x")
        check(c == 0 and not service() and not ALL.exists() and not now(), f"{what}: removed with its window open", (c, service(), ALL.exists(), now()))
        left = ps("(Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager').PendingFileRenameOperations -match 'rbitdesk'", quiet=True)[1].strip()
        check(not left, f"{what}: nothing waits for a restart", left)
        be(WHO, "me")

    DEF = pathlib.Path(r"C:\Users\Default\AppData\Roaming\orbitdesk")
    PUBLIC = pathlib.Path(r"C:\Users\Public")
    SECRETS = ("keypair", "secret", "uuid", "last_id", "permanent")
    LINES = {"the .msi": f'msiexec /i "{PUB}\\new.msi" /qn SERVICE=1', "setup /S /ALLUSERS /SERVICE": f'start /wait "" "{PUB}\\setup-new.exe" /S /ALLUSERS /SERVICE /NORUN /RESULT={PUB}\\deploy-said.txt',
             "0.1.2's .msi": f'msiexec /i "{PUB}\\012.msi" /qn SERVICE=1', "0.1.2's setup": f'start /wait "" "{PUB}\\setup-012.exe" /S /ALLUSERS /SERVICE'}
    WAYS_IN = ("a scheduled task", "a Windows service")

    def deployed(way, line):
        """A line that SYSTEM runs, as deployment tools do: (what it ended with, whose folders it was given)."""
        b, r, e = PUB / "deploy.cmd", PUB / "deploy.txt", PUB / "deploy-env.txt"
        for f in (r, e, PUB / "deploy-said.txt"):
            f.unlink(missing_ok=True)
        b.write_text(f'@echo off\r\nset > "{e}"\r\n{line}\r\necho %errorlevel% > "{r}"\r\n')
        if way == "a scheduled task":
            sh(f'schtasks /create /tn live-deploy /tr "cmd /c {b}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn live-deploy', quiet=True)
        else:
            # It isn't a real service, so Windows gives up on the first cmd; the second one goes on.
            sh(f'sc create live-deploy binPath= "cmd.exe /c start /b cmd.exe /c {b}" type= own start= demand & sc start live-deploy & sc delete live-deploy', quiet=True)
        until(lambda: r.exists() and r.read_text().strip(), 240, 1)
        time.sleep(6)
        env = e.read_text(errors="replace") if e.exists() else ""
        return r.read_text().strip() if r.exists() else None, re.findall(r"^(?:USERPROFILE|APPDATA|USERNAME)=.*", env, re.M)

    def taken_away():
        s = service()
        if product():
            msi("new.msi" if version(ALL) == NEXT else "012.msi", do="/x")
        elif (PF / "uninstall.exe").exists():
            sh([PF / "uninstall.exe", "/S"], quiet=True)
            time.sleep(6)
        for d in {DEF, SYS, pathlib.Path(s["dir"]) if s and s["dir"] else DEF}:
            shutil.rmtree(d, ignore_errors=True)
        V.clean()

    def of_account(u):
        f = pathlib.Path("C:/Users") / u / "AppData/Roaming/orbitdesk/config.json"
        return json.loads(f.read_text(encoding="utf-8")) if f.exists() else {}

    def new_account(u):
        """An account made now, signed in once so that Windows gives it its folders."""
        sh(["net", "user", u, WPW, "/add", "/y"], quiet=True)
        be(u, "me")
        try:
            as_person("whoami > %USERPROFILE%\\who.txt", 60)
            return V.HOME.exists()
        finally:
            be(WHO, "me")

    def in_common(x, a):
        return [k for k in SECRETS if x.get(k) and x[k] == a.get(k)]

    def readable_by_all(d):
        """Who besides SYSTEM and administrators is named on the folder and its settings."""
        t = "".join(sh(["icacls", str(p)], quiet=True)[1].replace(str(p), "") for p in (d, d / "config.json"))
        who = re.findall(r"^\s*(\S[^:\n]*):\(", t, re.M)
        return sorted({w.strip() for w in who} - {"NT AUTHORITY\\SYSTEM", "BUILTIN\\Administrators"})

    def ours_in_shared_profiles():
        found = [str(x) for x in DEF.rglob("*")] if DEF.exists() else []
        return found + [str(x) for x in PUBLIC.rglob("*rbitdesk*") if x.parent.name not in ("Desktop",) and x.parent != PUB and PUB not in x.parents]

    def status_says():
        return as_admin(f'"{ALL}" service status')[1]

    def answers(i, pw=PW):
        """A visitor gets in with this ID and password."""
        def once():
            v = visitor("vis", i, "--wait", "1", log="vis-system", pw=pw)
            v.done(40)
            return "connected;" in v.text() and "yes" or None
        return until(once, 50, 3)

    def older_setup():
        shutil.copy(WORK / "released-0.1.2-windows-x86_64-setup.exe", PUB / "setup-012.exe")

    @part
    def installed_by_system():
        """Where the service keeps its settings when SYSTEM installs it, as deployment tools do: from a scheduled task, and from a Windows service. And what an account made afterwards begins with."""
        uac(0)
        taken_away()
        k = 0
        for way in WAYS_IN:
            for n in ("the .msi", "setup /S /ALLUSERS /SERVICE"):
                k += 1
                what = f"{n}, run as SYSTEM by {way}"
                c, env = deployed(way, LINES[n])
                s = until(service, 20, 1)
                note(f"{what}: answered, its surroundings, and the service", (c, env, s))
                check(c == "0" and s and s["state"] == "Running" and s["dir"] and pathlib.Path(s["dir"]) == SYS, f"{what}: the service runs, with its settings in SYSTEM's own profile", (c, s))
                if s and s["dir"]:
                    d = pathlib.Path(s["dir"])
                    until(lambda: (d / "config.json").exists(), 20, 1)
                    others = readable_by_all(d)
                    check(not others, f"{what}: only SYSTEM and administrators are named on the folder and the settings", others or sh(["icacls", str(d / "config.json")], quiet=True)[1].strip())
                    c2, out = said(f'type "{d}\\config.json"')
                    check(c2 != 0 and "keypair" not in out, f"{what}: the person at the computer can't read them", out[:200])
                    check(not ours_in_shared_profiles(), f"{what}: nothing of ours in the Default or the Public profile", ours_in_shared_profiles())
                    check("other accounts can read" not in status_says(), f"{what}: service status has nothing to say about it", status_says())
                    there, same = new_account(f"livenew{k}"), in_common(of_account(f"livenew{k}"), config_of(s))
                    check(there and not same and not of_account(f"livenew{k}"), f"{what}: an account made afterwards has nothing of the service's settings", (there, same))
                taken_away()
                check(not service(), f"{what}: taken away again", service())

    @part
    def set_up_by_system_with_012():
        """The released 0.1.2 installed by SYSTEM with a password, upgraded by SYSTEM, each way in with each package."""
        uac(0)
        older_setup()
        n = 0
        for way in WAYS_IN:
            for new in ("the .msi", "setup /S /ALLUSERS /SERVICE"):
                n += 1
                what = f"0.1.2's .msi by SYSTEM, upgraded with {new} by {way}"
                taken_away()
                c, _ = deployed("a scheduled task", LINES["0.1.2's .msi"])
                before = until(service, 20, 1)
                if not check(c == "0" and before and pathlib.Path(before["dir"]) == DEF, f"{what}: 0.1.2 is there, its settings in the Default profile", (c, before)):
                    continue
                i = set_up_as_deployed()
                check(answers(i), f"{what}: 0.1.2 is reachable with its password", i)
                a = config_of(service())
                (DEF / "somebody-elses.txt").write_text("not ours")
                new_account(f"livecopy{n}")
                note(f"{what}: what an account made while 0.1.2 was there has of it", in_common(of_account(f"livecopy{n}"), a))
                c, _ = deployed(way, LINES[new])
                s = until(service, 20, 1)
                r = PUB / "deploy-said.txt"
                check(c == "0" and version(ALL) == NEXT, f"{what}: upgraded", (c, version(ALL), r.read_text(errors="replace")[:300] if r.exists() else ""))
                check(from_(s, PF) and s["state"] == "Running" and s["dir"] and pathlib.Path(s["dir"]) == SYS, f"{what}: the service runs, with its settings in SYSTEM's own profile", s)
                b_ = config_of(s)
                check(set(in_common(b_, a)) == {k for k in SECRETS if a.get(k)} and b_.get("permanent"), f"{what}: the same ID, key, secret and password", in_common(b_, a))
                check(answers(i), f"{what}: reachable with the same ID and password", i)
                left = [x.name for x in DEF.rglob("*")] if DEF.exists() else []
                check(left == ["somebody-elses.txt"], f"{what}: our files are gone from the Default profile, somebody else's stays", left)
                others = readable_by_all(SYS)
                check(not others, f"{what}: only SYSTEM and administrators are named on the folder and the settings", others)
                out = status_says()
                check("running" in out and "other accounts can read" not in out, f"{what}: service status is content", out)
                there, same = new_account(f"liveafter{n}"), in_common(of_account(f"liveafter{n}"), b_)
                check(there and not same, f"{what}: an account made afterwards has nothing of it", same)
                shutil.rmtree(DEF, ignore_errors=True)
        # 0.1.2's setup was not concerned: it goes on where it is.
        if (PUB / "setup-012.exe").exists():
            what = "0.1.2's setup by SYSTEM, upgraded with the new setup by SYSTEM"
            taken_away()
            c, _ = deployed("a scheduled task", LINES["0.1.2's setup"])
            before = until(service, 20, 1)
            i = set_up_as_deployed()
            c, _ = deployed("a scheduled task", LINES["setup /S /ALLUSERS /SERVICE"])
            s = until(service, 20, 1)
            check(c == "0" and version(ALL) == NEXT and s and s["state"] == "Running" and s["dir"] == before["dir"] and answers(i), f"{what}: the same folder, ID and password", (c, before, s))
        taken_away()

    @part
    def settings_that_cannot_be_moved():
        """A folder named config.json where the settings should go."""
        uac(0)
        for n, new in enumerate(("the .msi", "setup /S /ALLUSERS /SERVICE")):
            what = f"the way for the settings is blocked, upgraded with {new}"
            taken_away()
            deployed("a scheduled task", LINES["0.1.2's .msi"])
            i = set_up_as_deployed()
            a = config_of(service())
            (SYS / "config.json").mkdir(parents=True)
            (SYS / "config.json" / "in-the-way.txt").write_text("x")
            c, _ = deployed("a scheduled task", LINES[new])
            s = until(service, 20, 1)
            r = PUB / "deploy-said.txt"
            note(f"{what}: it ended with, and said", (c, r.read_text(errors="replace")[:600] if r.exists() else ""))
            check(version(ALL) == NEXT and from_(s, PF) and s["state"] == "Running" and pathlib.Path(s["dir"]) == DEF, f"{what}: the new version's service goes on from the old place", (version(ALL), s))
            check(set(in_common(config_of(s), a)) == {k for k in SECRETS if a.get(k)}, f"{what}: with the same ID and keys", in_common(config_of(s), a))
            check(answers(i), f"{what}: reachable with the same ID and password", i)
            out = status_says()
            check("other accounts can read" in out and str(DEF).lower() in out.lower(), f"{what}: service status says so", out)
            left = sorted(x.name for x in SYS.iterdir())
            check(left == ["config.json"], f"{what}: nothing half done is left where they should go", left)
            shutil.rmtree(SYS / "config.json")
            # What it advises: run the installer again. The .msi that is there only repairs itself when asked to.
            again_ = f'msiexec /fa "{PUB}\\new.msi" /qn' if n == 0 else LINES[new]
            c, _ = deployed("a scheduled task", again_)
            s = until(service, 20, 1)
            ok = s and s["state"] == "Running" and pathlib.Path(s["dir"]) == SYS and not (DEF / "config.json").exists()
            check(ok, f"{what}: the way is free and the installer is run again: moved", (c, s, (DEF / "config.json").exists()))
            if not ok:
                c, out = as_admin(f'"{ALL}" service install')
                s = service()
                note(f"{what}: then by service install", (c, out, s))
            check(answers(i), f"{what}: and still reachable with the same ID and password", i)
        taken_away()

    def blocks_of(file, heading):
        """The PowerShell lines of a document, under a heading, as they stand there."""
        t = (ROOT / file).read_text(encoding="utf-8").split(heading, 1)[1]
        return re.search(r"```powershell\n(.*?)```", t, re.S).group(1)

    def pasted(text, name):
        """Copied into the PowerShell 5.1 that comes with Windows, in a window of an administrator, by Ctrl+V; gives its transcript."""
        log, done = OUT / f"{name}-transcript.txt", PUB / f"{name}-done.txt"
        for f in (log, done):
            f.unlink(missing_ok=True)
        e = {k: v for k, v in os.environ.items() if not k.startswith("ORBITDESK")}
        p = subprocess.Popen(["powershell.exe", "-NoExit", "-Command", f"$Host.UI.RawUI.WindowTitle = 'live-paste'; Start-Transcript '{log}'; $PSVersionTable.PSVersion.ToString(); $Error.Clear()"], creationflags=subprocess.CREATE_NEW_CONSOLE, env=e)
        w = until(lambda: next((w for w in windows() if "live-paste" in w[3]), None), 30, 0.5)
        time.sleep(3)
        x, y, ww, hh = w[4]
        click_at(x + 200, y + 12)
        ps(f"Set-Clipboard -Value (Get-Content -Raw -Encoding UTF8 '{PUB}\\{name}.txt')", quiet=True) if (PUB / f"{name}.txt").write_text(text, encoding="utf-8") else None
        keys("ctrl+v", wait=3)
        shot(f"{name}-pasted")
        keys("enter", wait=1)
        # What comes last is typed: how many errors there were, and that it came this far.
        time.sleep(25)
        type_text(f"'errors: ' + $Error.Count; $Error | Select-Object -First 5 | Out-String; 'done' > '{done}'; Stop-Transcript")
        keys("enter", wait=1)
        until(done.exists, 60, 0.5)
        time.sleep(1)
        shot(f"{name}-done")
        sh(f"taskkill /F /T /PID {p.pid}", quiet=True)
        t = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
        m = re.findall(r"^errors: (\d+)", t, re.M)
        return t, int(m[-1]) if m else None

    @part
    def the_steps_in_the_documents():
        """README's and SECURITY.md's PowerShell, pasted as they stand; only the address of the server is ours, and where README has it in a comment, it is taken out of the comment."""
        uac(0)
        taken_away()
        mine = f"ws://{SERVER}"
        ad = Admin()
        # README: a service set up by SYSTEM, its password and ID.
        what = "README, a service set up by SYSTEM"
        deployed("a scheduled task", LINES["the .msi"])
        before = config_of(service())
        text = blocks_of("README.md", "#### A service set up by SYSTEM")
        text = text.replace('# With your own server: & $orbitdesk', '& $orbitdesk').replace("wss://remote.example.com", mine)
        t, bad = pasted(text, "readme")
        pw = re.search(r'set-password "([^"]+)"', text).group(1)
        s, c = service(), config_of(service())
        note(f"{what}: what the window shows", t[-1500:])
        check(bad == 0, f"{what}: pasted into PowerShell 5.1, no error", (bad, re.findall(r"PSVersion: .*|^5\.1.*", t, re.M)[:2]))
        check(s and s["state"] == "Running" and pathlib.Path(s["dir"]) == SYS, f"{what}: the service runs again", s)
        i = until(lambda: config_of(service()).get("last_id"), 40, 1)
        shown = [re.sub(r"\D", "", l) for l in t.splitlines()]
        note(f"{what}: the ID it printed is the computer's", (i and i in shown, bool(before.get("last_id"))))
        check(i and answers(i, pw), f"{what}: reachable with the password that was set", i)
        e = [l for l in ps("[Environment]::GetEnvironmentVariable('ORBITDESK_CONFIG_DIR','User'); [Environment]::GetEnvironmentVariable('ORBITDESK_CONFIG_DIR','Machine')", quiet=True)[1].split() if l]
        check(not e, f"{what}: nothing stays set", e)
        taken_away()

        # SECURITY.md: a computer that 0.1.2's .msi left readable.
        what = "SECURITY.md, a computer set up by SYSTEM with 0.1.2"
        deployed("a scheduled task", LINES["0.1.2's .msi"])
        i = set_up_as_deployed()
        sh("sc stop Orbitdesk", quiet=True)
        until(lambda: (service() or {}).get("state") == "Stopped", 30, 1)
        c, out = sh([ALL, "login", "admin"], 40, dict(os.environ, ORBITDESK_CONFIG_DIR=str(DEF), ORBITDESK_PASSWORD="live-admin-pass-10", ORBITDESK_SERVER=mine))
        note(f"{what}: signed in to an account there", (c, out[-200:]))
        sh("sc start Orbitdesk", quiet=True)
        check(answers(i), f"{what}: 0.1.2 is reachable with its password", i)
        old = config_of(service())
        for u in ("livetook1", "livetook2"):
            new_account(u)
        check(all(in_common(of_account(u), old) for u in ("livetook1", "livetook2")), f"{what}: two accounts hold a copy", [in_common(of_account(u), old) for u in ("livetook1", "livetook2")])
        new_account("liveown")
        own = pathlib.Path("C:/Users/liveown/AppData/Roaming/orbitdesk/config.json")
        own.parent.mkdir(parents=True, exist_ok=True)
        own.write_text(json.dumps(dict(uuid="of-its-own", theme="dark", last_id="111222333")), encoding="utf-8")
        whose_before = (V.SETTINGS / "config.json").read_bytes() if (V.SETTINGS / "config.json").exists() else None
        took = WORK / "took"
        shutil.rmtree(took, ignore_errors=True)
        took.mkdir()
        shutil.copy("C:/Users/livetook1/AppData/Roaming/orbitdesk/config.json", took / "config.json")
        c, _ = deployed("a scheduled task", LINES["the .msi"])
        check(c == "0" and answers(i), f"{what}: upgraded, reachable as before", (c, service()))
        text = blocks_of("SECURITY.md", "### Computers set up by SYSTEM with the 0.1.x").replace("wss://remote.example.com", mine)
        pw = re.search(r'set-password "([^"]+)"', text).group(1)
        t, bad = pasted(text, "security")
        note(f"{what}: what the window shows", t[-2500:])
        check(bad == 0, f"{what}: pasted into PowerShell 5.1, no error", bad)
        s = service()
        check(s and s["state"] == "Running" and pathlib.Path(s["dir"]) == SYS, f"{what}: the service runs again", s)
        j = until(lambda: config_of(service()).get("last_id"), 40, 1)
        now_ = config_of(service())
        check(j and not in_common(now_, old) and all(now_.get(k) for k in SECRETS), f"{what}: a new ID, key, secret, identity and password", (j != i, in_common(now_, old), [k for k in SECRETS if not now_.get(k)]))
        check(j and answers(j, pw), f"{what}: reachable with the new ID and the new password", j)
        check(not of_account("livetook1") and not of_account("livetook2"), f"{what}: the copies in other accounts are gone", [bool(of_account(u)) for u in ("livetook1", "livetook2")])
        whose_after = (V.SETTINGS / "config.json").read_bytes() if (V.SETTINGS / "config.json").exists() else None
        check(of_account("liveown").get("uuid") == "of-its-own" and whose_after == whose_before, f"{what}: other accounts' own settings are untouched", (of_account("liveown"), whose_after == whose_before))
        # A copy that somebody took, before and after the old computer is disabled.
        def as_the_old_one(n):
            p = Proc([ALL, "host"], f"took-{n}", dict({k: v for k, v in os.environ.items() if not k.startswith("ORBITDESK")}, ORBITDESK_CONFIG_DIR=str(took), ORBITDESK_TEST_NO_REBOOT="1"))
            time.sleep(10)
            r = reachable(i)
            p.kill()
            return r[0], p.text()[-500:]
        in_, log = as_the_old_one("before")
        note(f"{what}: a copy that was taken, before the old computer is disabled: reachable as the old ID", (in_, log))
        c, out = sh([ALL, "books"], 40, dict(os.environ, ORBITDESK_CONFIG_DIR=str(took)))
        check("log" in out.lower() or c != 0, f"{what}: the copy's login to the account is over", (c, out[-300:]))
        where_to, page = ad.post(f"/devices/{i}/disable", f"/devices/{i}")
        check("isabled" in page, f"{what}: the old computer disabled in the console", where_to)
        in_, log = as_the_old_one("after")
        check(not in_ and not re.search(r"online as", log.split("took")[-1]), f"{what}: then the copy can't sign in as it", (in_, log))
        check(answers(j, pw), f"{what}: and the computer itself goes on", j)
        taken_away()

    @part
    def silently_by_an_administrator():
        silently("administrator")

    @part
    def silently_by_system():
        silently("SYSTEM")

    @part
    def repaired_with_a_window():
        """The same repair with Windows Installer's own window, which asks before it restarts."""
        be(PLAIN, "me")
        as_person("mkdir %USERPROFILE%\\mine", 60)
        new_msi("SERVICE=1")
        as_person(f'start "" msiexec /fa {product()} /qb')
        for n in range(4):
            time.sleep(8)
            shot(f"repair-asks-{n}")
            note(f"repaired by an ordinary account with a window, after {8 * (n + 1)} s", [x[3] for x in windows() if re.search(r"Orbitdesk|Installer", x[3])])
        sh("taskkill /F /IM msiexec.exe", quiet=True)
        be(WHO, "me")

    @part
    def watched_new():
        watched(False)

    @part
    def watched_old():
        watched(True)

    @part
    def repaired_by_an_administrator():
        """11: a plain repair with the service on."""
        be(WHO, "everyone")
        for own in (True, False):
            what = "a plain repair, the service " + ("turned on in Settings" if own else "set up by the .msi")
            new_msi("SERVICE=0" if own else "SERVICE=1")
            if own:
                as_person(f'"{ALL}" set-password {PW}', 30)
                x = settings_now()
                x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
                (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
                as_admin(f'"{ALL}" service install')
                time.sleep(8)
                i = until(lambda: settings_now().get("last_id"), 40, 1)
                note(f"{what}: the ID in the settings before, and now", (x.get("last_id"), i))
            else:
                i = set_up_as_deployed()
            before = service()
            r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3)
            check(r, f"{what}: it answers before (the check itself works)", before)
            c = subprocess.run(f"msiexec /fa {product()} /qn /norestart", shell=False, timeout=300).returncode
            time.sleep(8)
            s = service()
            check(c == 0 and s and s["state"] == "Running" and s["dir"] == before["dir"] and from_(s, PF), f"{what}: the service is there with its settings", (c, before, s))
            r = until(lambda: (lambda x: x if x[0] else None)(reachable(i)), 45, 3)
            check(r and config_of(s).get("last_id") == i, f"{what}: the same ID and password", r or reachable(i)[1])
            removed(what)
        be(WHO, "me")

    @part
    def upgraded_with_its_window():
        """13: not silently."""
        be(WHO, "everyone")
        uac(0)
        what = "the released .msi with a service turned on in Settings, upgraded with its window"
        have_msi("SERVICE=0")
        as_person(f'"{ALL}" set-password {PW}', 30)
        x = settings_now()
        x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
        (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
        if turned_on_in_012(what):
            i = until(lambda: settings_now().get("last_id"), 40, 1)
            upgraded(what, i, service(), window=True)
        removed(what)
        be(WHO, "me")

    @part
    def new_over_new():
        """14: this version's .msi over this version's .msi with a lower number."""
        be(WHO, "everyone")
        for own in (True, False):
            what = "the new .msi over the new one, the service " + ("turned on in Settings" if own else "set up by the .msi")
            V.clean()
            SYS.mkdir(parents=True, exist_ok=True)
            (SYS / "config.json").write_text(json.dumps(dict(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)), encoding="utf-8")
            c = msi("new-before.msi", "SERVICE=0" if own else "SERVICE=1")
            check(c == 0 and version(ALL) == NOW, f"{what}: the first is installed", (c, version(ALL), service()))
            if own:
                as_person(f'"{ALL}" set-password {PW}', 30)
                x = settings_now()
                x.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False)
                (V.SETTINGS / "config.json").write_text(json.dumps(x), encoding="utf-8")
                as_admin(f'"{ALL}" service install')
                i = until(lambda: settings_now().get("last_id"), 40, 1)
            else:
                i = set_up_as_deployed()
            upgraded(what, i, service(), *(["SERVICE=0"] if own else []))
            removed(what)
        be(WHO, "me")

    @part
    def told_whose_settings():
        """12: an administrator's first installation that is told what the service was."""
        there = pathlib.Path("C:/Temp/mine")
        there.mkdir(parents=True, exist_ok=True)
        new_msi('SERVICEWAS="x --config-dir C:\\Temp\\mine"')
        q = sh("sc qc Orbitdesk", quiet=True)[1]
        s = service()
        check("temp" not in q.lower() and s and s["state"] == "Running", "a first installation told of a settings folder in SERVICEWAS: the service doesn't name it", (s, q[-500:]))
        removed("that one")

    @part
    def msi_without_a_service():
        what = "the .msi without a service, upgraded with SERVICE=0"
        have_msi("SERVICE=0")
        c = msi("new.msi", "SERVICE=0")
        check(c == 0 and version(ALL) == NEXT and not service(), f"{what}: still none", (c, version(ALL), service()))
        removed(what)


@part
def the_end():
    V.clean()
    U.end()


if __name__ == "__main__":
    # "+part": of the parts that try something only these, on a machine of their own.
    want = [a[1:] for a in sys.argv[1:] if a.startswith("+")]
    if want:
        always = ("fetch", "begin", "whose", "ready", "the_end")
        sys.argv = [sys.argv[0]] + [f"-{f.__name__}" for f in PARTS if f.__name__ not in (*always, *want)]
    main()
