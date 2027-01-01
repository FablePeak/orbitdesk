"""The packaged program on Linux: installs, starts, every page in light and dark, a session each way."""
from live import *
import x11
from x11 import *

packages(*BASE)


@part
def package():
    """The Debian package with only what it says it needs."""
    sh("dpkg -I $(ls prog/*/dist/*.deb prog/dist/*.deb 2>/dev/null | head -1)")
    check(install_app(), "the .deb installs with what it depends on")
    check(sh("/usr/bin/orbitdesk help")[0] == 0, "the installed program runs")
    server()


@part
def pages():
    d = xvfb(31)
    for theme in ("light", "dark"):
        quiet_config(f"a-{theme}", theme=theme)
        w = Win(f"a-{theme}", d)
        note("window", w.geo())
        W, H = w.geo()[2:]
        w.shot(f"page-{theme}-home")
        for n, (x, y) in {"sessions": (36, 159), "files": (36, 219), "incoming": (36, 274), "settings": (36, H - 101), "account": (36, H - 41)}.items():
            w.click(x, y, wait=1.2)
            w.shot(f"page-{theme}-{n}")
        say(w.p.text()[-1500:])
        w.p.stop()


@part
def appimage():
    """The AppImage starts as well."""
    a = find("*.AppImage")
    d = xvfb(32)
    e = env_of("img", DISPLAY=d, APPIMAGE_EXTRACT_AND_RUN="1")
    p = Proc([a], "appimage", e)
    time.sleep(8)
    f = shot("appimage", d)
    check(p.alive() and "Orbitdesk" in on(d, "xdotool search --onlyvisible --name Orbitdesk getwindowname")[1], "the AppImage opens its window", p.text()[-300:])
    p.stop()


if __name__ == "__main__":
    main()
