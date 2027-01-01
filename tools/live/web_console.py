"""The console in a real browser: +chrome and +firefox on Linux, +safari on a Mac. Every page a person gets to by its links, as it looks; and what one does there, by clicks and keys: a user, a rule, a group, an address book, a question before a deletion, Copy, disconnecting a session, signing out, and signing in as a user who isn't an administrator. In Safari the web client too."""
import sys
MAC = sys.platform == "darwin"
import live
from live import *
if MAC:
    from mac import *
else:
    import x11
    from x11 import *
from admin import *
from webdriver import Browser

KIND, sys.argv = (sys.argv[1:] or ["+chrome"])[0].lstrip("+"), sys.argv[:1]
H = {}
if not MAC:
    live.PARTS.clear()
    packages(*BASE)


@part
def begin():
    server(ORBITDESK_WEB_DIR=str(ROOT / "web"))
    H["a"] = Admin()
    check(install_app(), "installed")
    if MAC:
        tools()
        sh("sudo safaridriver --enable", quiet=True)
        H["p"], H["id"] = host("host")
    else:
        H["d"], H["vd"] = xvfb(71, "1280x800"), xvfb(72, "1600x1320")
        H["p"], H["id"] = host("host", DISPLAY=H["d"])
    b = H["b"] = Browser(KIND, H.get("vd"))
    b.call("POST", b.s + "/window/rect", dict(x=0, y=0, width=1400, height=900))
    b.go(H["a"].base + "/")
    check("/login" in at(), "not signed in: the sign-in page", at())
    b.shot("console-login")
    if b.kind == "chrome":
        b.call("POST", b.s + "/goog/cdp/execute", dict(cmd="Emulation.setDeviceMetricsOverride", params=dict(width=375, height=800, deviceScaleFactor=2, mobile=True)))
        b.js("location.reload()")
        time.sleep(2)
        b.shot("console-375-phone-login")
        w = b.js("return [document.documentElement.scrollWidth-document.documentElement.clientWidth,innerWidth]")
        check(w[0] <= 1 and w[1] == 375, "the sign-in page at 375 points on a phone isn't wider than it", w)
        b.call("POST", b.s + "/goog/cdp/execute", dict(cmd="Emulation.clearDeviceMetricsOverride", params={}))
        b.js("location.reload()")
        time.sleep(2)
    typed_in("admin", "not-the-password")
    time.sleep(2)
    check("/login" in at() and b.js("return /wrong|incorrect|don't match|not right/i.test(document.body.innerText)"), "a wrong password: it says so", b.js("return document.body.innerText").strip()[:200])
    typed_in("admin", "live-admin-pass-10")
    check(until(lambda: at().startswith("/devices"), 10), "signed in with Return: the computers", at())
    check(until(lambda: H["id"] in re.sub(r"\s", "", b.js("return document.body.innerText")), 10), "the computer that is on is in the list", b.js("return document.body.innerText")[:300])


def typed_in(name, pw):
    """Name and password, each looked at before Return: Safari's driver loses a letter now and then."""
    b = H["b"]
    for css, t in (("input[name=username]", name), ("input[name=password]", pw)):
        for _ in range(4):
            b.js("document.querySelector(arguments[0]).value=''", css)
            b.type(css, t)
            if b.js("return document.querySelector(arguments[0]).value===arguments[1]", css, t):
                break
            note("the browser's driver lost a letter, typed again", css)
    b.type("input[name=password]", "\ue007")


at = lambda: H["b"].js("return location.pathname+location.search")
words = lambda: H["b"].js("return document.body.innerText")


