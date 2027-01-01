"""Row 31: signing in through the browser, with a made-up provider on this machine."""
import http.cookiejar, urllib.parse, urllib.request
from live import *
import x11
from x11 import *
from openid import Provider

packages(*BASE)
H = {}


def console():
    """The admin at the console: adds the provider."""
    b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    base = f"http://{SERVER}"
    csrf = lambda t: re.search(r'name="csrf" value="([^"]+)"', t).group(1)
    get = lambda p: b.open(base + p).read().decode()
    post = lambda p, **f: b.open(base + p, urllib.parse.urlencode(f).encode()).read().decode()
    post("/login", csrf=csrf(get("/login")), username="admin", password="live-admin-pass-9")
    p = "/account/password"
    post(p, csrf=csrf(get(p)), current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")
    H["get"], H["post"], H["csrf"] = get, post, csrf


def add_provider(**more):
    p = "/settings/sso/new?kind=oidc"
    f = dict(slug="live", name="Live check", enabled="1", issuer=H["idp"].base, client_id="orbitdesk-live", client_secret="made-up", auto_create="1")
    f.update(more)
    t = H["post"](p, csrf=H["csrf"](H["get"](p)), **f)
    return re.sub(r"\s+", " ", re.sub(r"<(style|script).*?</\1>|<[^>]+>", " ", t, flags=re.S))


def browser(how, mode="accept"):
    (WORK / "how").write_text(how)
    H["idp"].mode = mode
    (WORK / "browser.log").write_text("")
    return f"/usr/bin/python3 {ROOT}/tools/live/browser.py {WORK}/browser.log {WORK}/how"


def seen():
    return (WORK / "browser.log").read_text()


@part
def begin():
    check(install_app(), "installed")
    H["idp"] = Provider(WORK)
    server()
    console()
    t = add_provider()
    check("Provider added" in t or "Live check" in t, "the admin adds the provider, its settings are read", t[:300])
    quiet_config("cli")
    c, out = cli("cli", "login", "--sso")
    check("live" in out and "Live check" in out, "the app lists the server's providers", out)
    c, out = cli("cli", "login", "--sso", "nope")
    check(c != 0 and "no provider called nope" in out, "a provider that isn't there is refused", out)


WHO = ["cli", 0]


def fresh():
    """Another device: the server takes ten sign-ins in ten minutes from each."""
    WHO[1] += 1
    WHO[0] = f"cli{WHO[1]}"
    quiet_config(WHO[0])


def sign_in(how, mode="accept", t=40):
    return cli(WHO[0], "login", "--sso", "live", t=t, ORBITDESK_BROWSER=browser(how, mode))


def signed_in():
    return cli(WHO[0], "whoami", quiet=True)[1].strip()


@part
def accept():
    c, out = sign_in("go")
    say(seen())
    check(c == 0 and "logged in as testperson" in out, "let in: signed in as the provider's person", out[-300:])
    code = re.search(r"shows this code: (\S+)", out)
    check(code and code.group(1) in seen(), "the page shows the same code as the app", code and code.group(1))
    check("testperson" in signed_in(), "and stays so in the next start", signed_in())
    c, out = cli("cli", "logout")
    check(c == 0 and "testperson" not in signed_in(), "signed out", signed_in())


@part
def not_let_in():
    for how, mode, want, what in (
        ("refuse", "accept", "didn't let you sign in", "refused at the provider"),
        ("cancel", "accept", "Cancelled in the browser", "cancelled on the server's page"),
        ("go", "wrong-nonce", "didn't work", "an answer meant for another sign-in (nonce)"),
        ("go", "wrong-key", "didn't work", "an answer signed by someone else"),
        ("go", "no-code", "no code", "no code in the answer"),
        ("go", "error", "said", "an error at the provider"),
        ("other", "accept", "another browser", "finished in another browser"),
    ):
        t0 = time.time()
        c, out = sign_in(how, mode)
        check(c not in (0, None) and want in out, f"{what}: not signed in, and the app says why", f"{round(time.time() - t0)} s: {out.strip().splitlines()[-1] if out.strip() else ''} | page: {seen().strip().splitlines()[-1][:250] if seen().strip() else ''}")
        check("testperson" not in signed_in(), f"{what}: still signed out")


@part
def wrong_state():
    """The answer has a state the server never gave: the browser says so, the app goes on waiting and can be stopped."""
    fresh()
    t0 = time.time()
    c, out = sign_in("go", "wrong-state", t=25)
    check("testperson" not in signed_in(), "a wrong state signs nobody in")
    note("wrong state", f"app after {round(time.time() - t0)} s: {out.strip()[-200:]} | page: {seen()[-350:]}")
    for how, what in (("close", "the page closed at once"), ("close-later", "closed halfway, at the provider")):
        t0 = time.time()
        c, out = sign_in(how, t=15)
        check(c is None, f"{what}: the app still waits after 15 s (up to its 5 minutes)", out[-200:])
    c, out = sign_in("go")
    check(c == 0, "and a new try works right after", out[-200:])
    cli(WHO[0], "logout")
    for _ in range(12):
        c, out = sign_in("cancel")
        if "Too many" in out:
            break
    note("one device asking again and again", out.strip()[-200:])
    fresh()


@part
def waits_five_minutes():
    """Left alone, the wait ends by itself with words."""
    t0 = time.time()
    c, out = sign_in("close", t=340)
    check(c not in (0, None), "left alone it ends by itself", f"{round(time.time() - t0)} s: {out.strip()[-200:]}")


# The button of the server's page, in a browser window of this size and place: white on violet, which the reader of words misses.
CONTINUE = (1222, 775)


@part
def in_the_window():
    """In the program's window, with a real browser."""
    d = xvfb(61, "1700x1000")
    chrome = f"/usr/bin/google-chrome --no-first-run --no-default-browser-check --disable-gpu --user-data-dir={WORK}/chrome --window-size=900,800 --window-position=780,60"
    quiet_config("win")
    w = Win("win", d, ORBITDESK_BROWSER=chrome)
    H["w"] = w
    w.click(36, w.geo()[3] - 41, wait=2)
    w.shot("sso-account")
    w.click_text("with Live check", wait=6)
    f = w.shot("sso-browser")
    code = None
    for x in words(f):
        if re.fullmatch(r"\d{3}-?\d{3}|[A-Z0-9]{3,4}-[A-Z0-9]{3,4}", x[0]):
            code = x[0]
    note("code on the screen", code)
    until(lambda: where(w.shot("look"), "The app shows this code"), 15)
    w.shot("sso-page")
    w.at(*CONTINUE, wait=4)
    w.shot("sso-provider")
    w.click_text("Let in", wait=5, must=False, t=2) or w.at(873, 340, wait=5)
    w.shot("sso-done")
    w.front()
    check(w.sees("testperson", 8), "signed in through a real browser; the window says as whom", text_of(w.shot("sso-signed-in"))[:300])
    w.click_text("Log out", must=False) or w.click_text("Sign out", must=False)
    time.sleep(2)
    w.shot("sso-signed-out")
    check("testperson" not in signed_in_of("win"), "signed out in the window", signed_in_of("win"))


def signed_in_of(n):
    return str({k: v for k, v in config(n).items() if k in ("account", "login_user", "user")})


@part
def window_refused_and_cancelled():
    w = H["w"]
    H["idp"].mode = "accept"
    w.click_text("with Live check", wait=4)
    until(lambda: where(w.shot("look"), "The app shows this code"), 15)
    w.at(*CONTINUE, wait=4)
    w.click_text("Refuse", wait=5)
    w.shot("sso-refused-page")
    w.front()
    check(w.sees("didn't let you sign in", 8) or w.sees("let you sign in", 2), "refused: the window says so", text_of(w.shot("sso-refused"))[:400])
    w.click_text("with Live check", wait=5)
    w.front()
    w.click_text("Cancel", wait=2)
    w.shot("sso-cancelled")
    check(not w.sees("Continue in your browser", 1), "Cancel in the window goes back")


@part
def provider_gone():
    """The provider's own server is away."""
    fresh()
    H["idp"].srv.shutdown()
    H["idp"].srv.server_close()
    c, out = sign_in("go")
    say(seen())
    check(c != 0 and "testperson" not in signed_in(), "the provider is away: not signed in", f"{out[-250:]} | {seen()[-300:]}")


if __name__ == "__main__":
    main()
