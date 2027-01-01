"""What README promises around the app and nothing else here runs, one way a run: behind an HTTPS proxy (+proxy), shared address books (+books), the server's Docker image (+docker), `cargo install --git` (+cargo)."""
import http.cookiejar, subprocess, urllib.parse, urllib.request
import live
from live import *
import x11
from x11 import *
import admin
from admin import *

WAY = next((a[1:] for a in live.sys.argv[1:] if a.startswith("+")), "books")
live.sys.argv = live.sys.argv[:1]
live.PARTS.clear()
H = {}
NAME, PORT = "remote.example.com", 8443
WSS = f"wss://{NAME}:{PORT}"
PEOPLE = "Live-check-person-5"


def person(name):
    """An account for a person of ours, with a password the person has chosen."""
    a = H["a"]
    a.post("/users", "/users", username=name, password="live-first-pass-3", role="user")
    b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def post(p, page, **f):
        csrf = re.search(r'name="csrf" value="([^"]+)"', b.open(a.base + page).read().decode()).group(1)
        return b.open(a.base + p, urllib.parse.urlencode(dict(f, csrf=csrf)).encode()).geturl()
    post("/login", "/login", username=name, password="live-first-pass-3")
    return post("/account/password", "/account/password", current="live-first-pass-3", new=PEOPLE, new2=PEOPLE)


def first(name, **env):
    if not (WORK / name / "config.json").exists():
        quiet_config(name)
    return env_of(name, **env)


def session(what, pid_host, i, env, *more, t=60):
    f = OUT / f"promise-{re.sub(r'[^a-z0-9]+', '-', what.lower())[:50]}.png"
    f.unlink(missing_ok=True)
    v = Proc([app(), "connect", i, "--password", PW, "--snapshot", str(f), "--wait", "2", *map(str, more)], "v-" + f.stem, env)
    v.done(t)
    check(f.exists() and "connected;" in v.text(), f"{what}: a session, with its picture", v.text()[-300:] if not f.exists() else "")
    return v


# --- behind an HTTPS proxy ---------------------------------------------------
def der(b, at=0):
    """(tag, start of what is in it, its end) of the piece at `at`."""
    n, at2 = b[at + 1], at + 2
    if n & 0x80:
        k = n & 0x7F
        n, at2 = int.from_bytes(b[at2:at2 + k], "big"), at2 + k
    return b[at], at2, at2 + n


def issuer(cert):
    _, a, _ = der(cert)
    _, a, _ = der(cert, a)
    for _ in range(3):
        a = der(cert, a)[2]
    return cert[a:der(cert, a)[2]]


def with_our_authority():
    """The program knows only the authorities of the web, and none of them signs for us: a copy of it in which the key of one is ours. All else in it is as it was built."""
    w = WORK / "ca"
    w.mkdir()
    o = lambda *a: subprocess.run(["openssl", *map(str, a)], cwd=w, capture_output=True, check=True).stdout
    root = "/etc/ssl/certs/ISRG_Root_X2.pem"
    (w / "ca.cnf").write_text("[req]\nstring_mask = nombstr\ndistinguished_name = dn\nprompt = no\nx509_extensions = ca\n[dn]\nC = US\nO = Internet Security Research Group\nCN = ISRG Root X2\n[ca]\nbasicConstraints = critical,CA:TRUE\nkeyUsage = critical,keyCertSign,cRLSign\nsubjectKeyIdentifier = hash\n")
    (w / "leaf.ext").write_text(f"subjectAltName = DNS:{NAME}\nbasicConstraints = CA:FALSE\nextendedKeyUsage = serverAuth\n")
    o("ecparam", "-name", "secp384r1", "-genkey", "-noout", "-out", "ca.key")
    o("req", "-x509", "-new", "-key", "ca.key", "-sha384", "-days", "2", "-config", "ca.cnf", "-out", "ca.pem")
    o("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", "leaf.key")
    o("req", "-new", "-key", "leaf.key", "-subj", f"/CN={NAME}", "-out", "leaf.csr")
    o("x509", "-req", "-in", "leaf.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial", "-sha384", "-days", "2", "-extfile", "leaf.ext", "-out", "leaf.pem")
    (w / "chain.pem").write_bytes((w / "leaf.pem").read_bytes() + (w / "ca.pem").read_bytes())
    same = issuer(o("x509", "-in", root, "-outform", "DER")) == issuer(o("x509", "-in", "ca.pem", "-outform", "DER"))

    def key(pem):
        (w / "pub.pem").write_bytes(o("x509", "-in", pem, "-noout", "-pubkey"))
        k = o("pkey", "-pubin", "-in", "pub.pem", "-outform", "DER")
        return k[der(k)[1]:]
    theirs, ours = key(root), key("ca.pem")
    b = pathlib.Path(app()).read_bytes()
    n = b.count(theirs)
    p = WORK / "orbitdesk-ours"
    p.write_bytes(b.replace(theirs, ours))
    p.chmod(0o755)
    check(same and n and len(theirs) == len(ours), "a copy of the program that trusts an authority of ours (the check itself works)", (same, n, len(theirs), len(ours)))
    return str(p)