@part
def every_page():
    b, a = H["b"], H["a"]
    b.go(a.base + "/devices")
    nav = b.js("return [...document.querySelectorAll('aside nav a')].map(e=>[e.getAttribute('href'),e.textContent.trim()])")
    check(len(nav) >= 12, "the rail has its places", nav)
    names = {h: n for h, n in nav}
    todo, seen, wrong, wide = [h for h, n in nav if h != "/web/"], set(), [], []
    while todo and len(seen) < 90:
        h = todo.pop(0)
        if h in seen:
            continue
        seen.add(h)
        b.go(a.base + h)
        r = b.js("""const e=document.documentElement,h=document.querySelector('h1');
          return {h:h&&h.innerText,t:document.title,over:e.scrollWidth-e.clientWidth,rail:(document.querySelector('aside.rail')||{}).offsetWidth,css:getComputedStyle(document.body).fontFamily,
          links:[...document.querySelectorAll('main a[href^="/"]')].map(e=>e.getAttribute('href')),
          cut:[...document.querySelectorAll('main button, main .btn, main h1, main h3')].filter(e=>e.offsetParent&&e.scrollWidth>e.clientWidth+2&&getComputedStyle(e).overflow!='visible').map(e=>e.innerText.trim()).slice(0,4)}""")
        if not r["h"] or not r["rail"] or r["cut"]:
            wrong.append((h, r["h"], r["rail"], r["cut"], words()[:120]))
        if r["over"] > 1:
            wide.append((h, r["over"]))
        if h in names or h.count("/") == 2 and "?" not in h:
            b.shot("console" + h.split("?")[0].replace("/", "-"))
        todo += [x for x in r["links"] if x not in seen and not re.search(r"\.csv|download|^/web/|^/static|/start", x)]
    check(len(seen) > 20 and not wrong, f"{len(seen)} pages: each has its title and its rail, no word is cut off", wrong[:6])
    note("the pages", sorted(seen))
    check(not wide, "none is wider than the window of 1400", wide)
    if b.kind != "safari":
        short()
    narrow(names, sorted(seen))
    e = [x for x in b.errors() if "favicon" not in x]
    check(not e, "the pages' own programs complain of nothing", e[:5])


def sized(width, height=800, phone=False):
    """The page's own width, in its points: Chrome takes it as it is, a Firefox window has a smallest width and is zoomed instead."""
    b = H["b"]
    if b.kind == "chrome":
        b.call("POST", b.s + "/goog/cdp/execute", dict(cmd="Emulation.setDeviceMetricsOverride", params=dict(width=width, height=height, deviceScaleFactor=2 if phone else 1, mobile=phone)))
        b.call("POST", b.s + "/goog/cdp/execute", dict(cmd="Emulation.setTouchEmulationEnabled", params=dict(enabled=phone)))
        return True
    if b.kind == "safari":
        b.call("POST", b.s + "/window/rect", dict(x=0, y=0, width=width, height=height))
        return True
    k = 2 if width < 700 else 1
    if H.get("zoom", 1) != k:
        w = on(H["vd"], "xdotool search --onlyvisible --class firefox | tail -1")[1].strip()
        on(H["vd"], f"xdotool windowactivate --sync {w}; xdotool key --delay 120 ctrl+0" + (" ctrl+plus" * 6 if k == 2 else ""))
        time.sleep(1)
        H["zoom"] = k
    b.call("POST", b.s + "/window/rect", dict(x=0, y=0, width=width * k, height=min(height * k, 1310)))
    for _ in range(4):
        # The window's frame isn't the page's.
        n, m = b.js("return [innerWidth,innerHeight]")
        if n == width and (m == height or k == 2):
            return True
        r = b.call("GET", b.s + "/window/rect")
        b.call("POST", b.s + "/window/rect", dict(x=0, y=0, width=r["width"] + (width - n) * k, height=min(r["height"] + (height - m) * k, 1310)))
        time.sleep(0.5)
    return b.js("return innerWidth") == width


REACH = """const out=[];for(const q of ['nav a[href="/settings"]','nav a[href="/account"]','form[action="/logout"] button']){const e=document.querySelector(q);if(!e){out.push([q,'not there']);continue}
e.scrollIntoView({block:'nearest',inline:'nearest'});const r=e.getBoundingClientRect(),h=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);if(!h||!e.contains(h))out.push([q,Math.round(r.left),Math.round(r.top),innerWidth,innerHeight])}return out"""


OUT_BUTTON = 'form[action="/logout"] button'
SEEN = """const e=document.querySelector(arguments[0]),r=e.getBoundingClientRect(),h=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);
return [!!h&&e.contains(h)&&r.top>=0&&r.bottom<=innerHeight,Math.round(r.top),Math.round(r.bottom),innerHeight,Math.round(scrollY),document.activeElement===e]"""


