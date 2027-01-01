"""Return in the box for the ID and in the question for the password on macOS: many times, in the released 0.1.2 and in this version, one after the other.
After one that did nothing: which keys the system thinks are held, a second Return, and the button."""
import urllib.request
from mac import *
import live

live.PARTS.clear()
H = {}
FLAGS = """#import <ApplicationServices/ApplicationServices.h>
int main(){ printf("session %llx hid %llx\\n", CGEventSourceFlagsState(kCGEventSourceStateCombinedSessionState), CGEventSourceFlagsState(kCGEventSourceStateHIDSystemState)); return 0; }"""


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    (WORK / "flags.m").write_text(FLAGS)
    sh(["clang", "-framework", "ApplicationServices", WORK / "flags.m", "-o", WORK / "flags"], 60)
    server()
    H["new"] = WORK / "app-new.app"
    sh(["ditto", APPDIR, H["new"]], 60)
    z = WORK / "012.zip"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-macos-aarch64.zip", z)
    d = WORK / "app-012"
    sh(["ditto", "-x", "-k", z, d], 60)
    H["012"] = next(d.glob("*.app"))
    H["id"] = host("host")[1]
    quiet_config("asked")


def seen(phrase, t):
    """Anywhere on the screen: 0.1.2 may ask in a window of its own."""
    return until(lambda: where(shot("look"), phrase), t, 0.3) if t else where(shot("look"), phrase)


def one(which, label, n, **cfg):
    name = "ret-" + re.sub(r"[^a-z0-9]+", "-", label)
    shutil.rmtree(APPDIR)
    sh(["ditto", H[which], APPDIR], 60)
    quiet_config(name, **cfg)
    w = Win(name)
    ids, pws, more = [], [], []
    for k in range(n):
        w.front()
        if which == "new":
            w.click_text("Home", wait=0.8, must=False)
        if k == 0:
            box = w.click_text("Enter Remote ID", wait=0.4)
        else:
            click_at(*box, 0.4)
            sh(["cliclick", "kd:cmd", "kp:arrow-right", "ku:cmd"], 20, quiet=True)
            for _ in range(11):
                key("delete", 0.02)
        type_text(H["id"], wait=0.6 + 0.3 * (k % 5))
        key("return", 0.3)
        hit = bool(seen("Password Required", 6))
        ids.append(hit)
        if not hit:
            shot(f"{name}-nothing-{k}")
            held = sh([WORK / "flags"], quiet=True)[1].strip()
            key("return", 0.3)
            again = bool(seen("Password Required", 5))
            button = None
            if not again:
                w.click_text("Connect", wait=0.5, must=False)
                button = bool(seen("Password Required", 5))
            more.append((k, held, "again: " + str(again), "button: " + str(button)))
        if seen("Password Required", 1):
            # A wrong one: the question comes back and says so. Not each time: the host stops somebody who guesses.
            if k % 7 == 3:
                type_text("wrong" + str(k), wait=0.6)
                key("return", 0.5)
                said = bool(until(lambda: seen("Wrong password", 0), 6, 0.3))
                pws.append(said)
                if not said:
                    shot(f"{name}-password-{k}")
            c = seen("Cancel", 2)
            if c:
                click_at(*c, 0.8)
        else:
            break
    note(f"{label}: after a Return that did nothing", more)
    check(all(ids), f"{label}: Return in the box for the ID connects, {n} times", (sum(ids), len(ids)))
    check(all(pws), f"{label}: Return in the question for the password sends it", (sum(pws), len(pws)))
    shot(f"{name}-end")
    w.p.stop()


@part
def both():
    for r in (1, 2):
        one("012", f"0.1.2, {r}", 15)
        one("new", f"this version, {r}", 15)
    one("new", "this version without the plate", 15, scene="off")


if __name__ == "__main__":
    main()
