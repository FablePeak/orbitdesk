"""The administrator of our own server on a throwaway machine: rules in the console, and the API."""
import http.cookiejar, json, re, time, urllib.parse, urllib.request
from live import *


class Admin:
    def __init__(self, at=SERVER):
        self.b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.base = f"http://{at}"
        self.post("/login", "/login", username="admin", password="live-admin-pass-9")
        self.post("/account/password", "/account/password", current="live-admin-pass-9", new="live-admin-pass-10", new2="live-admin-pass-10")
        self.i = int(re.search(r"/strategies/(\d+)", self.post("/strategies", "/strategies", name="rules")[0]).group(1))
        self.rule()
        self.post("/strategies/default", "/strategies", strategy=str(self.i))
        page = self.post("/account/token", "/account", name="live", days="1")[1]
        self.token = re.search(r'id="new-token"[^>]*>\s*([^<\s]+)', page).group(1)

    def get(self, p):
        return self.b.open(self.base + p).read().decode()

    def post(self, p, page, **f):
        csrf = re.search(r'name="csrf" value="([^"]+)"', self.get(page)).group(1)
        r = self.b.open(self.base + p, urllib.parse.urlencode(dict(f, csrf=csrf)).encode())
        return r.geturl(), r.read().decode()

    def rule(self, wait=2.5, **f):
        t = self.post(f"/strategies/{self.i}/save", f"/strategies/{self.i}", name="rules", **f)[1]
        time.sleep(wait)
        return t

    def api(self, path, body=None, method=None, raw=False):
        q = urllib.request.Request(self.base + "/api" + path, json.dumps(body).encode() if body is not None else None, {"Authorization": f"Bearer {self.token}", "Content-Type": "application/json"}, method=method)
        try:
            t = urllib.request.urlopen(q, timeout=60).read()
        except urllib.error.HTTPError as e:
            raise RuntimeError(f"{path}: {e.code} {e.read()[:300]}")
        return t if raw else json.loads(t) if t.strip() else None
