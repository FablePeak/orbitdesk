"""Safari on a Mac: whether it paints at all on such a machine (a plain page of this script's own), then the console's sign-in page and the web client, opened as a person opens them and by WebDriver, with what Safari says of the loading."""
import http.server, threading
from mac import *
from admin import *
from webdriver import *

H = {}
PAGE = b"<!doctype html><title>plain</title><body style='background:#fff;color:#000;font:40px sans-serif'><h1>PLAIN PAGE WORDS</h1><form method=post action=/there><input name=a><button>Send</button></form>"


class Plain(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(PAGE)))
        self.end_headers()
        self.wfile.write(PAGE)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        t = b"<!doctype html><h1 style='font:40px sans-serif'>POSTED WORDS</h1>"
        self.send_response(401)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(t)))
        self.end_headers()
        self.wfile.write(t)

    def log_message(self, *a):
        pass


@part
def begin():
    tools()
    check(install_app(), "installed")
    server(ORBITDESK_WEB_DIR=str(ROOT / "web"))
    H["a"] = Admin()
    H["web"] = http.server.ThreadingHTTPServer(("127.0.0.1", 18222), Plain)
    threading.Thread(target=H["web"].serve_forever, daemon=True).start()
    sh("curl -s -o /dev/null -w '%{http_code} %{time_total}s\\n' http://127.0.0.1:21800/login; curl -sI http://127.0.0.1:21800/login", 20)


@part
def as_a_person_opens_them():
    for name, url, want in (("plain", "http://127.0.0.1:18222/", "PLAIN PAGE WORDS"), ("login", H["a"].base + "/login", "Username"), ("web", H["a"].base + "/web/", "Connect")):
        sh(["open", "-a", "Safari", url])
        for s in (4, 10):
            time.sleep(s)
            f = shot(f"safari-{name}-{s}")
            t = text_of(f)
            if want.lower() in t.lower():
                break
        check(want.lower() in t.lower(), f"Safari opened by a person: {name}: its words are on the screen", t[:400])
    sh("killall Safari", quiet=True)
    time.sleep(3)


STATE = """const e=performance.getEntriesByType('navigation')[0]||{}; const q=s=>document.querySelector(s);
return {ready:document.readyState, seen:document.visibilityState, at:location.href, end:e.loadEventEnd, res:e.responseEnd, kind:e.type, user:(q('input[name=username]')||{}).value, pw:((q('input[name=password]')||{}).value||'').length,
paint:performance.getEntriesByType('paint').map(p=>[p.name,Math.round(p.startTime)]), sheets:document.styleSheets.length, body:getComputedStyle(document.body).opacity+' '+getComputedStyle(document.body).visibility, res2:performance.getEntriesByType('resource').map(r=>[r.name.split('/').pop(),Math.round(r.duration)])}"""


@part
def by_webdriver():
    sh("sudo safaridriver --enable", quiet=True)
    b = H["b"] = Browser("safari")
    b.call("POST", b.s + "/window/rect", dict(x=0, y=0, width=1000, height=700))
    sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "Safari" to true'], 20, quiet=True)
    b.go("http://127.0.0.1:18222/")
    time.sleep(1)
    f = b.shot("driven-plain")
    check("PLAIN" in text_of(f), "driven: the plain page is painted", (b.js(STATE), text_of(f)[:200]))
    b.click("button")
    time.sleep(2)
    f = b.shot("driven-posted")
    check("POSTED" in text_of(f), "driven: and the answer to its form", (b.js(STATE), text_of(f)[:200]))
    b.go(H["a"].base + "/login")
    time.sleep(1)
    f = b.shot("driven-login")
    shot("driven-login-screen")
    check("Username" in text_of(f), "driven: the sign-in page is painted", (b.js(STATE), text_of(f)[:300]))
    for n, pw in ((1, "not-the-password"), (2, "live-admin-pass-10")):
        b.js("for(const n of ['username','password'])document.querySelector(`input[name=${n}]`).value=''")
        b.type("input[name=username]", "admin")
        b.type("input[name=password]", pw)
        say("before Return:", b.js(STATE))
        b.type("input[name=password]", "\ue007")
        for s in (1, 3, 8):
            time.sleep(s)
            say(f"{s} s later:", b.js(STATE), b.js("return document.body.innerText")[:120])
        f = b.shot(f"driven-after-{n}")
        shot(f"driven-after-{n}-screen")
    here = b.js("return location.pathname")
    check(here.startswith("/devices"), "driven: signed in", (here, text_of(f)[:300]))


if __name__ == "__main__":
    main()