def short():
    """The rail in a window that is wide but low: every place and Log out by the wheel over it, and by Tab."""
    b, a = H["b"], H["a"]
    for height in (800, 600, 1100):
        what = f"at 1280x{height}"
        ok = sized(1280, height)
        b.go(a.base + "/settings")
        size = b.js("return [innerWidth,innerHeight]")
        check(ok and size == [1280, height], f"{what} (the check itself works)", size)
        r = b.js("const r=document.querySelector('.rail'),d=document.documentElement;return [r.scrollHeight-r.clientHeight,r.offsetWidth,r.offsetWidth-r.clientWidth,d.scrollWidth-d.clientWidth,Math.round(document.querySelector('.rail .dest').getBoundingClientRect().width),d.scrollHeight]")
        note(f"{what}: the rail: more than fits, its width, its bar; the page: wider by, a place's width, its height", r)
        b.shot(f"console-1280x{height}")
        first = b.js(SEEN, OUT_BUTTON)
        note(f"{what}: Log out is in sight at once", first)
        if height == 1100:
            check(first[0] and r[0] <= 0 and r[2] == 0, f"{what}: everything fits, and the rail has no bar", (first, r))
            continue
        check(r[3] <= 1 and r[1] == 88, f"{what}: the rail is as wide as before and the page no wider than the window", r)
        # Firefox glides for a moment.
        b.call("POST", b.s + "/actions", dict(actions=[dict(type="wheel", id="w", actions=[dict(type="scroll", duration=0, origin="viewport", x=40, y=300, deltaX=0, deltaY=1500)])]))
        time.sleep(1.5)
        r = b.js(SEEN, OUT_BUTTON)
        b.shot(f"console-1280x{height}-wheel")
        check(r[0], f"{what}: the wheel over the rail brings Log out into sight", r)
        b.go(a.base + "/settings")
        b.js("document.activeElement.blur();window.focus()")
        n = 0
        lost = []
        while n < 40 and not b.js(SEEN, OUT_BUTTON)[5]:
            b.keys("\ue004")
            n += 1
            # Firefox glides there.
            time.sleep(0.35)
            v = b.js("const e=document.activeElement;if(!e||!e.closest('.rail'))return null;const r=e.getBoundingClientRect();return [(e.title||e.textContent).trim(),r.top>=-1&&r.bottom<=innerHeight+1]")
            if v and not v[1]:
                lost.append(v[0])
        r = b.js(SEEN, OUT_BUTTON)
        b.shot(f"console-1280x{height}-tab")
        check(r[5] and r[0], f"{what}: Tab comes to Log out, and it is in sight", (n, r))
        check(not lost, f"{what}: each place Tab comes to is in sight", lost)


def narrow(names, pages):
    """Every page at the widths of a phone, half a small screen, just below where the layout changes, and a small laptop."""
    b, a = H["b"], H["a"]
    # A phone is Chrome's: a finger there, a mouse in the others.
    for width, phone in ((375, True), (375, False), (600, False), (719, False), (1280, False)):
        if phone and b.kind != "chrome" or b.kind == "safari" and not 600 <= width < 1000:
            continue
        ok = sized(width, 800, phone)
        wide, out, lost, far, got = [], [], [], [], set()
        for h in [x for x in pages if x != "/web/"]:
            b.go(a.base + h)
            w = b.js("""const d=document.documentElement, n=innerWidth;
              const held=e=>{for(let p=e.parentElement;p&&p!==d;p=p.parentElement){const o=getComputedStyle(p).overflowX;if(o=='auto'||o=='scroll'||o=='hidden')return true}return false};
              const c=document.querySelector('.rail .dest.on'), r=c&&c.getBoundingClientRect();
              return [d.scrollWidth-d.clientWidth, n, [...document.querySelectorAll('button,a,input,select,textarea,h1,h2,h3,p,td')].filter(e=>e.offsetParent&&e.getBoundingClientRect().right>n+1&&!held(e)).map(e=>(e.innerText||e.name||e.tagName).trim().slice(0,30)).slice(0,4),
              !r||r.left>=-1&&r.right<=n+1&&r.top>=-1&&r.bottom<=innerHeight+1]""")
            got.add(w[1])
            if w[0] > 1:
                wide.append((h, w[0], w[1]))
            if w[2]:
                out.append((h, w[2]))
            if not w[3]:
                lost.append(h)
            if h in names:
                b.shot(f"console-{width}{'-phone' if phone else ''}{h.split('?')[0].replace('/', '-')}")
                r = b.js(REACH)
                if r:
                    far.append((h, r))
        what = f"at {width} points{' on a phone' if phone else ''}"
        check(ok and got == {width}, f"{what} (the check itself works)", sorted(got))
        check(not wide, f"{what} no page is wider than the window", wide)
        check(not out, f"{what} nothing sticks out at the right", out[:8])
        check(not lost, f"{what} the current place is in sight", lost[:12])
        check(not far, f"{what} Settings, Account and Log out can be reached", far[:4])
    if b.kind == "chrome":
        b.call("POST", b.s + "/goog/cdp/execute", dict(cmd="Emulation.clearDeviceMetricsOverride", params={}))
        b.call("POST", b.s + "/goog/cdp/execute", dict(cmd="Emulation.setTouchEmulationEnabled", params=dict(enabled=False)))
    elif b.kind == "firefox":
        sized(1280)
        on(H["vd"], "xdotool key ctrl+0")
    b.call("POST", b.s + "/window/rect", dict(x=0, y=0, width=1400, height=900))


