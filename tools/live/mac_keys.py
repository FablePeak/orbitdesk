"""Keys pressed quickly on macOS: does each one arrive? Digits typed and some taken back, in macOS' own text box, in the released 0.1.2 and in this version."""
import mac_return
from mac import *
import live

live.PARTS[:] = [f for f in live.PARTS if f.__name__ == "begin"]
H = mac_return.H
TYPED = "987654321098765"


def taken_back(how, n):
    if how == "one by one":
        for _ in range(n):
            key("delete", 0.02, True)
    elif how == "slowly":
        for _ in range(n):
            key("delete", 0.25, True)
    elif how == "by System Events":
        sh(["osascript", "-e", f'tell application "System Events"', "-e", f"repeat {n} times", "-e", "key code 51", "-e", "end repeat", "-e", "end tell"], 20, quiet=True)
    else:
        sh(["cliclick", "-w", "20", *["kp:delete"] * n], 20, quiet=True)
    time.sleep(0.8)


def arrow():
    sh(["cliclick", "kd:cmd", "kp:arrow-right", "ku:cmd"], 20, quiet=True)
    time.sleep(0.3)


WAYS = [(a, h) for a in (False, True) for h in ("one by one", "at once", "slowly", "by System Events")]


@part
def macos_own_box():
    got = {}
    for a, how in WAYS:
        for _ in range(3):
            p = subprocess.Popen(["osascript", "-e", 'tell application "System Events" to activate', "-e", 'text returned of (display dialog "keys" default answer "")'], stdout=subprocess.PIPE, text=True)
            time.sleep(2.5)
            type_text(TYPED, 0.5)
            if a:
                arrow()
            taken_back(how, 6)
            key("return", 0.5)
            try:
                got.setdefault((a, how), []).append(len(p.communicate(timeout=10)[0].strip()))
            except subprocess.TimeoutExpired:
                p.kill()
                got.setdefault((a, how), []).append(None)
    check(all(x == 9 for v in got.values() for x in v), "macOS' own box: 15 typed, 6 taken back, 9 left (the check itself works)", got)


def one(which, label):
    name = "keys-" + which
    shutil.rmtree(APPDIR)
    sh(["ditto", H[which], APPDIR], 60)
    quiet_config(name)
    w = Win(name)
    w.front()
    box = w.click_text("Enter Remote ID", wait=0.6)
    got = {}
    for a, how in WAYS:
        for k in range(4):
            type_text(TYPED, 0.5)
            if a:
                arrow()
            taken_back(how, 6)
            f = shot(f"{name}-{'after an arrow ' if a else ''}{how}-{k}".replace(" ", "-"))
            t = text_of(f, box=(box[0] - 60, box[1] - 22, box[0] + 190, box[1] + 22))
            got.setdefault((a, how), []).append(len(re.sub(r"\D", "", t)))
            # Empty again.
            taken_back("by System Events", 20)
    check(all(x == 9 for v in got.values() for x in v), f"{label}: 15 typed, 6 taken back, 9 left", got)
    w.p.stop()


@part
def both():
    one("012", "0.1.2")
    one("new", "this version")


if __name__ == "__main__":
    main()
