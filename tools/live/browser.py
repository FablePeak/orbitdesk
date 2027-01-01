"""Stands in for a browser: follows the pages of a sign-in like a person who reads them. `LIVE_BROWSER` says how:
go, cancel (on the first page), close (opens the first page and leaves), close-later (leaves at the provider), other (comes back in another browser)."""
import http.cookiejar, os, re, sys, urllib.error, urllib.parse, urllib.request

url, how, log = sys.argv[-1], "go", open(sys.argv[1], "a")
if os.path.exists(sys.argv[2]):
    how = open(sys.argv[2]).read().strip()


def browser():
    return urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))


def get(b, u, data=None):
    try:
        r = b.open(urllib.request.Request(u, data=urllib.parse.urlencode(data).encode() if data else None), timeout=20)
    except urllib.error.HTTPError as e:
        r = e
    t = r.read().decode("utf-8", "replace")
    words = re.sub(r"\s+", " ", re.sub(r"<(style|script).*?</\1>|<[^>]+>", " ", t, flags=re.S)).strip()
    print(f"{r.status if hasattr(r, 'status') else r.code} {r.geturl().split('?')[0]} :: {words[:400]}", file=log, flush=True)
    return r.geturl(), t


b = browser()
at, page = get(b, url)
if how == "close":
    sys.exit()
csrf = re.search(r'name="csrf" value="([^"]+)"', page).group(1)
at, page = get(b, url, dict(csrf=csrf, **({"cancel": "1"} if how == "cancel" else {"go": "1"})))
if how == "cancel":
    sys.exit()
to = re.search(r'href="(http://127\.0\.0\.1:21900/[^"]+)"', page).group(1).replace("&amp;", "&")
at, page = get(b, to)
if how == "close-later":
    sys.exit()
if how == "other":
    b = browser()
q = dict(re.findall(r'name="([^"]+)" value="([^"]*)"', page.replace("&amp;", "&")))
q["go"] = "no" if how == "refuse" else "yes"
get(b, "http://127.0.0.1:21900/answer?" + urllib.parse.urlencode(q))
