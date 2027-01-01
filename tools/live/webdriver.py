"""Chrome, Firefox and Safari, told over WebDriver what a person does in them."""
import base64, json, os, pathlib, time, urllib.request
from live import *

KEY = "element-6066-11e4-a52e-4f735466cecf"


class Browser:
    """A real browser, told what to do over WebDriver."""

    def __init__(self, kind, display=None):
        self.kind, self.down = kind, WORK / f"down-{kind}"
        self.down.mkdir(exist_ok=True)
        port = {"chrome": 21951, "firefox": 21952, "safari": 21953}[kind]
        d = os.environ.get("CHROMEWEBDRIVER" if kind == "chrome" else "GECKOWEBDRIVER", "/usr/bin")
        line = ["safaridriver", "-p", str(port)] if kind == "safari" else [f"{d}/{'chromedriver' if kind == 'chrome' else 'geckodriver'}", f"--port={port}"]
        self.p = Proc(line, f"driver-{kind}", dict(os.environ, **({"DISPLAY": display} if display else {})))
        self.base = f"http://127.0.0.1:{port}"
        time.sleep(2)
        if kind == "chrome":
            more = {"goog:loggingPrefs": {"browser": "ALL"}, "goog:chromeOptions": {"args": ["--no-sandbox", "--window-size=1500,950", *(["--headless=new"] if os.environ.get("LIVE_HEADLESS") else [])], "prefs": {"download.default_directory": str(self.down), "profile.content_settings.exceptions.clipboard": {"*": {"setting": 1}}}}}
        elif kind == "safari":
            more, self.down = {}, pathlib.Path.home() / "Downloads"
        else:
            more = {"moz:firefoxOptions": {"args": [], "prefs": {"browser.download.folderList": 2, "browser.download.dir": str(self.down), "browser.helperApps.neverAsk.saveToDisk": "application/octet-stream,application/zip,text/plain"}}}
        r = self.call("POST", "/session", dict(capabilities=dict(alwaysMatch=dict(browserName=kind, **more))))
        self.s = f"/session/{r['sessionId']}"
        note(f"{kind}: version", r["capabilities"].get("browserVersion"))

    def call(self, how, path, body=None):
        q = urllib.request.Request(self.base + path, json.dumps(body if body is not None else {}).encode() if how == "POST" else None, {"Content-Type": "application/json"}, method=how)
        try:
            return json.loads(urllib.request.urlopen(q, timeout=60).read())["value"]
        except urllib.error.HTTPError as e:
            raise RuntimeError(f"{path}: {e.read()[:300]}")

    def go(self, u):
        self.call("POST", self.s + "/url", dict(url=u))

    def js(self, s, *a):
        return self.call("POST", self.s + "/execute/sync", dict(script=s, args=list(a)))

    def el(self, css):
        return self.call("POST", self.s + "/element", {"using": "css selector", "value": css})[KEY]

    def click(self, css):
        self.call("POST", f"{self.s}/element/{self.el(css)}/click")

    def type(self, css, t):
        self.call("POST", f"{self.s}/element/{self.el(css)}/value", dict(text=t))

    def text(self, css):
        return self.js("const e=document.querySelector(arguments[0]);return e&&!e.hidden?e.textContent:null", css) or ""

    def keys(self, t):
        a = []
        for c in t:
            # A person holds Shift for a large letter.
            s = c.isupper() or c in ">~"
            a += [dict(type="keyDown", value="\ue008")] * s + [dict(type="keyDown", value=c), dict(type="keyUp", value=c)] + [dict(type="keyUp", value="\ue008")] * s
        self.call("POST", self.s + "/actions", dict(actions=[dict(type="key", id="k", actions=a)]))

    def press(self, css, fx, fy):
        """A click at a place of an element, in parts of its width and height."""
        r = self.js("const r=document.querySelector(arguments[0]).getBoundingClientRect();return [r.left,r.top,r.width,r.height]", css)
        x, y = int(r[0] + r[2] * fx), int(r[1] + r[3] * fy)
        self.call("POST", self.s + "/actions", dict(actions=[dict(type="pointer", id="m", parameters=dict(pointerType="mouse"), actions=[dict(type="pointerMove", duration=0, x=x, y=y), dict(type="pointerDown", button=0), dict(type="pause", duration=60), dict(type="pointerUp", button=0)])]))

    def shot(self, name):
        f = OUT / f"{name}.png"
        f.write_bytes(base64.b64decode(self.call("GET", self.s + "/screenshot")))
        return f

    def canvas(self, name):
        """The picture the page has of the other computer."""
        t = self.js("return document.getElementById('w-canvas').toDataURL('image/png')")
        f = OUT / f"{name}.png"
        f.write_bytes(base64.b64decode(t.split(",", 1)[1]))
        return f

    def end(self):
        try:
            self.call("DELETE", self.s)
        finally:
            self.p.kill()

    def errors(self):
        """What the page's own programs complained of; only Chrome tells."""
        if self.kind != "chrome":
            return []
        return [x["message"][:300] for x in self.call("POST", self.s + "/se/log", dict(type="browser")) if x["level"] == "SEVERE"]

    def asked(self, yes=None):
        """The question the browser shows, answered if told how."""
        try:
            t = self.call("GET", self.s + "/alert/text")
        except RuntimeError:
            return None
        if yes is not None:
            self.call("POST", self.s + "/alert/" + ("accept" if yes else "dismiss"))
        return t
