"""Row 66 on a Mac: "Restart" for real. The machine may be gone afterwards, so what there is is kept from outside."""
from mac import *

H = {}
WAY, sys.argv = sys.argv[1:], sys.argv[:1]


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    H["p"], H["id"] = host("host")


@part
def restart():
    if "+alone" in WAY:
        # Nobody at the Mac answers anything. Is it gone within two minutes? Then it restarted unasked; else the pictures say why not.
        say("READY")
        time.sleep(10)
        shot("mac-restart-before")
        say("now the restart is asked for, at", time.strftime("%H:%M:%S"))
        v = visitor("v", H["id"], "--action", "restart", "--wait", "60")
        for n in range(3):
            time.sleep(2)
            shot(f"mac-restart-early-{n}")
        for n in range(8):
            time.sleep(10)
            shot(f"mac-restart-alone-{n}")
            note(f"{15 * (n + 1)} s after: still here", ([w[2] for w in windows() if w[2] in ("UserNotificationCenter", "CoreServicesUIAgent", "universalAccessAuthWarn") and w[4][2] > 150], [l for l in v.text().splitlines() if "Restart" in l]))
        check(False, "the Mac restarts without anybody at it (this line is only there when it hasn't)", sh("uptime", quiet=True)[1])
        return
    v = visitor("v", H["id"], "--action", "restart", "--wait", "25")
    time.sleep(6)
    shot("mac-restart-6-s")
    asks = [w[2] for w in windows() if w[2] in ("UserNotificationCenter", "CoreServicesUIAgent", "universalAccessAuthWarn") and w[4][2] > 150]
    check(not asks, "macOS asks nobody at the Mac before it restarts", asks)
    v.done(60)
    note("what the visitor is told while nobody answers", [l for l in v.text().splitlines() if "Restart" in l])
    n = dismiss(6)
    note("answered with Allow", n)
    time.sleep(3)
    v = visitor("v", H["id"], "--action", "restart", "--wait", "15", log="v-2")
    time.sleep(8)
    shot("mac-restart-again")
    v.done(60)
    note("asked again", [l for l in v.text().splitlines() if "Restart" in l])
    time.sleep(45)
    check(False, "the Mac restarts (this line is only there when it hasn't)", sh("uptime", quiet=True)[1])


if __name__ == "__main__":
    main()
