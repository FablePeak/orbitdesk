"""What the live checks share: results, the server, hosts, visitors, windows, pictures."""
import json, os, pathlib, re, shutil, signal, subprocess, sys, tempfile, threading, time

WIN, MAC = sys.platform == "win32", sys.platform == "darwin"
LIN = not WIN and not MAC
ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "out"
OUT.mkdir(exist_ok=True)
WORK = pathlib.Path(tempfile.mkdtemp(prefix="live"))
SERVER = "127.0.0.1:21800"
PW = "live-check-pw-1"


def find(name, where="prog"):
    hits = sorted((ROOT / where).rglob(name))
    assert hits, f"no {name} in {where}"
    if not WIN:
        hits[0].chmod(0o755)
    return str(hits[0])


# --- results -------------------------------------------------------------------
RESULTS = []


def say(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


def check(ok, what, detail=""):
    """One thing seen to be right or wrong."""
    r = "pass" if ok is True or (ok and ok != "skip") else "FAIL"
    RESULTS.append((r, what, str(detail)[:1500]))
    say(f"[{r}] {what}" + (f" :: {str(detail)[:700]}" if detail != "" else ""))
    return bool(ok)


def skip(what, why):
    RESULTS.append(("skip", what, why))
    say(f"[skip] {what} :: {why}")


def note(what, detail=""):
    RESULTS.append(("note", what, str(detail)[:1500]))
    say(f"[note] {what} :: {str(detail)[:1500]}")


PARTS = []


def part(f):
    """A part of a check: when it breaks, the parts after it still run."""
    PARTS.append(f)
    return f


def too_long():
    """The job would be ended without its log: say what there is, and where it hangs."""
    import faulthandler
    faulthandler.dump_traceback(all_threads=True)
    RESULTS.append(("BROKE", "the whole check took too long", "see where it hangs in the log"))
    try:
        finish()
    finally:
        os._exit(1)


def main():
    import threading
    name = pathlib.Path(sys.argv[0]).stem
    limit = int(os.environ.get("LIVE_MINUTES") or (42 if name.startswith(("win_update", "win_everyone")) else 22))
    if "bench" not in name:
        t = threading.Timer(limit * 60, too_long)
        t.daemon = True
        t.start()
    only, never = [a for a in sys.argv[1:] if not a.startswith("-")], [a[1:] for a in sys.argv[1:] if a.startswith("-")]
    for f in PARTS:
        if only and f.__name__ not in only or f.__name__ in never:
            continue
        say(f"==== {f.__name__}: {(f.__doc__ or '').strip()}")
        try:
            f()
        except Exception as e:
            import traceback
            traceback.print_exc()
            RESULTS.append(("BROKE", f.__name__, repr(e)[:800]))
            try:
                shot(f"broke-{f.__name__}")
            except Exception:
                pass
            if f.__name__ == "begin":
                say("the start broke, so the rest would show nothing")
                break
    Proc.end_all()
    finish()
    sys.exit(1 if any(r[0] in ("FAIL", "BROKE") for r in RESULTS) else 0)


def finish():
    (OUT / "results.json").write_text(json.dumps(RESULTS, indent=1, ensure_ascii=False), encoding="utf-8")
    bad = [r for r in RESULTS if r[0] in ("FAIL", "BROKE")]
    lines = ["| | what | detail |", "|---|---|---|"] + ["| {} | {} | {} |".format(r[0], r[1], r[2].replace("\n", " ").replace("|", "/")[:300]) for r in RESULTS]
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    print("\n===== RESULTS\n" + "\n".join(f"{r[0]:5} {r[1]} :: {r[2][:300]}" for r in RESULTS))
    print(f"===== {sum(r[0] == 'pass' for r in RESULTS)} pass, {len(bad)} fail", flush=True)


# --- programs ------------------------------------------------------------------
class Proc:
    """A program in the background, with what it says in a file under out/."""
    all = []

    def __init__(self, args, log, env=None, cwd=None):
        self.path = OUT / f"{log}.log"
        self.f = open(self.path, "ab")
        # The log may hold an earlier program's words: only its own count.
        self.start = self.path.stat().st_size
        kw = {} if WIN else {"start_new_session": True}
        self.p = subprocess.Popen([str(a) for a in args], stdout=self.f, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, env=env, cwd=cwd, **kw)
        Proc.all.append(self)

    @property
    def pid(self):
        return self.p.pid

    def text(self):
        t = self.path.read_bytes()[self.start:].decode("utf-8", "replace")
        return re.sub(r"\x1b\[[0-9;]*m", "", t)

    def alive(self):
        return self.p.poll() is None

    def wait_for(self, pat, t=20, since=0):
        """Waits for a line; `since`: only what came after that many characters."""
        end = time.time() + t
        while time.time() < end:
            m = re.search(pat, self.text()[since:])
            if m:
                return m
            if not self.alive():
                time.sleep(0.3)
                return re.search(pat, self.text()[since:])
            time.sleep(0.1)
        return None

    def kill(self):
        """Without a chance to tidy up."""
        if self.alive():
            self.p.kill()
            self.p.wait(10)

    def stop(self):
        if self.alive():
            self.p.terminate()
            try:
                self.p.wait(5)
            except subprocess.TimeoutExpired:
                self.kill()

    def done(self, t=60):
        try:
            return self.p.wait(t)
        except subprocess.TimeoutExpired:
            return None

    @classmethod
    def end_all(cls):
        for p in reversed(cls.all):
            try:
                p.kill()
            except Exception:
                pass


def sh(cmd, t=120, env=None, quiet=False):
    """Runs a command (a list, or a shell line) and gives (code, output)."""
    try:
        r = subprocess.run(cmd, shell=isinstance(cmd, str), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=t, env=env, stdin=subprocess.DEVNULL)
        code, out = r.returncode, r.stdout.decode("utf-8", "replace")
    except subprocess.TimeoutExpired as e:
        code, out = None, (e.stdout or b"").decode("utf-8", "replace") + "\n(timed out)"
    out = re.sub(r"\x1b\[[0-9;]*m", "", out).replace("\r\n", "\n")
    if not quiet:
        say(f"$ {cmd if isinstance(cmd, str) else ' '.join(map(str, cmd))} -> {code}\n{out.strip()[:3000]}")
    return code, out


def ps(script, t=120, quiet=False):
    return sh(["powershell", "-NoProfile", "-NonInteractive", "-Command", script], t, quiet=quiet)


APP = None


def app():
    global APP
    if APP is None:
        APP = os.environ.get("LIVE_APP") or find("orbitdesk.exe" if WIN else "orbitdesk")
    return APP


def env_of(name, **more):
    """The surroundings of one copy of the program, with a folder of its own."""
    e = dict(os.environ)
    d = WORK / name
    d.mkdir(parents=True, exist_ok=True)
    e["ORBITDESK_CONFIG_DIR"] = str(d)
    e["ORBITDESK_SERVER"] = f"ws://{SERVER}"
    e["ORBITDESK_RECORDINGS_DIR"] = str(WORK / f"rec-{name}")
    e["RUST_LOG"] = "info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn"
    for k, v in more.items():
        if v is None:
            e.pop(k, None)
        else:
            e[k] = str(v)
    return e


def config(name):
    p = WORK / name / "config.json"
    return json.loads(p.read_text(encoding="utf-8")) if p.exists() else {}


def change_config(name, **kv):
    """Settings of a copy that isn't running."""
    p = WORK / name / "config.json"
    c = json.loads(p.read_text(encoding="utf-8"))
    c.update(kv)
    p.write_text(json.dumps(c), encoding="utf-8")


def cli(name, *args, t=60, quiet=False, **env):
    return sh([app(), *args], t, env_of(name, **env), quiet)


SRV = None


def server(**more):
    global SRV
    e = dict(os.environ, ORBITDESK_DATA=str(WORK / "srv"), ORBITDESK_BIND=SERVER, ORBITDESK_STUN_BIND="off", ORBITDESK_ADMIN_PASSWORD="live-admin-pass-9")
    e.update(more)
    (WORK / "srv").mkdir(exist_ok=True)
    SRV = Proc([find("orbitdeskd.exe" if WIN else "orbitdeskd")], "server", e)
    import urllib.request
    for _ in range(50):
        try:
            urllib.request.urlopen(f"http://{SERVER}/api/health", timeout=2).read()
            say("server up")
            return SRV
        except Exception:
            time.sleep(0.2)
    raise RuntimeError("the server didn't start: " + SRV.text()[-500:])


def lock_lines():
    """The server's log lines about a lock."""
    import sqlite3
    db = next(p for p in (WORK / "srv").iterdir() if p.is_file() and p.read_bytes()[:15] == b"SQLite format 3")
    c = sqlite3.connect(db.resolve().as_uri() + "?mode=ro", uri=True, timeout=10)
    try:
        return c.execute("SELECT id, action, peer_id, detail FROM audit WHERE action LIKE 'lock%' ORDER BY id").fetchall()
    finally:
        c.close()


def quiet_config(name, **kv):
    """First start of a copy: nothing on the local network, no update check, English."""
    c, out = cli(name, "set-password", PW, quiet=True)
    assert c == 0, f"the program doesn't run: {out[-600:]}"
    change_config(name, **{**dict(lan_discovery=False, direct_access=False, check_updates=False, language="en"), **kv})


OLD = None


def old_program():
    """The released 0.1.2, as it came: the package without an installer."""
    global OLD
    if OLD is None:
        import platform, shutil, urllib.request
        f = "windows-x86_64.zip" if WIN else f"macos-{'x86_64' if platform.machine() == 'x86_64' else 'aarch64'}.zip" if MAC else "linux-x86_64.tar.gz"
        d = WORK / "released-012"
        d.mkdir(exist_ok=True)
        z = WORK / f"released-012-{f}"
        urllib.request.urlretrieve(f"https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-{f}", z)
        if MAC:
            sh(["ditto", "-x", "-k", str(z), str(d)], 60)
        else:
            shutil.unpack_archive(z, d)
            if not WIN:
                # What its own package asks for, and the new one doesn't need any more.
                sh("sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends libxkbcommon-x11-0 libxcb1 libvulkan1 libxcb-cursor0 2>&1 | tail -1", 200)
        OLD = str(next(p for p in d.rglob("orbitdesk.exe" if WIN else "orbitdesk") if p.is_file()))
        os.chmod(OLD, 0o755)
    return OLD


def host(name, log=None, wrap=(), args=(), **env):
    """Shares this computer without a window; gives (process, id). With LIVE_HOST_012 it is the released 0.1.2 that does."""
    if not (WORK / name / "config.json").exists():
        quiet_config(name)
    p = Proc([*wrap, old_program() if os.environ.get("LIVE_HOST_012") else app(), "host", *args], log or name, env_of(name, **env))
    m = p.wait_for(r"ID: ([\w -]+?)   one-time", 30)
    if not m:
        raise RuntimeError(f"host {name} has no ID: {p.text()[-800:]}")
    i = re.sub(r"\s", "", m.group(1))
    say(f"host {name} is {i}, pid {p.pid}")
    return p, i


def visitor(name, hid, *args, log=None, pw=PW, **env):
    """A session from the command line, in the background."""
    if not (WORK / name / "config.json").exists():
        quiet_config(name)
    return Proc([app(), "connect", hid, "--password", pw, *args], log or name, env_of(name, **env))


# --- pictures ------------------------------------------------------------------
def shot(name, display=None):
    """The whole screen, as a file under out/."""
    f = OUT / f"{name}.png"
    if WIN:
        from PIL import ImageGrab
        ImageGrab.grab(all_screens=True).save(f)
    elif MAC:
        subprocess.run(["/bin/bash", "-c", f"screencapture -x '{f}'"], check=True)
    else:
        e = dict(os.environ)
        if display:
            e["DISPLAY"] = display
        subprocess.run(["import", "-window", "root", str(f)], env=e, check=True)
    return f


def image(f):
    from PIL import Image
    return Image.open(f).convert("RGB")


def words(f, scale=2, box=None):
    """The words in a picture and where they are: [(word, x, y, w, h)], lines kept in order."""
    from PIL import Image
    im = image(f)
    ox, oy = 0, 0
    if box:
        ox, oy = box[0], box[1]
        im = im.crop(box)
    im = im.convert("L").resize((im.width * scale, im.height * scale), Image.LANCZOS)
    t = WORK / "ocr.png"
    im.save(t)
    found = []
    if MAC and not shutil.which("tesseract"):
        r = subprocess.run([str(WORK / "reads"), str(t)], capture_output=True, timeout=120)
        for line in r.stdout.decode("utf-8", "replace").splitlines():
            n, x, y, w, h, word = line.split("\t", 5)
            found.append((word, ox + int(x) // scale, oy + int(y) // scale, int(w) // scale, int(h) // scale, ((), "0", "0", n)))
        return found
    for extra in ((), ("inv",)):
        if extra:
            from PIL import ImageOps
            ImageOps.invert(im).save(t)
        r = subprocess.run(["tesseract", str(t), "-", "--psm", "11", "tsv"], capture_output=True, timeout=120)
        for line in r.stdout.decode("utf-8", "replace").splitlines()[1:]:
            c = line.split("\t")
            if len(c) == 12 and c[11].strip() and float(c[10]) > 25:
                found.append((c[11].strip(), ox + int(c[6]) // scale, oy + int(c[7]) // scale, int(c[8]) // scale, int(c[9]) // scale, (extra, c[2], c[3], c[4])))
    return found


def text_of(f, **kw):
    return " ".join(w[0] for w in words(f, **kw))


def listed(f, name):
    """Whether an entry stands in its place in the window at the picture's corner: the column at the left, the settings' sections beside it, or the tabs above Home. What the page says doesn't count."""
    for box in ((0, 20, 74, 740), (92, 40, 288, 712), (410, 40, 1108, 88)):
        t = re.sub(r"\W", "", text_of(f, scale=3, box=box)).lower()
        if re.sub(r"\W", "", name).lower() in t:
            return True
    return False


def says_dark(f, phrase, **kw):
    """Whether a picture has these words, also as light ones on dark: what the program says for some seconds."""
    from PIL import ImageOps
    if phrase.lower() in " ".join(text_of(f, **kw).split()).lower():
        return True
    g = pathlib.Path(f).with_suffix(".inverted.png")
    ImageOps.invert(image(f).convert("RGB")).save(g)
    found = phrase.lower() in " ".join(text_of(g, **kw).split()).lower()
    g.unlink()
    return found


def says_soon(w, name, phrase, n=8):
    """Pictures first, one after another, then reading: reading takes longer than the message stays."""
    fs = []
    for i in range(n):
        fs.append(w.shot(f"{name}-{i}"))
        time.sleep(0.5)
    hit = next((i for i, f in enumerate(fs) if says_dark(f, phrase)), None)
    for i, f in enumerate(fs):
        if i != (hit if hit is not None else 2):
            pathlib.Path(f).unlink()
    return hit is not None


def where(f, phrase, nth=0, **kw):
    """The middle of a phrase in a picture, or None."""
    ws = words(f, **kw)
    want = [re.sub(r"\W", "", p).lower() for p in phrase.split()]
    hits = []
    for i in range(len(ws) - len(want) + 1):
        seg = ws[i:i + len(want)]
        if all(re.sub(r"\W", "", s[0]).lower() == w for s, w in zip(seg, want)) and len({s[5] for s in seg}) == 1:
            x0, y0 = min(s[1] for s in seg), min(s[2] for s in seg)
            x1, y1 = max(s[1] + s[3] for s in seg), max(s[2] + s[4] for s in seg)
            hits.append(((x0 + x1) // 2, (y0 + y1) // 2))
    hits = sorted(set(hits), key=lambda p: (p[1], p[0]))
    return hits[nth] if len(hits) > nth else None


def mostly(f, box=None):
    """The mean colour and the spread of a picture."""
    from PIL import ImageStat
    im = image(f)
    if box:
        im = im.crop(box)
    s = ImageStat.Stat(im)
    return tuple(round(v) for v in s.mean), round(sum(s.stddev) / 3, 1)


def until(f, t=10, every=0.2):
    """Waits for `f()` to be true; gives what it gave."""
    end = time.time() + t
    while True:
        r = f()
        if r or time.time() > end:
            return r
        time.sleep(every)