@part
def behind_a_proxy():
    """nginx with HTTPS in front of the server, as README has it: the app at wss://, the address of the people taken from the proxy."""
    if WAY != "proxy":
        return
    packages(*BASE, "nginx-light")
    check(install_app(), "installed")
    ours, plain = with_our_authority(), app()
    sh(f"echo '127.0.0.1 {NAME}' | sudo tee -a /etc/hosts; sudo systemctl stop nginx", quiet=True)
    w = WORK / "nginx"
    w.mkdir()
    (w / "nginx.conf").write_text(f"""daemon off; pid {w}/pid; error_log {OUT}/nginx-error.log;
events {{}}
http {{
  access_log {OUT}/nginx-access.log; client_body_temp_path {w}/b; proxy_temp_path {w}/p; fastcgi_temp_path {w}/f; uwsgi_temp_path {w}/u; scgi_temp_path {w}/s;
  map $http_upgrade $connection_upgrade {{ default upgrade; '' close; }}
  server {{
    listen 127.0.0.1:{PORT} ssl; server_name {NAME}; ssl_certificate {WORK}/ca/chain.pem; ssl_certificate_key {WORK}/ca/leaf.key;
    location / {{ proxy_pass http://{SERVER}; proxy_http_version 1.1; proxy_set_header Host $host:{PORT}; proxy_set_header Upgrade $http_upgrade; proxy_set_header Connection $connection_upgrade; proxy_set_header X-Real-IP 203.0.113.9; proxy_read_timeout 3600s; }}
  }}
}}
""")
    Proc(["/usr/sbin/nginx", "-c", str(w / "nginx.conf")], "nginx")
    server(ORBITDESK_PUBLIC_URL=WSS)
    a = H["a"] = Admin()
    d = xvfb(70)
    on(d, "xsetroot -solid '#3060a0'")
    # Without our authority the program must not go on.
    quiet_config("no")
    change_config("no", server=WSS)
    p = Proc([plain, "host"], "host-no", env_of("no", DISPLAY=d, ORBITDESK_SERVER=WSS))
    time.sleep(8)
    check("online as" not in p.text(), "a certificate nobody vouches for: it doesn't connect, and says why", p.text()[-500:])
    check(re.search("certificate|UnknownIssuer|trust", p.text(), re.I), "a certificate nobody vouches for: the certificate is named as the reason", p.text()[-500:])
    p.stop()
    wn = Win("no", d, ORBITDESK_SERVER=WSS)
    time.sleep(4)
    note("and its window says", re.sub(r"\s+", " ", text_of(wn.shot("proxy-refused")))[:500])
    wn.p.stop()
    live.APP = ours
    e = dict(ORBITDESK_SERVER=WSS)
    p, i = host("host", DISPLAY=d, **e)
    say(p.text()[-600:])
    src = WORK / "sent.bin"
    src.write_bytes(os.urandom(6_000_000))
    into = WORK / "into"
    into.mkdir()
    v = session("behind the proxy", p, i, first("v", **e), "--put", src, "--into", into, t=90)
    got = into / "sent.bin"
    check(until(lambda: got.exists() and got.read_bytes() == src.read_bytes(), 10), "behind the proxy: a file of 6 MB arrives whole", v.text()[-300:])
    seen = (OUT / "nginx-access.log").read_text()
    paths = sorted({(l.split('"')[1].split("?")[0], l.split('"')[2].split()[0]) for l in seen.splitlines()})
    check(any("/ws/relay" in x[0] and x[1] == "101" for x in paths), "behind the proxy: the session's data goes through it too, by wss", paths)
    page = a.get(f"/devices/{i}")
    check("203.0.113.9" in page, "the console has the address that the proxy names", re.findall(r"\b\d+\.\d+\.\d+\.\d+\b", page)[:6])
    a.rule(ip_whitelist_on="1", ip_whitelist="198.51.100.0/24")
    v = Proc([app(), "connect", i, "--password", PW, "--wait", "1"], "v-white-no", first("v", **e))
    v.done(25)
    a.rule(ip_whitelist_on="1", ip_whitelist="203.0.113.9")
    v2 = Proc([app(), "connect", i, "--password", PW, "--wait", "1"], "v-white-yes", first("v", **e))
    v2.done(25)
    check("connected;" not in v.text() and "connected;" in v2.text(), "a list of allowed addresses goes by that address", (v.text()[-200:], v2.text()[-200:]))
    a.rule()
    person("ana")
    c, out = cli("v", "login", "ana", ORBITDESK_PASSWORD=PEOPLE, **e)
    check(c == 0, "behind the proxy: logging in to an account", out[-300:])
    w_ = Win("v", xvfb(71), **e)
    time.sleep(4)
    t = re.sub(r"\s+", " ", text_of(w_.shot("proxy-window")))
    check("Ready" in t, "behind the proxy: the window says that it is ready", t[:400])
    w_.p.stop()
    n = len(p.text())
    sh("pkill -x nginx", quiet=True)
    time.sleep(4)
    Proc(["/usr/sbin/nginx", "-c", str(w / "nginx.conf")], "nginx-2")
    check(until(lambda: "online as" in p.text()[n:], 90, 1), "the proxy is started anew: the computer comes back by itself", p.text()[n:][-300:])
    live.APP = plain


