"""The app in another language than Windows' own (P44): which words Home's boxes have at each start, in the released 0.2.0 and in this version, in turns on the same machine; the language chosen in Settings while it runs; and this version's other boxes, in Vietnamese."""
import base64, collections, email, hashlib, hmac, http.cookiejar, socket, sqlite3, struct, threading, urllib.parse, urllib.request
import live
from win32 import *
from PIL import Image, ImageDraw

H = {}
LOCALES = ROOT / "crates" / "orbitdesk" / "locales"
T = {l: json.loads((LOCALES / f"{l}.json").read_text(encoding="utf-8")) for l in ("en", "vi", "de")}
OWN = {"en": "English", "vi": "Tiếng Việt", "de": "Deutsch"}
BOXES = (("remote-id", "home.enterRemoteId"), ("search", "home.list.search"))
STARTS = int(os.environ.get("LIVE_STARTS") or 10)
PUBLIC = "the public 0.2.0"
BEFORE = "the code before, built here"
NOW = "969cb0a, built here"


# --- what the window says, to a screen reader and to the eye ---
def tree(pid):
    """Every element of the program's windows, as Windows' accessibility tells it."""
    hs = [str(w[0]) for w in windows(pid) if w[2].startswith("Nsh") and w[4][2] > 0]
    f = WORK / "ui.json"
    f.unlink(missing_ok=True)
    if not hs:
        return []
    c, o = sh(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(ROOT / "tools/live/ui.ps1"), "-Windows", ",".join(hs), "-Out", str(f)], 60, quiet=True)
    if not f.exists():
        say("nothing told:", c, o[-600:])
        return []
    return json.loads(f.read_text(encoding="utf-8"))


def seen(e):
    return e["at"][2] > 1 and e["at"][3] > 1 and not e["off"]


def find(w, name=None, id=None, kinds=None, without=("Text",), rail=None, t=10, nth=0, must=True):
    """An element by its name or id, once it is in sight. `rail`: in the column at the left, or not there."""
    end = time.time() + t
    while True:
        es = tree(w.p.pid)
        hits = [e for e in es if seen(e) and (name is None or e["name"] == name) and (id is None or e["id"] == id) and (kinds is None or e["kind"] in kinds) and e["kind"] not in without]
        if rail is not None:
            hits = [e for e in hits if (e["at"][0] - w.origin()[0] < 74) == rail]
        if len(hits) > nth:
            return hits[nth]
        if time.time() > end:
            break
        time.sleep(0.3)
    if must:
        shot(f"no-{id or 'name'}")
        (OUT / "no-such-element.json").write_text(json.dumps(es, ensure_ascii=False, indent=0), encoding="utf-8")
        raise RuntimeError(f"nothing in sight is called {name or id!r}; there is: {[(e['kind'], e['name'], e['id']) for e in es if seen(e) and (e['name'] or e['id'])][:70]}")
    return None


