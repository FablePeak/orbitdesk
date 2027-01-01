"""One letter typed by the visitor into a Mac: with Orbitdesk's window open, `orbitdesk host` without one, and the service's host; this version and the released 0.1.2. What dies, and what macOS' own crash report says."""
import live
import input_round as R
import held as HE
from held import *
live.PARTS.clear()
REPORTS = pathlib.Path.home() / "Library/Logs/DiagnosticReports"


def reports():
    return set(REPORTS.glob("*rbitdesk*.ips")) if REPORTS.exists() else set()


def told_by(f):
    """What a crash report says: why, in which thread, and where that was."""
    shutil.copy(f, OUT / f.name)
    body = json.loads(f.read_text(errors="replace").split("\n", 1)[1])
    t = next((x for x in body["threads"] if x.get("triggered")), {})
    names = [i.get("name", "?") for i in body["usedImages"]]
    frames = [f"{names[x['imageIndex']]}:{x.get('symbol', hex(x.get('imageOffset', 0)))}" for x in t.get("frames", [])][:14]
    return dict(why=body.get("exception"), end=body.get("termination", {}).get("indicator"), said=body.get("asi"), thread=(t.get("name"), t.get("queue")), where=frames)


@part
def ready():
    note("macOS", sh(["sw_vers"], quiet=True)[1].split())
    HE.begin()
    sh(f"ditto {APPDIR} {WORK}/new.app", 60)


def one(kind, version):
    what = f"{version}, " + dict(window="its window open", command="`orbitdesk host` without a window", by_service="the service's host")[kind]
    before = reports()
    globals_ = dict(window=HE.window, command=HE.command, by_service=HE.by_service)
    globals_[kind]()
    if not check(until(listening, 40, 0.5), f"{what}: the host takes visitors by address"):
        return
    # macOS asks once somebody looks at the screen, and its question takes the keys.
    h = Hands()
    dismiss(5)
    h.do("bye", wait=2)
    h.p.kill()
    h = Hands()
    R.target()
    R.front()
    h.do("key enter down", "key enter up", "text Tiếng Việt", wait=1.5)
    check(R.box() == "\nTiếng Việt", f"{what}: Enter and a text sent as one arrive", repr(R.box()))
    alive = HE.H["alive"]
    check(alive(), f"{what}: it runs (the check itself works)")
    t0 = time.time()
    h.do("key h down", "key h up", wait=0)
    died = until(lambda: not alive(), 4, 0.02)
    note(f"{what}: after the letter it was gone in", f"{time.time() - t0:.2f} s" if died else "it goes on")
    check(not died, f"{what}: one letter, and the program goes on")
    if died:
        shot(f"letter-{version}-{kind}")
        time.sleep(4)
        shot(f"letter-{version}-{kind}-after")
    else:
        for k in "ello":
            h.do(f"key {k} down", f"key {k} up", wait=0.1)
        time.sleep(1)
        check(R.box().endswith("hello"), f"{what}: letters arrive", repr(R.box()))
    new = until(lambda: reports() - before, 15 if died else 2, 1) or set()
    for f in new:
        note(f"{what}: macOS' crash report", json.dumps(told_by(f), ensure_ascii=False)[:2500])
    check(not new, f"{what}: no crash report", [f.name for f in new])
    h.p.kill()
    if kind != "by_service":
        HE.kill()
    let_go()
    sh(["killall", "UserNotificationCenter"], quiet=True)


@part
def this_version():
    for kind in ("window", "command"):
        try:
            one(kind, "0.2.0")
        except Exception as e:
            check(False, f"0.2.0, {kind}: the check ran through", repr(e))


@part
def the_released():
    if os.environ.get("LIVE_NEW"):
        return skip("0.1.2", "seen in mac-letter 164605644025")
    old = pathlib.Path(old_program()).parents[2]
    sh(f"rm -rf {APPDIR}; ditto {old} {APPDIR}; xattr -dr com.apple.quarantine {APPDIR}", 60)
    note("its version", sh(["defaults", "read", str(APPDIR / "Contents/Info"), "CFBundleShortVersionString"], quiet=True)[1].strip())
    for d in ("window", "command"):
        shutil.rmtree(WORK / d, ignore_errors=True)
    for kind in ("window", "command"):
        try:
            one(kind, "0.1.2")
        except Exception as e:
            check(False, f"0.1.2, {kind}: the check ran through", repr(e))
    for d in ("window", "command"):
        shutil.rmtree(WORK / d, ignore_errors=True)
    sh(f"rm -rf {APPDIR}; ditto {WORK}/new.app {APPDIR}", 60)


@part
def the_service():
    stop = HE.service_begin()
    if stop:
        try:
            one("by_service", "0.2.0")
        finally:
            sh(stop, quiet=True)


if __name__ == "__main__":
    main()