# --- shared address books ----------------------------------------------------
@part
def shared_books():
    """A book others share with a person: read-only and read-write, in the window and on the command line; and `service install --print`."""
    if WAY != "books":
        return
    packages(*BASE)
    check(install_app(), "installed")
    server()
    a = H["a"] = Admin()
    d = xvfb(72)
    person("ana")
    b = a.api("/books", dict(name="Shop tills"))["id"]
    for i, n in (("111222333", "Till one"), ("444555666", "Till two")):
        a.api(f"/books/{b}/entries", dict(id=i, alias=n, tags=["tills"], note=""))
    a.api(f"/books/{b}/shares", dict(user="ana", level="read"))
    first("ana")
    c, out = cli("ana", "login", "ana", ORBITDESK_PASSWORD=PEOPLE)
    check(c == 0, "a person logs in", out[-200:])
    c, out = cli("ana", "books")
    check("Shop tills" in out and "read-only" in out, "the command line names the book and that it is read-only", out[-300:])
    c, out = cli("ana", "books", "Shop tills", "add", "777888999", "--name", "Mine")
    there = [e["id"] for e in a.api(f"/books/{b}")["entries"]]
    check(c != 0 and "777888999" not in there, "adding to it is refused", (c, out[-200:], there))
    w = Win("ana", d)
    time.sleep(3)
    w.click_text("Address book", wait=1.5)
    w.at(1076, 117, wait=1)
    w.shot("books-first")
    # The picker of the books is at the left end of the line above the list.
    w.at(525, 175, wait=1.2)
    w.shot("books-choices")
    check(w.click_text("Shop tills", wait=1.5, must=False, t=4), "the window offers the shared book", text_of(OUT / "look.png")[:400])
    f = w.shot("books-read")
    t = re.sub(r"\s+", " ", text_of(f))
    check("Till one" in t and "Till two" in t and re.search("read.only", t, re.I), "read-only: its computers are shown, and that it is read-only", t[:500])

    def menu_of(name, shot_):
        p = where(w.shot("look"), name)
        if not p:
            return ""
        w.at(p[0], p[1], button=3, wait=1)
        t = re.sub(r"\s+", " ", text_of(w.shot(shot_)))
        w.key("Escape")
        return t
    t = menu_of("Till one", "books-read-menu")
    check("Connect" in t and not re.search("Edit|Remove from", t), "read-only: the computer's menu connects, and has nothing to change or remove", t[-500:])
    a.api(f"/books/{b}/shares", dict(user="ana", level="write"))
    time.sleep(3)
    t = re.sub(r"\s+", " ", text_of(w.shot("books-write")))
    check(not re.search("read.only", t, re.I), "read and write from now on: the open window follows", t[:400])
    t = menu_of("Till one", "books-write-menu")
    check(re.search("Edit|Remove from", t), "read and write: the computer's menu changes and removes", t[-500:])
    c, out = cli("ana", "books", "Shop tills", "add", "777888999", "--name", "Mine")
    time.sleep(3)
    t = re.sub(r"\s+", " ", text_of(w.shot("books-added")))
    check(c == 0 and "Mine" in t, "what is added on the command line shows in the open window", (c, out[-200:], t[:400]))
    a.api(f"/books/{b}", method="DELETE")
    time.sleep(3)
    t = re.sub(r"\s+", " ", text_of(w.shot("books-gone")))
    check("Till one" not in t, "the book is deleted: it goes from the open window", t[:400])
    w.p.stop()

    me = sh("id -un", quiet=True)[1].strip()
    e = dict(os.environ, XDG_RUNTIME_DIR=f"/run/user/{os.getuid()}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{os.getuid()}/bus")
    e.pop("ORBITDESK_CONFIG_DIR", None)
    unit = pathlib.Path.home() / ".config/systemd/user/orbitdesk.service"
    sysunit = pathlib.Path("/etc/systemd/system/orbitdesk.service")
    for what, pre, more, f in (("the person's", [], [], unit), ("the system's", ["sudo"], ["--system", "--user", me], sysunit)):
        c, out = sh([*pre, app(), "service", "install", *more, "--print"], 30, e, quiet=True)
        none = not f.exists()
        sh([*pre, app(), "service", "install", *more], 60, e)
        made = f.read_text() if f.exists() else ""
        check(c == 0 and "[Service]" in out and none and made.strip() == out.strip(), f"service install --print, {what}: shows the file it would write, and writes nothing", (c, none, out[-300:] if made.strip() != out.strip() else ""))
        sh([*pre, app(), "service", "uninstall", *(["--system"] if more else [])], 60, e)


