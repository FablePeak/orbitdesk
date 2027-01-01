"""Row 31 on Windows: signing in through the browser Windows opens by itself, with a made-up provider on this machine."""
import http.cookiejar, urllib.parse, urllib.request
from win32 import *

os.environ["PATH"] += r";C:\Program Files\Git\usr\bin"
from openid import Provider

H = {}


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    # No questions of a browser started for the first time.
    for b in (r"Microsoft\Edge", r"Google\Chrome"):
        for n in ("HideFirstRunExperience", "DefaultBrowserSettingEnabled"):
            sh(rf'reg add "HKLM\SOFTWARE\Policies\{b}" /v {n} /t REG_DWORD /d {1 if n[0] == "H" else 0} /f', quiet=True)
    H["idp"] = Provider(WORK)
    server()
    b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    base = f"http://{SERVER}"
    csrf = lambda t: re.search(r'name="csrf" value="([^"]+)"', t).group(1)
    get = lambda p: b.open(base + p).read().decode()
    post = lambda p, **f: b.open(base + p, urllib.parse.urlencode(f).encode()).read().decode()
    post("/login", csrf=csrf(get("/login")), username="admin", password="live-admin-pass-9")
    p = "/account/password"
    post(p, csrf=csrf(get(p)), current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")
    p = "/settings/sso/new?kind=oidc"
    t = post(p, csrf=csrf(get(p)), slug="live", name="Live check", enabled="1", issuer=H["idp"].base, client_id="orbitdesk-live", client_secret="made-up", auto_create="1")
    check("Live check" in t, "the admin adds the provider")
    sh(r'reg query "HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice" /v ProgId')


def stand_in(how, mode="accept"):
    (WORK / "how").write_text(how)
    H["idp"].mode = mode
    (WORK / "browser.log").write_text("")
    return f"{sys.executable} {ROOT}\\tools\\live\\browser.py {WORK}\\browser.log {WORK}\\how"


@part
def on_the_command_line():
    for n, (how, mode, want, what) in enumerate((("go", "accept", "logged in as testperson", "let in"), ("refuse", "accept", "didn't let you sign in", "refused at the provider"), ("cancel", "accept", "Cancelled in the browser", "cancelled on the server's page"),
                                                 ("go", "wrong-nonce", "didn't work", "an answer meant for another sign-in"), ("other", "accept", "another browser", "finished in another browser"))):
        quiet_config(f"cli{n}")
        c, out = cli(f"cli{n}", "login", "--sso", "live", t=40, ORBITDESK_BROWSER=stand_in(how, mode))
        me = cli(f"cli{n}", "whoami", quiet=True)[1]
        check((c == 0) == (n == 0) and want in out and ("testperson" in me) == (n == 0), f"{what}: the app says so", out.strip()[-250:])
    c, out = cli("cli0", "logout")
    check(c == 0 and "testperson" not in cli("cli0", "whoami", quiet=True)[1], "signed out", out)
    quiet_config("cliw")
    for how, mode, what in (("go", "wrong-state", "a wrong state"), ("close", "accept", "the page closed"), ("close-later", "accept", "closed halfway, at the provider")):
        c, out = cli("cliw", "login", "--sso", "live", t=15, ORBITDESK_BROWSER=stand_in(how, mode))
        check(c is None and "testperson" not in cli("cliw", "whoami", quiet=True)[1], f"{what}: nobody is signed in, the app goes on waiting", out.strip()[-150:])
    c, out = cli("cliw", "login", "--sso", "live", t=40, ORBITDESK_BROWSER=stand_in("go"))
    check(c == 0, "and a new try works right after", out.strip()[-150:])


def browser(t=30):
    """The window of the browser Windows opened, beside the program's."""
    w = until(lambda: next((x for x in windows() if x[2] == "Chrome_WidgetWin_1" and x[3] and x[4][2] > 400), None), t, 0.5)
    if w:
        u.SetWindowPos(w[0], W.HWND(0), 900, 20, 900, 900, 0)
        time.sleep(1)
        H["browser"] = w[0]
    return w


def to_provider():
    """On the server's page: Continue. Its button is white on violet, which the reader of words misses; Cancel is below it."""
    b = (900, 20, 1800, 920)
    p = until(lambda: where(shot("look"), "Cancel", box=b), 25, 0.5)
    shot("win-sso-page")
    if not p:
        return False
    click_at(p[0], p[1] - 48, wait=3)
    return until(lambda: where(shot("look"), "Live check provider", box=b) or where(shot("look"), "Test account only", box=b), 15, 0.5)


def press(word):
    """A small button of the provider's page."""
    b = (900, 20, 1800, 920)
    p = where(shot("look"), word, box=b)
    if not p:
        q = where(shot("look"), "Test account only", box=b)
        p = q and (q[0] - 40 + (70 if word == "Refuse" else 0), q[1] + 44)
    shot("win-sso-provider")
    if p:
        click_at(*p, wait=4)


@part
def in_the_window():
    quiet_config("win")
    H["idp"].mode = "accept"
    w = H["w"] = Win("win")
    w.click(36, w.size()[1] - 41, wait=2)
    shot("win-sso-account")
    w.click_text("with Live check", wait=4)
    if not check(browser(), "Windows opens its own browser", [x for x in windows() if x[3]]):
        return
    check(to_provider(), "the page leads to the provider", text_of(shot("look"))[:300])
    press("Let in")
    shot("win-sso-done")
    t = text_of(shot("look"), box=(900, 20, 1800, 920))
    check("You're signed in" in t.replace("’", "'") and "DOCTYPE" not in t and "viewport" not in t, "the browser shows a page that says so, and not its source", t[:200])
    w.front()
    check(w.sees("testperson", 8), "the window says as whom", w.says()[:300])
    shot("win-sso-signed-in")
    w.click_text("Log out", must=False)
    time.sleep(2)
    shot("win-sso-signed-out")
    check("testperson" not in str({k_: v for k_, v in config("win").items() if k_ in ("account", "login_user", "user")}), "signed out in the window")


@part
def refused_and_cancelled():
    w = H["w"]
    w.click_text("with Live check", wait=4)
    browser()
    to_provider()
    press("Refuse")
    shot("win-sso-refused-page")
    w.front()
    check(w.sees("let you sign in", 8), "refused: the window says so", w.says()[:300])
    shot("win-sso-refused")
    w.click_text("with Live check", wait=4)
    w.front()
    w.click_text("Cancel", wait=2)
    shot("win-sso-cancelled")
    check(not w.sees("Continue in your browser", 1), "Cancel in the window goes back")
    w.p.stop()


if __name__ == "__main__":
    main()
