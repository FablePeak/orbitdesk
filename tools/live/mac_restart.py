"""Row 66 on a Mac: "Restart" for real. The machine may be gone afterwards, so what there is is kept from outside every few seconds (see on-macos-watched).
One way each: the window open (+window), put away in the menu bar (+away), the service of the person signed in (+agent), started as an app without a window (+host), the command `orbitdesk host`
as README has it (+plain), and the same request with nothing of ours running (+control)."""
from mac import *

H = {}
WAY, sys.argv = (sys.argv[1:] or ["+window"])[0].lstrip("+"), sys.argv[:1]
ASKS = ("UserNotificationCenter", "CoreServicesUIAgent", "universalAccessAuthWarn", "loginwindow")


def service():
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    own = lambda *a: sh([app(), *a], 60, e)
    own("set-password", PW)
    d = pathlib.Path(re.search(r"(/[^\n]*orbitdesk[^\n]*)", sh("ls -d ~/Library/Application\\ Support/*rbitdesk* ~/.config/orbitdesk 2>/dev/null", quiet=True)[1]).group(1))
    c = json.loads((d / "config.json").read_text())
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
    (d / "config.json").write_text(json.dumps(c))
    check(own("service", "install")[0] == 0, "service install")
    return until(lambda: json.loads((d / "config.json").read_text()).get("last_id"), 30, 1)


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    if WAY in ("window", "away"):
        w = H["w"] = Win("host")
        H["id"] = until(lambda: config("host").get("last_id"), 30, 1)
    elif WAY == "agent":
        H["id"] = service()
    elif WAY == "host":
        H["p"], H["id"] = host("host")
    elif WAY == "plain":
        quiet_config("host")
        H["p"] = Proc([app(), "host"], "host-plain", env_of("host"))
        H["id"] = until(lambda: config("host").get("last_id"), 30, 1)
    if WAY != "control":
        # macOS' question about seeing the screen, answered as the person at the Mac does the first time.
        time.sleep(4)
        v = visitor("v", H["id"], "--wait", "12", log="v-first")
        time.sleep(5)
        note("answered with Allow", dismiss(6))
        v.done(40)
        check("connected;" in v.text(), "a session before it", v.text()[-500:])
    if WAY == "away":
        sh(["osascript", "-e", f'tell application "System Events" to click (first button of window 1 of (first process whose unix id is {w.p.pid}) whose subrole is "AXCloseButton")'], 20)
        time.sleep(2)
        check(not w.me(), "the window is put away in the menu bar", windows(w.p.pid))


@part
def restart():
    say("READY")
    time.sleep(8)
    shot("mac-restart-before")
    note("the programs macOS knows before", sh("lsappinfo list | grep -E '^ *[0-9]+\\)' | cut -c1-60", quiet=True)[1])
    say("now the restart is asked for, at", time.strftime("%H:%M:%S"))
    at = time.time()
    if WAY == "control":
        say(sh(["osascript", "-e", 'tell application "System Events" to restart'], 60))
        v = None
    else:
        v = visitor("v", H["id"], "--action", "restart", "--wait", "100")
    for n in range(30):
        time.sleep(3)
        shot(f"mac-restart-{n:02}")
        ws = [(w[2], w[3], w[4]) for w in windows() if w[2] in ASKS and w[4][2] > 150]
        note(f"{time.time() - at:.0f} s after: still here", (ws, [l for l in v.text().splitlines() if "Restart" in l or "closed" in l] if v else ""))
    f = shot("mac-restart-last")
    check(False, "the Mac restarts without anybody at it (this line is only there when it hasn't)", (text_of(f)[:600], sh("uptime", quiet=True)[1]))


if __name__ == "__main__":
    main()