# --- the Docker image --------------------------------------------------------
@part
def docker_image():
    """`docker compose up -d --build`, as README says, and the new app with it."""
    if WAY != "docker":
        return
    packages(*BASE)
    check(install_app(), "installed")
    c, out = sh("docker compose up -d --build 2>&1 | tail -5", 1800)
    dc = lambda *a, t=60: sh(["docker", "compose", *a], t, quiet=True)
    up = until(lambda: sh(f"curl -fsS http://localhost:21800/api/health", quiet=True)[0] == 0, 60, 1)
    if not check(up, "the image is built and the server answers", (out[-300:], dc("logs", "orbitdeskd")[1][-300:])):
        return
    log = dc("logs", "orbitdeskd")[1]
    line = [l for l in log.splitlines() if "password" in l.lower()]
    check(line, "the log has the administrator's first password, as README says", len(line))
    check(until(lambda: "healthy" in dc("ps")[1] and "unhealthy" not in dc("ps")[1], 90, 3), "docker calls it healthy", dc("ps")[1][-300:])
    c, out = dc("exec", "-T", "orbitdeskd", "orbitdeskd", "doctor")
    check("FAIL" not in out.upper().replace("FAILED 0", "") and out.strip(), "doctor inside finds nothing wrong", out[-600:])
    st = sh("curl -s -o /dev/null -w '%{http_code} %{content_type} %{size_download}' http://localhost:21800/web/assets/web-client.js", quiet=True)[1]
    check(st.startswith("200 text/javascript"), "the image has the web client", st)
    first_pw = re.search(r"with the password (\S+)", log)
    b = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    csrf = re.search(r'name="csrf" value="([^"]+)"', b.open("http://localhost:21800/login").read().decode()).group(1)
    r = b.open("http://localhost:21800/login", urllib.parse.urlencode(dict(username="admin", password=first_pw.group(1) if first_pw else "", csrf=csrf)).encode())
    t = r.read().decode()
    check("/account/password" in r.geturl() + t, "that password lets in, and has to be changed first", (r.geturl(), re.sub(r"<[^>]+>|\s+", " ", t)[-200:]))
    d = xvfb(73)
    on(d, "xsetroot -solid '#a05030'")
    p, i = host("host", DISPLAY=d)
    session("the server in Docker", p, i, first("v"))
    n = len(p.text())
    dc("restart", t=120)
    check(until(lambda: "online as" in p.text()[n:], 90, 1), "the container is started anew: the computer comes back with its ID", p.text()[n:][-300:])
    dc("down", t=60)
    n = len(p.text())
    dc("up", "-d", t=120)
    check(until(lambda: i in re.sub(r"(?<=\d) (?=\d)", "", p.text()[n:]), 90, 1), "the container is made anew: the data stays, the computer has its ID", p.text()[n:][-300:])
    session("the server in Docker, made anew", p, i, first("v"))
    dc("down", "-v", t=60)


