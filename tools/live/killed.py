"""What is left on the host's computer when its program is killed in the middle of a session: parts shared by the three systems."""
from live import *


def file_halfway(H, again):
    """A file on its way to the host when the host's program is killed; then the host starts again and the file is sent again."""
    src, into = WORK / "sent" / "big.bin", WORK / "into"
    src.parent.mkdir(exist_ok=True)
    into.mkdir(exist_ok=True)
    with open(src, "wb") as f:
        for i in range(600):
            f.write(os.urandom(1 << 20))
    there = lambda: sorted((p.name, p.stat().st_size) for p in into.iterdir())
    v = visitor("v", H["id"], "--put", src, "--into", into, log="v-half")
    got = until(lambda: any(s > 5_000_000 for _, s in there()), 20, 0.02)
    H["p"].kill()
    left = there()
    if not check(got and not any(s == 600 << 20 for _, s in left), "the host's program is killed while a file arrives", left):
        v.kill()
        return again()
    check("big.bin" not in [n for n, _ in left], "half a file doesn't have the name of a whole one", left)
    v.done(90)
    note("what the visitor says", v.text()[-300:])
    again()
    time.sleep(2)
    note("in the folder after the host starts again", there())
    w = visitor("v", H["id"], "--put", src, "--into", into, log="v-half-again")
    w.done(120)
    check((into / "big.bin").exists() and (into / "big.bin").stat().st_size == 600 << 20, "sent again, it arrives whole", there())
    check(all(n == "big.bin" or n.endswith(".orbitdesk-part") for n, _ in there()), "and nothing else with a name of its own is left in the folder", there())
    note("left behind of the half one", [x for x in there() if x[0] != "big.bin"])
