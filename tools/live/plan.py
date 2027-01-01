"""Which checks this push runs: the names in tools/live/run.txt (all: every one)."""
import hashlib, json, os, pathlib, subprocess

here = pathlib.Path(__file__).parent
CHECKS = json.loads((here / "checks.json").read_text())
want = [l.split("#")[0].strip() for l in (here / "run.txt").read_text().splitlines()]
want = [w for w in want if w]
on = lambda n: n in want or "all" in want

def pick(kind):
    return [dict(c, sys=kind) for c in CHECKS[kind] if on(c["name"])]

# What the programs are made of: a push that only changes the checks builds nothing.
files = subprocess.run(["git", "ls-files", "-s", "crates", "packaging", "Cargo.toml", "Cargo.lock", "tools/live/build-linux.sh", "tools/live/build-macos.sh",
                        "tools/live/build-windows.sh", "tools/live/bump.py"], capture_output=True, text=True, check=True).stdout
out = {k: json.dumps(pick(k)) for k in ("linux", "windows", "macos", "probes", "bench", "next", "watched", "watchedmac", "release")}
if out["bench"] != "[]" and out["linux"] == "[]":
    # Measuring needs the Linux program as well.
    out["linux"] = json.dumps([dict(CHECKS["linux"][0], sys="linux")])
if (out["next"] != "[]" or out["watched"] != "[]") and out["windows"] == "[]":
    # The update check needs the Windows program as well.
    out["windows"] = json.dumps([dict(CHECKS["windows"][0], sys="windows")])
if (out["watchedmac"] != "[]" or out["release"] != "[]") and out["macos"] == "[]":
    out["macos"] = json.dumps([next(dict(c, sys="macos") for c in CHECKS["macos"] if c["name"] == "mac-start")])
if "build-only" in want:
    for k in ("linux", "windows", "macos"):
        if out[k] == "[]":
            out[k] = json.dumps([dict(CHECKS[k][0], sys=k)])
out["releaserun"] = str(int((here / "release-run.txt").read_text().strip() or 0))
out["build"] = hashlib.sha256(files.encode()).hexdigest()[:20]
with open(os.environ["GITHUB_OUTPUT"], "a") as f:
    for k, v in out.items():
        print(f"{k}={v}", file=f)
        print(k, v)