# --- cargo install --git ------------------------------------------------------
@part
def cargo_install():
    """The app and the server from the repository, with the build packages README lists and no others."""
    if WAY != "cargo":
        return
    readme = (ROOT / "README.md").read_text()
    need = re.search(r"Linux build packages.*?```sh\n(.*?)```", readme, re.S).group(1)
    c, out = sh("sudo apt-get update -qq; " + need.replace("sudo apt install", "sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends") + " 2>&1 | tail -3", 400)
    check(c == 0, "the packages README lists are there", out[-300:])
    sh("rustup update stable 2>&1 | tail -2; cargo --version", 300)
    src = ["--git", "https://github.com/FablePeak/orbitdesk", "--branch", os.environ.get("BRANCH", "claude/nsh-fixes-a2ac87")]
    for what in ("orbitdeskd", "orbitdesk-desktop"):
        t0 = time.time()
        c, out = sh(["cargo", "install", *src, what, "--root", WORK / "cargo"], 2400, quiet=True)
        check(c == 0, f"cargo install --git {what}", (f"{(time.time() - t0) / 60:.0f} min", out[-500:]))
    b = WORK / "cargo/bin"
    note("what it installs", [(p.name, p.stat().st_size) for p in b.iterdir()] if b.exists() else None)
    packages(*BASE)
    d = xvfb(74)
    on(d, "xsetroot -solid '#50a030'")
    shutil.copy(b / "orbitdeskd", ROOT / "prog/orbitdeskd")
    server()
    live.APP = str(b / "orbitdesk")
    p, i = host("host", DISPLAY=d)
    session("installed by cargo", p, i, first("v"))
    w = Win("w", xvfb(75))
    time.sleep(3)
    t = re.sub(r"\s+", " ", text_of(w.shot("cargo-window")))
    check("Ready" in t and "Control Remote" in t, "installed by cargo: its window", t[:300])


if __name__ == "__main__":
    main()