def press(e, wait=0.8, right=False):
    x, y, a, b = e["at"]
    click_at(x + a // 2, y + b // 2, wait, right)


def foreign(es, lang):
    """Names that are another language's words and not this one's."""
    def like(s):
        return re.compile("^" + re.sub(r"%\\?\{\w+\\?\}", ".+", re.escape(s)) + "$")
    mine = {v for v in T[lang].values()}
    others = {}
    for l in T:
        if l != lang:
            for key, v in T[l].items():
                if v not in mine and len(re.sub(r"%\{\w+\}", "", v).strip()) > 3:
                    others.setdefault(v, (l, key))
    # Windows' own folders are called as Windows calls them.
    for p in pathlib.Path.home().iterdir():
        others.pop(p.name, None)
    plain = {v: k_ for v, k_ in others.items() if "%{" not in v}
    filled = [(like(v), k_) for v, k_ in others.items() if "%{" in v]
    own = [like(v) for v in mine if "%{" in v and len(re.sub(r"%\{\w+\}", "", v).strip()) > 3]
    out = []
    for n in sorted({e["name"] for e in es if e["name"]}):
        if n in mine or n in OWN.values() or any(r.match(n) for r in own):
            continue
        if n in plain:
            out.append((n, *plain[n]))
        else:
            out += [(n, *k_) for r, k_ in filled if r.match(n)][:1]
    return out


def read_line(im):
    """One line of words in a small picture."""
    f = WORK / "line.png"
    im = im.convert("L")
    im.resize((im.width * 3, im.height * 3), Image.LANCZOS).save(f)
    return subprocess.run(["tesseract", str(f), "-", "--psm", "7"], capture_output=True, timeout=60).stdout.decode("utf-8", "replace").strip()


def language(line):
    """Which language the words in a picture are in. Tesseract has no Vietnamese here, so its letters come without most signs."""
    s = line.lower()
    for l, r in (("de", r"eingeben|suchen|benutzer"), ("en", r"enter|remote|search|name or|user"), ("vi", r"nh.{1,3}p\s*id|t.{1,2}m\s*id|ho.{1,2}c|t.{1,3}\sxa")):
        if re.search(r, s):
            return l
    return f"? {line!r}"


def inside(im, origin, at):
    x, y, a, b = at[0] - origin[0] + 5, at[1] - origin[1] + 5, at[2] - 10, at[3] - 10
    return im.crop((x, y, x + a, y + b))


def grab(w):
    from PIL import ImageGrab
    x, y = w.origin()
    a, b = w.size()
    return ImageGrab.grab((x, y, x + a, y + b), all_screens=True).convert("RGB")


def opened(name):
    """The program as a person starts it; back as soon as its window is there."""
    w = Win.__new__(Win)
    w.name, w.p = name, Proc([live.app()], name, env_of(name))
    w.h = until(lambda: next((x[0] for x in windows(w.p.pid) if x[2] == "NshWindow" and x[3] == "Orbitdesk"), None), 30, 0.02)
    if not w.h:
        raise RuntimeError("no window: " + w.p.text()[-600:])
    return w


def page(w, lang, what, name):
    """A page's picture, and that nothing on it is in another language."""
    f = OUT / f"{name}.png"
    grab(w).save(f)
    es = tree(w.p.pid)
    bad = foreign(es, lang)
    check(es and not bad, f"{what}: nothing in another language, as a screen reader hears it", bad or f"{sum(1 for e in es if e['name'])} names")
    return es


def box_says(w, id, key, lang, what):
    """A box's name, and its picture kept for me to look at."""
    e = find(w, id=id)
    H.setdefault("boxes", []).append((f"{id}", inside(grab(w), w.origin(), e["at"])))
    check(e["name"] == T[lang][key], f"{what}: the box {id} is called {T[lang][key]!r}", (e["kind"], e["name"], e["value"]))
    return e


def sheet(rows, name, width=700):
    """Small pictures under each other, each with what it is."""
    h = max(r.height for _, ims in rows for r in ims) + 6
    im = Image.new("RGB", (width, h * len(rows)), "white")
    d = ImageDraw.Draw(im)
    for i, (words_, ims) in enumerate(rows):
        d.text((4, i * h + h // 3), words_, fill="black")
        x = 110
        for s in ims:
            im.paste(s, (x, i * h + 3))
            x += s.width + 8
    im.save(OUT / f"{name}.png")


# --- the parts ---
@part
def begin():
    """Three programs: the released one, the code before the change and this one, both built here the same way."""
    set_resolution(1920, 1080)
    tesseract()
    d = WORK / "public"
    d.mkdir()
    base = "https://github.com/FablePeak/orbitdesk/releases/download/v0.2.0/"
    z = d / "orbitdesk-0.2.0-windows-x86_64.zip"
    urllib.request.urlretrieve(base + z.name, z)
    sums = urllib.request.urlopen(base + "SHA256SUMS.txt").read().decode()
    check(hashlib.sha256(z.read_bytes()).hexdigest() in sums, "the public .zip is the one in SHA256SUMS.txt")
    shutil.unpack_archive(z, d / "it")
    H["progs"] = {PUBLIC: next((d / "it").rglob("orbitdesk.exe")), BEFORE: ROOT / "before" / "orbitdesk.exe", NOW: pathlib.Path(find_program())}
    note("the programs", {n: (p.stat().st_size, hashlib.sha256(p.read_bytes()).hexdigest()[:12]) for n, p in H["progs"].items()})
    note("Windows' languages", ps("\"$((Get-UICulture).Name), format $((Get-Culture).Name), list $((Get-WinUserLanguageList).LanguageTag -join ' '), system $((Get-WinSystemLocale).Name)\"", quiet=True)[1].strip())
    server()


def find_program():
    return live.find("orbitdesk.exe")


@part
def starts():
    """Each program started again and again in turns, Vietnamese chosen: a picture soon after the window came, one some seconds later, then what a screen reader hears."""
    tally = {n: {k_: collections.Counter() for k_ in ("soon", "later", "heard")} for n in H["progs"]}
    rows = {n: [] for n in H["progs"]}
    names = list(H["progs"])
    for i in range(STARTS):
        for n in names[i % 3:] + names[:i % 3]:
            live.APP = str(H["progs"][n])
            c = f"start-{names.index(n)}"
            if not (WORK / c).exists():
                quiet_config(c, language="vi")
            w = opened(c)
            try:
                w.front()
                frames = []
                if i < 2:
                    end = time.time() + 2.5
                    while time.time() < end:
                        frames.append((time.time(), grab(w)))
                else:
                    time.sleep(1.2)
                soon = grab(w)
                time.sleep(3)
                later = grab(w)
                o = w.origin()
                es = tree(w.p.pid)
                if i == 0:
                    later.save(OUT / f"start-{names.index(n)}.png")
                    (OUT / f"tree-{names.index(n)}.json").write_text(json.dumps(es, ensure_ascii=False, indent=0), encoding="utf-8")
                crops = []
                for id, key in BOXES:
                    e = next((e for e in es if e["id"] == id and seen(e)), None)
                    if not e:
                        tally[n]["heard"][f"no {id}"] += 1
                        continue
                    heard = next((l for l in T if T[l][key] == e["name"]), f"? {e['name']!r}")
                    tally[n]["heard"][f"{id} {heard}"] += 1
                    a, b = inside(soon, o, e["at"]), inside(later, o, e["at"])
                    tally[n]["soon"][f"{id} {language(read_line(a))}"] += 1
                    tally[n]["later"][f"{id} {language(read_line(b))}"] += 1
                    crops += [a, b]
                    # Every look that differs from the one before, in the first seconds.
                    last, kept = None, []
                    for t, im in frames:
                        s = inside(im, o, e["at"])
                        if s.tobytes() != last:
                            last = s.tobytes()
                            kept.append((f"+{t - frames[0][0]:.2f} s", [s]))
                    if kept:
                        note(f"{n}, start {i + 1}, {id}: looks in the first 2.5 s", (len(frames), [(t, language(read_line(s[0]))) for t, s in kept[:14]]))
                        sheet(kept[:40], f"first-{names.index(n)}-{i}-{id}", 420)
                rows[n].append((f"start {i + 1}", crops))
            finally:
                w.p.kill()
            time.sleep(0.4)
    for n in names:
        sheet(rows[n], f"starts-{names.index(n)}", 1400)
        note(f"{n}: {STARTS} starts", {k_: dict(v) for k_, v in tally[n].items()})
    count = lambda n, k_, l: sum(v for x, v in tally[n][k_].items() if x.endswith(f" {l}"))
    for n in (PUBLIC, BEFORE):
        check(count(n, "later", "en") > 0, f"{n}: the boxes are in English here (or the new one's pass would say nothing)", f"{count(n, 'later', 'en')} of {2 * STARTS} boxes, soon {count(n, 'soon', 'en')}, heard {count(n, 'heard', 'en')}")
    for k_ in ("soon", "later", "heard"):
        check(count(NOW, k_, "vi") == 2 * STARTS, f"{NOW}: both boxes in Vietnamese at every start, {k_}", dict(tally[NOW][k_]))


def rail(w, lang, key):
    press(find(w, name=T[lang][key], rail=True), 1.2)


def choose(w, lang, to):
    """Another language in Settings, as a person picks it."""
    rail(w, lang, "rail.settings")
    press(find(w, name=T[lang]["settings.general.language"]), 1)
    for i in range(14):
        e = find(w, name=OWN[to], kinds=("ListItem", "MenuItem", "RadioButton", "DataItem"), t=1, must=False)
        if e:
            break
        if i == 0:
            shot("languages-listed")
        es = [x for x in tree(w.p.pid) if x["kind"] == "ListItem" and seen(x)]
        if es:
            x, y, a, b = es[len(es) // 2]["at"]
            u.SetCursorPos(x + a // 2, y + b // 2)
        m = IN(type=0)
        m.mi = MI(0, 0, (-120 if i < 7 else 120) & 0xFFFFFFFF, 0x800, 0, 0)
        send(m)
        time.sleep(0.5)
    if not e:
        find(w, name=OWN[to], kinds=("ListItem",), t=1)
    press(e, 1.2)


def home_in(w, lang, what, name):
    rail(w, lang, "rail.home")
    es = tree(w.p.pid)
    im = grab(w)
    im.save(OUT / f"{name}.png")
    got = []
    for id, key in BOXES:
        e = next((e for e in es if e["id"] == id), None)
        got.append((id, e and e["name"], e and language(read_line(inside(im, w.origin(), e["at"])))))
    return all(x[1] == T[lang][key] and x[2] == lang for x, (_, key) in zip(got, BOXES)), got, foreign(es, lang)


@part
def switched():
    """Vietnamese, then German, English and Vietnamese again, chosen in Settings while it runs; Home looked at after each."""
    for n, tag in ((NOW, "now"), (PUBLIC, "public")):
        live.APP = str(H["progs"][n])
        quiet_config(f"switch-{tag}", language="vi")
        w = Win(f"switch-{tag}", x=40, y=40)
        at = "vi"
        for i, to in enumerate(("de", "en", "vi")):
            choose(w, at, to)
            grab(w).save(OUT / f"switch-{tag}-{i}-settings-{to}.png")
            ok, got, bad = home_in(w, to, n, f"switch-{tag}-{i}-home-{to}")
            if n == NOW:
                check(ok, f"{n}: {OWN[at]} to {OWN[to]} in Settings: Home's boxes follow, seen and heard", got)
                check(not bad, f"{n}: nothing else on Home stays in another language", bad)
            else:
                note(f"{n}: {OWN[at]} to {OWN[to]}: Home's boxes", (got, "left in another language", bad))
            at = to
        w.p.kill()


# --- the other boxes, in this version ---
class Mail:
    """Takes the server's letters on this machine and keeps them."""

    def __init__(self):
        self.got = []
        self.s = socket.create_server(("127.0.0.1", 0))
        self.port = self.s.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            c, _ = self.s.accept()
            threading.Thread(target=self.one, args=(c,), daemon=True).start()

    def one(self, c):
        f = c.makefile("rwb")
        say_ = lambda t: (f.write(t.encode() + b"\r\n"), f.flush())
        say_("220 live")
        while True:
            l = f.readline()
            if not l:
                return
            v = l[:4].upper()
            if v == b"DATA":
                say_("354 go on")
                t = b""
                while not t.endswith(b"\r\n.\r\n"):
                    t += f.readline()
                self.got.append(t.decode("utf-8", "replace"))
                say_("250 kept")
            elif v == b"QUIT":
                say_("221 bye")
                return
            else:
                say_("250 ok")


def offer_mail():
    """The server offers signing in by email: its letters come here."""
    H["mail"] = Mail()
    b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    base = f"http://{SERVER}"
    csrf = lambda t: re.search(r'name="csrf" value="([^"]+)"', t).group(1)
    get = lambda p: b.open(base + p).read().decode()
    post = lambda p, **f: b.open(base + p, urllib.parse.urlencode(f).encode()).read().decode()
    post("/login", csrf=csrf(get("/login")), username="admin", password="live-admin-pass-9")
    p = "/account/password"
    post(p, csrf=csrf(get(p)), current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")
    p = "/settings/email"
    t = post(p, csrf=csrf(get(p)), what="smtp", enabled="1", host="127.0.0.1", port=H["mail"].port, security="none", auth="password", username="", password="", tenant_id="", client_id="", client_secret="", **{"from": "orbitdesk@example.test"})
    post(p, csrf=csrf(get(p)), what="signin", on="1", create="1", domains="")
    return "Not offered yet" not in get(p), re.sub(r"<[^>]+>", " ", t)[-200:]


def emailed(n):
    """The code in the letter after the first n."""
    l = until(lambda: len(H["mail"].got) > n and H["mail"].got[-1], 10)
    for p in email.message_from_string(l or "").walk():
        if p.get_content_type() == "text/plain":
            m = re.search(r"(?<!\d)(\d{6})(?!\d)", p.get_payload(decode=True).decode("utf-8", "replace"))
            return m and m.group(1)
    return None


@part
def sign_in():
    """The sign-in page's faces: address, password, the emailed code; and the account in Settings once signed in."""
    live.APP = str(H["progs"][NOW])
    ok = offer_mail()
    check(ok[0], "the server offers signing in by email (the check itself works)", "" if ok[0] else ok[1])
    quiet_config("B", language="vi")
    w = H["B"] = Win("B", x=700, y=40)
    rail(w, "vi", "rail.signIn")
    page(w, "vi", "sign in, the address", "signin-email")
    e = box_says(w, "email", "signin.emailAddress", "vi", "sign in")
    press(find(w, name=T["vi"]["signin.usePassword"]), 1.5)
    page(w, "vi", "sign in, the password", "signin-password")
    box_says(w, "user", "signin.userName", "vi", "sign in")
    box_says(w, "password", "settings.security.password", "vi", "sign in")
    press(find(w, name=T["vi"]["signin.byEmail"]), 1.5)
    press(find(w, id="email"), 0.4)
    type_text("tester@example.test")
    press(find(w, id="send-code"), 2.5)
    page(w, "vi", "sign in, the emailed code", "signin-code")
    es = tree(w.p.pid)
    note("who is called 'the verification code'", [(e["kind"], e["id"], e["name"]) for e in es if e["name"] == T["vi"]["signin.verificationCode"]])
    check(any(e["name"] == T["vi"]["signin.verificationCode"] for e in es), "sign in: the code's boxes are called by their Vietnamese name", [(e["kind"], e["name"], e["id"]) for e in es if e["id"] == "code" or e["kind"] == "Edit"])
    code = emailed(0)
    if not check(code, "the letter with the code came"):
        return
    type_text(code, 3)
    page(w, "vi", "signed in", "signed-in")
    rail(w, "vi", "rail.settings")
    press(find(w, name=T["vi"]["settings.account.title"], without=("Text", "Heading"), rail=False), 1.5)
    es = page(w, "vi", "Settings, the account", "settings-account")
    check(any(e["name"] == T["vi"]["settings.account.loggedInAs"] for e in es), "Settings name the account in Vietnamese", [e["name"] for e in es if e["name"] and "@" in e["name"]])


@part
def address_book():
    """Adding a computer, renaming it, its tags, and the question before it goes: the boxes of Home's dialogs."""
    w = H["B"]
    w.front()
    rail(w, "vi", "rail.home")
    press(find(w, name=T["vi"]["home.tabs.addressBook"] if "home.tabs.addressBook" in T["vi"] else T["vi"]["books.title"]), 1.2)
    press(find(w, id="book-add"), 1.2)
    page(w, "vi", "adding a computer", "book-add")
    box_says(w, "book-id", "id.idOrIp", "vi", "adding a computer")
    box_says(w, "book-name", "id.nameOptional", "vi", "adding a computer")
    if find(w, id="book-secret", t=1, must=False):
        box_says(w, "book-secret", "id.passwordOptional", "vi", "adding a computer")
    else:
        note("no box for a password: this computer's own book keeps none")
    box_says(w, "new-tag", "tags.name", "vi", "adding a computer")
    press(find(w, id="book-id"), 0.3)
    type_text("123456789")
    press(find(w, id="book-name"), 0.3)
    type_text("Máy kế toán")
    grab(w).save(OUT / "book-add-filled.png")
    press(find(w, id="book-ok"), 1.5)
    grab(w).save(OUT / "book-added.png")
    row = find(w, name="Máy kế toán", kinds=("Button",))
    check(row, "what was typed into them is in the address book", row["name"])
    for key, id, words_, title in (("peer.rename", "rename", "peer.name", "renaming"), ("peer.editTags", "new-tag", "tags.name", "its tags"), ("peer.removeFromBook", None, None, "the question before it goes")):
        press(find(w, name="Máy kế toán", kinds=("Button",)), 1, right=True)
        press(find(w, name=T["vi"][key]), 1.2)
        es = page(w, "vi", title, f"book-{key.split('.')[1]}")
        if id:
            box_says(w, id, words_, "vi", title)
        else:
            ask = [e["name"] for e in es if e["name"] and "Máy kế toán" in e["name"] or e["id"] == "confirm"]
            check(any(e["id"] == "confirm" and e["name"] == T["vi"]["peer.remove"] for e in es), "the question's button says so in Vietnamese", ask)
        keys("esc", 1)
    press(find(w, id="tags-menu"), 1)
    press(find(w, name=T["vi"]["tags.add"]), 1.2)
    page(w, "vi", "a new tag", "book-new-tag")
    box_says(w, "tag-name", "tags.name", "vi", "a new tag")
    keys("esc", 1)


@part
def sessions():
    """A session: the question for the password, the chat, the files with a new folder's name, a tunnel's boxes, the note; each used as well. Then German while they stand open."""
    w = H["B"]
    H["h"], i = host("host")
    w.front()
    rail(w, "vi", "rail.home")
    press(find(w, id="remote-id"), 0.3)
    keys("ctrl+a", 0.1)
    type_text(i)
    since = len(w.p.text())
    keys("enter", 2)
    page(w, "vi", "a session asks for the password", "session-password")
    box_says(w, "secret", "settings.security.password", "vi", "a session asks for the password")
    type_text(PW)
    keys("enter", 1)
    if not check(w.p.wait_for("connected to", 25, since), "connected with what was typed there", ""):
        return
    time.sleep(3)
    page(w, "vi", "a session", "session")
    tool = lambda key: press(find(w, name=T["vi"][key], kinds=("Button", "MenuItem", "SplitButton")), 1.2)
    tool("session.chat")
    page(w, "vi", "a session's chat", "session-chat")
    box_says(w, "chat-message", "session.typeMessage", "vi", "the chat")
    press(find(w, id="chat-message"), 0.3)
    type_text("Xin chào")
    keys("enter", 1)
    es = tree(w.p.pid)
    grab(w).save(OUT / "session-chat-sent.png")
    check(any(e["name"] == "Xin chào" for e in es), "a message typed there stands in the chat", [e["name"] for e in es if e["name"] and "Xin" in e["name"]])
    for key, name, boxes in (("toolbar.note", "session-note", (("note", "session.noteLabel"),)), ("toolbar.osPassword", "session-os-password", (("os-password", "settings.security.password"),))):
        tool("toolbar.actions")
        e = find(w, name=T["vi"][key], t=3, must=False)
        if not e:
            note(f"{key}: not in this session's menu", [x["name"] for x in tree(w.p.pid) if x["kind"] == "MenuItem"])
            keys("esc", 0.6)
            continue
        press(e, 1.2)
        page(w, "vi", key, name)
        for id, words_ in boxes:
            box_says(w, id, words_, "vi", key)
        cancel = find(w, name=T["vi"]["dialog.note.skip" if key == "toolbar.note" else "common.cancel"], t=2, must=False)
        press(cancel, 1) if cancel else keys("esc", 1)
    tool("toolbar.actions")
    press(find(w, name=T["vi"]["peer.tunneling"]), 3)
    page(w, "vi", "a tunnel", "session-tunnel")
    for id, words_ in (("tunnel-local", "tunnels.localPort"), ("tunnel-host", "tunnels.remoteHost"), ("tunnel-port", "tunnels.remotePort")):
        box_says(w, id, words_, "vi", "a tunnel")
    rail(w, "vi", "rail.home")
    press(find(w, name=T["vi"]["home.moreWays"]), 1)
    press(find(w, name=T["vi"]["peer.transferFile"]), 3)
    if find(w, id="secret", t=3, must=False):
        press(find(w, id="secret"), 0.3)
        type_text(PW)
        keys("enter", 3)
    page(w, "vi", "the files", "session-files")
    both = [e for e in tree(w.p.pid) if e["name"] == T["vi"]["files.newFolder"] and e["kind"] == "Button" and seen(e)]
    note("buttons for a new folder", [e["at"] for e in both])
    press(max(both, key=lambda e: e["at"][0]), 1.2)
    page(w, "vi", "a new folder", "session-folder")
    box_says(w, "folder-name", "files.folderName", "vi", "a new folder")
    # Something already open, and then another language.
    choose(w, "vi", "de")
    rail(w, "de", "rail.sessions")
    time.sleep(1)
    page(w, "de", "the files, German chosen while the folder's box stood open", "session-folder-de")
    e = find(w, id="folder-name", t=4, must=False)
    if e:
        box_says(w, "folder-name", "files.folderName", "de", "a new folder, now in German")
        press(e, 0.3)
        type_text("Thư mục thử")
        keys("enter", 2)
        grab(w).save(OUT / "session-folder-made.png")
        check(until(lambda: (pathlib.Path.home() / "Thư mục thử").is_dir(), 6), "the folder named there is made", str([p.name for p in pathlib.Path.home().iterdir() if p.name.startswith("Th")]))
    else:
        note("the folder's box isn't open any more after going to Settings and back")


def app_code(secret, step=0):
    """What an authenticator app shows."""
    h = hmac.new(base64.b32decode(secret), struct.pack(">Q", int(time.time()) // 30 + step), "sha1").digest()
    o = h[19] & 15
    return f"{(struct.unpack('>I', h[o:o + 4])[0] & 0x7FFFFFFF) % 1000000:06d}"


# A key made up for this run.
TOTP = base64.b32encode(os.urandom(20)).decode()


@part
def codes_of_an_app():
    """The boxes for an authenticator app's code: at a sign-in with a password, at one by email, and at a session with a computer that asks for one."""
    w = H["B"]
    w.front()
    if config("B").get("language") == "de":
        choose(w, "de", "vi")
    db = next(p for p in (WORK / "srv").iterdir() if p.is_file() and p.read_bytes()[:15] == b"SQLite format 3")
    c = sqlite3.connect(db, timeout=10)
    note("accounts that ask for an app's code from now on", c.execute("UPDATE users SET totp_secret=?, totp_last_step=0", (TOTP,)).rowcount)
    c.commit()
    c.close()
    out_ = find(w, name=T["vi"]["rail.account"], rail=True, t=3, must=False)
    if out_:
        press(out_, 1.2)
        press(find(w, id="log-out"), 2)
        keys("esc", 0.5)
    rail(w, "vi", "rail.signIn")
    press(find(w, name=T["vi"]["signin.usePassword"]), 1.5)
    press(find(w, id="user"), 0.3)
    type_text("admin")
    press(find(w, id="password"), 0.3)
    type_text("live-admin-pass-10")
    press(find(w, id="log-in"), 2)
    page(w, "vi", "sign in with a password, a code asked for", "signin-password-code")
    box_says(w, "password-code", "signin.verificationCode", "vi", "sign in with a password")
    type_text(app_code(TOTP))
    keys("enter", 2.5)
    out_ = find(w, name=T["vi"]["rail.account"], rail=True, t=5, must=False)
    if check(out_, "the code typed there signs in"):
        press(out_, 1.2)
        press(find(w, id="log-out"), 2)
    rail(w, "vi", "rail.signIn")
    n = len(H["mail"].got)
    press(find(w, id="email"), 0.4)
    keys("ctrl+a", 0.1)
    type_text("tester@example.test")
    press(find(w, id="send-code"), 2.5)
    code = emailed(n)
    if check(code, "another letter with a code"):
        type_text(code, 3)
        page(w, "vi", "sign in by email, the app's code asked for", "signin-app-code")
        box_says(w, "app-code", "signin.verificationCode", "vi", "sign in by email")


@part
def a_session_asks_for_a_code():
    w = H["B"]
    w.front()
    quiet_config("coded", two_factor=TOTP)
    _, i = host("coded")
    rail(w, "vi", "rail.home")
    press(find(w, id="remote-id"), 0.3)
    keys("ctrl+a", 0.1)
    type_text(i)
    keys("enter", 2)
    press(find(w, id="secret"), 0.3)
    type_text(PW)
    keys("enter", 3)
    page(w, "vi", "a session asks for a code", "session-code")
    box_says(w, "secret", "signin.verificationCode", "vi", "a session asks for a code")
    since = len(w.p.text())
    type_text(app_code(TOTP))
    keys("enter", 1)
    check(w.p.wait_for("connected to", 20, since), "the code typed there lets in")


@part
def end_():
    """What the boxes looked like, on one picture."""
    if H.get("boxes"):
        sheet([(n, [im]) for n, im in H["boxes"]], "boxes", 760)


if __name__ == "__main__":
    main()