def fill(form, **f):
    """A form filled in and sent with its own button, as a person does it."""
    b = H["b"]
    for k, v in f.items():
        b.type(f'{form} [name="{k}"]', v)
    b.click(f"{form} button[type=submit]")
    time.sleep(1.2)


@part
def done_there():
    b, a = H["b"], H["a"]
    b.click('aside a[href="/users"]')
    until(lambda: at().startswith("/users"), 8)
    fill('form[action="/users"]', username="newcomer", password="First-pass-123")
    check("newcomer" in words(), "a user is added and is in the list", words()[:300])
    b.click('aside a[href="/strategies"]')
    until(lambda: at().startswith("/strategies"), 8)
    fill('form[action="/strategies"]', name="From a browser")
    check(re.search(r"/strategies/\d+", at()), "a strategy is added and opens", at())
    sel = b.js("const s=[...document.querySelectorAll('main form select')].find(e=>e.name&&e.options.length>1&&e.offsetParent);return s&&[s.name,[...s.options].map(o=>o.value),s.value]")
    page = at().split("?")[0]
    if check(sel, "it has its options", words()[:200]):
        want = next(v for v in sel[1] if v != sel[2])
        b.click(f'select[name="{sel[0]}"] option[value="{want}"]')
        b.js("document.querySelector(arguments[0]).form.querySelector('button[type=submit]').scrollIntoView()", f'select[name="{sel[0]}"]')
        b.js("document.querySelectorAll('[data-live]').forEach(e=>e.removeAttribute('data-live'));document.querySelector(arguments[0]).form.querySelector('button[type=submit]').setAttribute('data-live','')", f'select[name="{sel[0]}"]')
        b.click("[data-live]")
        time.sleep(1.2)
        b.go(a.base + page)
        check(b.js("return document.querySelector(arguments[0]).value", f'select[name="{sel[0]}"]') == want, "an option is changed, saved, and is so when the page is opened again", (sel[0], want))
    b.click('aside a[href="/groups"]')
    until(lambda: at().startswith("/groups"), 8)
    b.type("#ugn", "Browsers\ue007")
    time.sleep(1.2)
    b.go(a.base + "/groups")
    check("Browsers" in words(), "a group is added with Return", words()[:300])
    b.click('aside a[href="/books"]')
    until(lambda: at().startswith("/books"), 8)
    fill('form[action="/books"]', name="Book of a browser")
    check("Book of a browser" in words(), "an address book is added", words()[:200])


@part
def asked_first():
    """A deletion asks; Cancel leaves it, OK does it."""
    b, a = H["b"], H["a"]
    b.go(a.base + "/groups")
    b.js("[...document.querySelectorAll('main a')].find(e=>e.textContent.includes('Browsers')).setAttribute('data-live','')")
    b.click("[data-live]")
    until(lambda: re.search(r"/groups/user/\d+", at()), 8)
    page = at().split("?")[0]
    for yes in (False, True):
        b.click("form[data-confirm] button[type=submit]")
        time.sleep(1)
        q = b.asked(yes)
        time.sleep(1.2)
        there = "Browsers" in H["a"].get("/groups")
        check(q and "?" in q and there == (not yes), f"deleting a group asks, and {'OK' if yes else 'Cancel'} {'deletes' if yes else 'leaves'} it", (q, there))


@part
def copied():
    b, a = H["b"], H["a"]
    b.go(a.base + "/account")
    fill('form[action="/account/token"]', name="browser")
    has = b.js("const e=document.querySelector('[data-copy]');return e&&e.offsetParent!==null&&e.innerText.trim()")
    if not check(has, "a new token has Copy beside it", words()[:300]):
        return
    b.click("[data-copy]")
    time.sleep(0.5)
    said = b.js("return document.querySelector('[data-copy]').innerText.trim()")
    token = b.js("return document.getElementById(document.querySelector('[data-copy]').getAttribute('data-copy')).textContent.trim()")
    got = sh("pbpaste", quiet=True)[1].strip() if MAC else on(H["vd"], "timeout 5 xclip -selection clipboard -o")[1].strip()
    check("Copied" in said and got == token, "Copy says Copied, and the token is in the clipboard", (said, len(got), len(token), got == token))


