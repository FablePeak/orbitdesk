"""The packages on systems that have nothing but themselves: the .rpm in Fedora, the .deb in Ubuntu and Debian, each installed with what it says it needs, started with a window, upgraded, removed; the released 0.1.2 beside it. What a program opens only while it runs is in no list of a package."""
import shutil, urllib.request
import live
from live import *
live.PARTS.clear()
IMAGES = {"fedora-40": "registry.fedoraproject.org/fedora:40", "fedora-43": "registry.fedoraproject.org/fedora:43", "ubuntu-24.04": "public.ecr.aws/docker/library/ubuntu:24.04", "debian-13": "public.ecr.aws/docker/library/debian:trixie"}
OLD_ = "https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/"
RUN = r"""
opens() { # <name> <more words>
  rm -rf /tmp/c; ORBITDESK_CONFIG_DIR=/tmp/c ORBITDESK_SERVER=ws://127.0.0.1:1 timeout -s KILL 30 dbus-run-session orbitdesk > /out/$D-$1.log 2>&1 & sleep 14
  import -window root /out/$D-$1.png; pgrep orbitdesk >/dev/null && echo "$1-RUNS" || echo "$1-IS-GONE: $(grep -v '^ *$' /out/$D-$1.log | tail -3 | tr '\n' ' ')"; pkill -9 orbitdesk; sleep 1; }
has() { ldconfig -p | grep -q "$1" && echo "$2 HAS $1" || echo "$2 LACKS $1"; }
"""
FEDORA = r"""
dnf install -y -q /pkg/old.rpm 2>&1 | tail -2; TOOLS="xorg-x11-server-Xvfb ImageMagick mesa-vulkan-drivers mesa-dri-drivers dejavu-sans-fonts procps-ng dbus-daemon"
dnf install -y -q $TOOLS 2>&1 | tail -2
Xvfb :5 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2; export DISPLAY=:5
opens OLD
dnf upgrade -y -q /pkg/one.rpm 2>&1 | tail -2; rpm -q orbitdesk | grep 0.9.80 && echo OVER-THE-OLD-ONE
ldd /usr/bin/orbitdesk | grep "not found" || echo ALL-LIBRARIES
for l in libGLESv2.so.2 libEGL.so.1 libvulkan.so.1 libGL.so.1; do has $l AS-INSTALLED; done
opens NEW
echo "who asks for libGLESv2:"; dnf -q repoquery --whatrequires 'libGLESv2.so.2()(64bit)' --qf '%{name}\n' 2>/dev/null | sort -u | tr '\n' ' '; echo
echo "in the desktop's own group:"; for p in gnome-shell mutter plasma-desktop kwin gtk4 firefox mesa-libEGL libglvnd-egl webkitgtk6.0 webkit2gtk4.1; do dnf -q repoquery --requires --resolve --recursive --qf '%{name}\n' $p 2>/dev/null | grep -qx libglvnd-gles && echo "$p BRINGS libglvnd-gles" || echo "$p BRINGS NOT"; done
dnf install -y -q libglvnd-gles 2>&1 | tail -1
opens WITHGLES
dnf upgrade -y -q /pkg/two.rpm 2>&1 | tail -2; rpm -q orbitdesk | grep 0.9.90 && echo UPGRADED
dnf remove -y -q orbitdesk 2>&1 | tail -2; ls /usr/bin/orbitdesk 2>/dev/null || echo REMOVED
"""
DEBIAN = r"""
export DEBIAN_FRONTEND=noninteractive; apt-get update -qq; I="apt-get install -y -qq --no-install-recommends"
$I /pkg/old.deb 2>&1 | tail -1; $I xvfb imagemagick mesa-vulkan-drivers libgl1-mesa-dri fonts-dejavu-core procps dbus 2>&1 | tail -1
Xvfb :5 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2; export DISPLAY=:5
opens OLD
$I /pkg/one.deb 2>&1 | tail -1; dpkg-query -W orbitdesk | grep 0.9.80 && echo OVER-THE-OLD-ONE
ldd /usr/bin/orbitdesk | grep "not found" || echo ALL-LIBRARIES
for l in libGLESv2.so.2 libEGL.so.1 libvulkan.so.1 libGL.so.1; do has $l AS-INSTALLED; done
opens NEW
apt-cache show libgtk-4-1 | grep ^Depends
$I libgles2 2>&1 | tail -1
opens WITHGLES
$I /pkg/two.deb 2>&1 | tail -1; dpkg-query -W orbitdesk | grep 0.9.90 && echo UPGRADED
apt-get purge -y -qq orbitdesk 2>&1 | tail -1; ls /usr/bin/orbitdesk 2>/dev/null || echo REMOVED
"""


