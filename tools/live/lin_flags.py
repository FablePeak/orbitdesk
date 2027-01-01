"""What an organization hides in the program's windows, each looked for before and after: the words (or the bar's width) that are there without the setting and gone with it. And a command that changes the settings beside the running program."""
import lin_rules as R
import live
from live import *
import x11
from x11 import *

live.PARTS.clear()
H = {}
UID = os.getuid()
BUS = dict(XDG_RUNTIME_DIR=f"/run/user/{UID}", DBUS_SESSION_BUS_ADDRESS=f"unix:path=/run/user/{UID}/bus")


@part
def begin():
    check(install_app(), "installed")
    server()
    H["a"] = R.Admin()
    H["d"] = xvfb(95)
    on(H["d"], "xsetroot -solid '#306090'")
    H["p"], H["id"] = host("host", DISPLAY=H["d"])
    cli("w", "book", "add", "123456789", "--name", "Somebody", quiet=True)
    H["w"] = Win("w", xvfb(96, "1300x900"), **BUS)


def says(name):
    return re.sub(r"\s+", " ", text_of(H["w"].shot(name)))


def settings(section=None):
    w = H["w"]
    w.home()
    w.click(36, w.geo()[3] - 101, wait=1.2)
    if section:
        w.click_text(section, wait=1.2, must=False, t=3)


def more():
    H["w"].home()
    H["w"].more_ways()


def own():
    H["w"].home()
    H["w"].click(360, 311, wait=1)


def sign_in():
    H["w"].home()
    H["w"].click(36, H["w"].geo()[3] - 41, wait=1.2)


@part
def outside_a_session():
    """Home, Settings, Sign in: one setting after the other."""
    w = H["w"]
    for flag, page, phrase in (
            ("disable-ab", w.home, "Address book"), ("disable-discovery-panel", w.home, "Discovered"),
            ("hide-toolbar-tcp-tunneling", more, "TCP tunneling"), ("hide-toolbar-terminal", more, "Terminal"), ("hide-toolbar-view-camera", more, "View camera"),
            ("disable-change-id", own, "Change ID"), ("hide-account-password-login", sign_in, "password"),
            ("hide-security-settings", settings, "Security"), ("hide-network-settings", settings, "Network"), ("hide-general-settings", settings, "General"),
            ("disable-account", settings, "Account"), ("hide-proxy-settings", lambda: settings("Network"), "Proxy"), ("hide-server-settings", lambda: settings("Network"), "Relay server")):
        got = []
        for v in (None, "Y"):
            H["a"].rule(**({"options": f"{flag}={v}"} if v else {}))
            page()
            time.sleep(0.5)
            # Without the line that names the setting itself, and the sections in their own column.
            t = says(f"flag-{flag}-{v or 'none'}").replace(flag, "")
            section = flag in ("hide-security-settings", "hide-network-settings", "hide-general-settings", "disable-account")
            got.append(listed(OUT / f"flag-{flag}-{v or 'none'}.png", phrase) if section else phrase.lower() in t.lower())
            w.key("Escape")
        check(got == [True, False], f"{flag}: \"{phrase}\" is there without it and gone with it", got)
    H["a"].rule()


@part
def in_a_session():
    w = H["w"]
    w.connect(H["id"])

    def bar():
        """How wide the bar with the buttons is."""
        w.hover(600, 300)
        im = image(w.shot("look")).convert("RGB")
        gx, gy, gw, gh = w.geo()
        xs = [x for x in range(gx + 80, gx + gw - 5) if all(c > 225 for c in im.getpixel((x, gy + 74)))]
        return max(xs) - min(xs) if xs else 0
    for flag in ("hide-toolbar-display-settings", "hide-toolbar-keyboard-settings", "hide-toolbar-voice-call", "hide-recording-button"):
        got = []
        for v in (None, "Y"):
            H["a"].rule(**({"options": f"{flag}={v}"} if v else {}))
            time.sleep(0.5)
            got.append(bar())
            w.shot(f"flag-{flag}-{v or 'none'}")
        check(got[0] and 30 < got[0] - got[1] < 60, f"{flag}: the bar has one button less", got)
    for flag, phrase in (("hide-toolbar-os-password", "OS password"), ("hide-toolbar-send-clipboard-keystrokes", "clipboard keystrokes"), ("hide-toolbar-screenshot", "screenshot"), ("hide-toolbar-switch-sides", "Switch sides"), ("hide-toolbar-tcp-tunneling", "TCP tunneling")):
        got = []
        for v in (None, "Y"):
            H["a"].rule(**({"options": f"{flag}={v}"} if v else {}))
            w.tool("actions", wait=1)
            got.append(phrase.lower() in says(f"flag-{flag}-{v or 'none'}").lower())
            w.key("Escape")
        check(got == [True, False], f"{flag}: \"{phrase}\" is in the actions without it and gone with it", got)
    H["a"].rule()
    w.tool("disconnect")


@part
def the_icon():
    """hide-tray: the icon in the panel."""
    w = H["w"]

    def icon():
        return f"StatusNotifierItem-{w.p.pid}-" in sh("gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus --method org.freedesktop.DBus.ListNames", 10, dict(os.environ, **BUS), True)[1]
    got = [icon()]
    H["a"].rule(options="hide-tray=Y")
    time.sleep(1)
    got.append(icon())
    H["a"].rule()
    time.sleep(1)
    got.append(icon())
    check(got == [True, False, True], "hide-tray: the icon is there, goes, and comes back", got)


@part
def settings_as_a_whole():
    """disable-settings: no page of settings at all."""
    H["a"].rule(options="disable-settings=Y")
    settings()
    t = says("flag-disable-settings")
    check("Theme" not in t and "Language" not in t, "disable-settings: no settings to be changed are shown", t[:300])
    H["a"].rule()


@part
def a_command_beside_the_running_program():
    """set-password while the window is open: does it hold, or does the program write its own settings over it?"""
    w = H["w"]
    a = config("w").get("permanent")
    c, out = cli("w", "set-password", "another-long-pass-7")
    b = config("w").get("permanent")
    check(b and b != a, "set-password beside the running program: written to the settings file", out[-200:])
    i = config("w").get("last_id")
    tried = {}
    for k, pw in (("old", PW), ("new", "another-long-pass-7")):
        v = visitor("v", i, "--wait", "1", log=f"v-beside-{k}", pw=pw)
        v.done(20)
        tried[k] = "connected;" in v.text()
    check(tried == dict(old=False, new=True), "and the running program takes it: only the new password lets in", tried)
    was = config("w").get("theme")
    settings()
    w.click_text("Dark", wait=1.5, must=False)
    if config("w").get("theme") == was:
        w.click_text("Light", wait=1.5, must=False)
    check(config("w").get("theme") != was, "a setting is changed in the window (the check itself works)", was)
    check(config("w").get("permanent") == b, "the password set by the command is still in the settings file", "the program wrote its own old one back" if config("w").get("permanent") == a else config("w").get("permanent") == b)


if __name__ == "__main__":
    main()