@part
def a_session_ended():
    b, a = H["b"], H["a"]
    v = visitor("v", H["id"], "--wait", "60")
    until(lambda: a.api("/sessions"), 20, 1)
    b.click('aside a[href="/sessions"]')
    time.sleep(2)
    b.go(a.base + "/sessions")
    b.shot("console-sessions-live")
    if check(until(lambda: b.js("return !!document.querySelector('form[action$=\"/kill\"] button')") or b.go(a.base + "/sessions"), 15, 2), "the running session is listed with Disconnect", words()[:300]):
        b.click('form[action$="/kill"] button')
        time.sleep(1)
        q = b.asked(True)
        check(q and until(lambda: not v.alive(), 15, 0.5), "Disconnect asks and ends it", (q, v.text()[-200:]))
    v.kill()


@part
def another_person():
    b, a = H["b"], H["a"]
    b.click('form[action="/logout"] button')
    check(until(lambda: "/login" in at(), 8), "Log out leads to the sign-in page", at())
    b.go(a.base + "/users")
    check("/login" in at(), "and the pages are closed again", at())
    typed_in("newcomer", "First-pass-123")
    until(lambda: "/login" not in at(), 8)
    check("/account/password" in at(), "a new user has to choose a password first", at())
    fill('form[action="/account/password"]', current="First-pass-123", new="Second-pass-123", new2="Second-pass-123")
    b.go(a.base + "/")
    nav = b.js("return [...document.querySelectorAll('aside nav a')].map(e=>e.getAttribute('href'))")
    check("/devices" in nav and "/settings" not in nav and "/users" not in nav, "then the console, without what is the administrator's", nav)
    b.shot("console-newcomer")
    b.go(a.base + "/settings")
    check(not b.js("return !!document.querySelector('form[action=\"/settings\"]')"), "the settings don't open by their address either", words()[:200])


@part
def the_web_client_in_safari():
    if KIND != "safari":
        return
    b, a = H["b"], H["a"]
    b.js("document.querySelector('form[action=\"/logout\"] button')?.click()")
    time.sleep(2)
    b.go(a.base + "/login")
    typed_in("admin", "live-admin-pass-10")
    until(lambda: "/login" not in at(), 10)
    b.go(a.base + "/web/")
    ok = until(lambda: b.js("const e=document.getElementById('w-connect');return e&&!e.hidden"), 30, 0.5)
    b.shot("web-safari-form")
    if not check(ok, "the web client loads", b.text("#w-msg")):
        return
    b.type("#w-id", H["id"])
    b.type("#w-pw", PW + "\ue007")
    d = lambda: b.js("const c=document.getElementById('w-canvas');return [document.getElementById('w-session').hidden,c.width,c.height]")
    ok = until(lambda: not d()[0] and d()[1] > 600, 30, 0.5)
    time.sleep(3)
    b.shot("web-safari-session")
    f = b.canvas("web-safari-canvas")
    colours = len(set(image(f).resize((80, 50)).getdata()))
    if not check(ok and colours > 50, "the other computer's screen is shown", (d(), colours, b.text("#w-status"))):
        return
    w, h = d()[1:]
    sh(["cliclick", "m:5,300"], quiet=True)
    b.press("#w-canvas", 0.5, 0.02)
    time.sleep(1)
    m = sh(["cliclick", "p:."], quiet=True)[1]
    note("the pointer after a click in the picture's middle, near the top", (m, w, h))
    got = [int(x) for x in re.findall(r"\d+", m)[:2]]
    check(len(got) == 2 and abs(got[0] - w // 2) <= 12 * 2, "a click goes where it was pointed", (got, w, h))
    sh(["open", "-a", "TextEdit"])
    time.sleep(3)
    (WORK / "typed.txt").write_text("")
    sh(["open", "-a", "TextEdit", str(WORK / "typed.txt")])
    time.sleep(3)
    b.type("#w-type", "Việt from Safari")
    b.js("document.querySelector('#w-typeform button').click()")
    time.sleep(2)
    t = sh(["osascript", "-e", 'tell application "TextEdit" to get text of front document'], quiet=True)[1].strip()
    check(t == "Việt from Safari", "\"Type it\" arrives in the program in front", t)
    b.click("#w-bye")
    check(until(lambda: b.js("return document.getElementById('w-session').hidden"), 10), "Disconnect ends it")


@part
def end():
    H["b"].end()


if __name__ == "__main__":
    main()
