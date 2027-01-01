"""What the Mac program is linked to beside what macOS 14 had: GitHub has no machine with macOS 14 any more. A name it needs and macOS 14's SDK doesn't list would end it at its start there. What is only asked for while it runs (Objective-C's messages) isn't seen by this."""
from mac import *


@part
def names():
    check(install_app(), "installed")
    b = APPDIR / "Contents/MacOS/orbitdesk"
    note("this machine", sh("sw_vers -productVersion", quiet=True)[1].strip())
    note("made for", re.findall(r"(minos|sdk) ([\d.]+)", sh(["otool", "-l", b], 60, quiet=True)[1]))
    sdks = [p for g in ("/Applications/Xcode*.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/*.sdk", "/Library/Developer/CommandLineTools/SDKs/*.sdk") for p in pathlib.Path("/").glob(g.lstrip("/"))]
    note("SDKs here", sorted({f"{p.name} ({json.loads((p / 'SDKSettings.json').read_text())['Version']})" for p in sdks if (p / "SDKSettings.json").exists()}))
    used = {}
    for l in sh(["nm", "-m", "-u", b], 120, quiet=True)[1].splitlines():
        m = re.search(r"\(undefined\) (weak )?external (\S+) \(from ([^)]+)\)", l)
        if m:
            used[m.group(2)] = (m.group(3), bool(m.group(1)))
    check(len(used) > 300, "its names are read (the check itself works)", len(used))
    note("libraries it is linked to", sorted({v[0] for v in used.values()}))
    for want in ("14", "15"):
        sdk = next((p for p in sdks if (p / "SDKSettings.json").exists() and json.loads((p / "SDKSettings.json").read_text())["Version"].split(".")[0] == want), None)
        if not sdk:
            note(f"no SDK of macOS {want} here")
            continue
        has = set()
        for f in [*sdk.glob("usr/lib/**/*.tbd"), *sdk.glob("System/Library/**/*.tbd")]:
            t = f.read_text(errors="replace")
            has.update(re.findall(r"[\w$.]+", t))
        known = lambda s: s in has or (s.startswith(("_OBJC_CLASS_$_", "_OBJC_METACLASS_$_")) and s.split("_$_", 1)[1] in has) or (s.startswith("_OBJC_IVAR_$_") and s.split("_$_", 1)[1] in has)
        gone = {s: v for s, v in used.items() if not known(s)}
        note(f"macOS {want}: {sdk}", f"{len(has)} names")
        check(not [s for s, v in gone.items() if not v[1]], f"macOS {want} has every name the program can't start without", [(s, v[0]) for s, v in gone.items() if not v[1]][:40])
        note(f"macOS {want}: names it can do without, and that are missing there", [(s, v[0]) for s, v in gone.items() if v[1]][:40])


if __name__ == "__main__":
    main()
