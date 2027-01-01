"""The .rpm in Fedora: installed by dnf with what it says it needs, started, upgraded, removed."""
import live
from live import *
live.PARTS.clear()
IMG = "registry.fedoraproject.org/fedora:40"


@part
def fedora():
    sh("sudo apt-get update -qq; sudo apt-get install -y -qq --no-install-recommends rpm | tail -1", 300)
    b = find("orbitdesk")
    d = WORK / "rpm"
    d.mkdir()
    ver = (ROOT / "prog").rglob("version")
    for v in ("0.9.80", "0.9.90"):
        c, out = sh(["cargo", "xtask", "rpm", v, b, str(d)], 600)
        check(c == 0, f"the .rpm of {v} is made", out[-300:])
    sh("chmod -R a+rX " + str(WORK), quiet=True)
    (d / "in.sh").write_text(r"""set -x
dnf install -y -q /rpm/orbitdesk-0.9.80-1.x86_64.rpm 2>&1 | tail -5
rpm -q orbitdesk && echo ONE-IS-IN
rpm -q --requires orbitdesk | sort -u | head -60
ldd /usr/bin/orbitdesk | grep "not found" || echo ALL-LIBRARIES
ls -l /usr/share/applications | grep -i orbitdesk && echo HAS-AN-ENTRY
dnf install -y -q xorg-x11-server-Xvfb ImageMagick mesa-vulkan-drivers mesa-dri-drivers dejavu-sans-fonts procps-ng 2>&1 | tail -3
Xvfb :5 -screen 0 1280x800x24 & sleep 2
export DISPLAY=:5 ORBITDESK_CONFIG_DIR=/tmp/c ORBITDESK_SERVER=ws://127.0.0.1:1
orbitdesk help | head -3
timeout 25 orbitdesk > /out/rpm-app.log 2>&1 & sleep 15; import -window root /out/rpm-window.png; pgrep -x orbitdesk && echo IT-RUNS
dnf upgrade -y -q /rpm/orbitdesk-0.9.90-1.x86_64.rpm 2>&1 | tail -5
rpm -q orbitdesk | grep 0.9.90 && echo UPGRADED
dnf remove -y -q orbitdesk 2>&1 | tail -3
sleep 2; pgrep -x orbitdesk || echo NONE-RUNS
ls /usr/bin/orbitdesk 2>/dev/null || echo REMOVED
find / -xdev -iname '*orbitdesk*' -not -path '/proc/*' -not -path '/rpm/*' -not -path '/out/*' 2>/dev/null
""")
    c, out = sh(["docker", "run", "--rm", "-v", f"{d}:/rpm:ro", "-v", f"{OUT}:/out", IMG, "bash", "/rpm/in.sh"], 900)
    for w, what in (("ONE-IS-IN", "dnf installs it"), ("ALL-LIBRARIES", "every library it needs is there"), ("HAS-AN-ENTRY", "it has an entry in the menu"), ("IT-RUNS", "it runs"), ("UPGRADED", "dnf upgrades it"), ("NONE-RUNS", "removing it ends the program"), ("REMOVED", "dnf removes it")):
        check(re.search(rf"^{w}", out, re.M), f"Fedora 40: {what}", out[-900:] if not re.search(rf"^{w}", out, re.M) else "")
    sh(f"sudo chown -R $(id -u) {OUT}", quiet=True)


if __name__ == "__main__":
    main()