@part
def packages_made():
    sh("sudo apt-get update -qq; sudo apt-get install -y -qq --no-install-recommends rpm | tail -1", 300)
    d = H["d"] = WORK / "pkg"
    d.mkdir()
    only = os.environ.get("ONLY", "fedora|ubuntu|debian")
    if "fedora" in only:
        urllib.request.urlretrieve(OLD_ + "orbitdesk-0.1.2-1.x86_64.rpm", d / "old.rpm")
        for n, v in (("one", "0.9.80"), ("two", "0.9.90")):
            t = WORK / f"rpm-{n}"
            t.mkdir()
            c, out = sh(["cargo", "xtask", "rpm", v, find("orbitdesk"), str(t)], 600, quiet=True)
            check(c == 0, f"the .rpm of {v} is made", "" if c == 0 else out[-300:])
            shutil.copy(next(t.glob("*.rpm")), d / f"{n}.rpm")
    if "ubuntu" in only or "debian" in only:
        urllib.request.urlretrieve(OLD_ + "orbitdesk_0.1.2_amd64.deb", d / "old.deb")
        # The one the build made, with its own list of what it needs; only the version is another.
        t = WORK / "deb"
        sh(["dpkg-deb", "-R", find("*.deb"), str(t)])
        control = t / "DEBIAN/control"
        words_ = control.read_text()
        note("the .deb asks for", re.findall(r"^Depends:.*", words_, re.M))
        for n, v in (("one", "0.9.80"), ("two", "0.9.90")):
            control.write_text(re.sub(r"(?m)^Version:.*", f"Version: {v}", words_))
            c, out = sh(["dpkg-deb", "--root-owner-group", "-b", str(t), str(d / f"{n}.deb")], 300)
            check(c == 0, f"the .deb of {v} is made", "" if c == 0 else out[-300:])


@part
def each_system():
    for name, img in IMAGES.items():
        if not re.match(os.environ.get("ONLY", "."), name):
            continue
        (H["d"] / f"{name}.sh").write_text(f"D={name}\n" + RUN + (FEDORA if "fedora" in name else DEBIAN))
        sh("chmod -R a+rX " + str(WORK), quiet=True)
        c, out = sh(["docker", "run", "--rm", "--init", "-v", f"{H['d']}:/pkg:ro", "-v", f"{OUT}:/out", img, "bash", f"/pkg/{name}.sh"], 420)
        has = lambda w: bool(re.search(rf"^{w}", out, re.M))
        note(f"{name}: libraries it opens while it runs", re.findall(r"^AS-INSTALLED (.*)", out, re.M))
        note(f"{name}: who brings them", re.findall(r"^(\S+ BRINGS.*)|^Depends: (.*)", out, re.M))
        note(f"{name}: 0.1.2", re.findall(r"^OLD-.*", out, re.M))
        check(has("OVER-THE-OLD-ONE"), f"{name}: goes over 0.1.2's package", out[-500:] if not has("OVER-THE-OLD-ONE") else "")
        check(has("ALL-LIBRARIES"), f"{name}: every library it is linked to is there")
        check(has("NEW-RUNS"), f"{name}: installed with what the package asks for, it opens and stays", re.findall(r"^NEW-.*", out, re.M))
        check(has("WITHGLES-RUNS"), f"{name}: with libGLESv2 added, it opens and stays", re.findall(r"^WITHGLES-.*", out, re.M))
        check(has("UPGRADED") and has("REMOVED"), f"{name}: upgraded and removed", (has("UPGRADED"), has("REMOVED")))
    sh(f"sudo chown -R $(id -u) {OUT}", quiet=True)


H = {}
if __name__ == "__main__":
    main()
