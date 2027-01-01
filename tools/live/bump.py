"""Gives the workspace another version number: python bump.py 0.9.90"""
import pathlib, re, sys

new = sys.argv[1]
root = pathlib.Path(__file__).parents[2]
old = re.search(r'\[workspace\.package\]\s*\nversion = "(.*?)"', (root / "Cargo.toml").read_text(encoding="utf-8")).group(1)

def sub(path, pat, to):
    p = root / path
    t, n = re.subn(pat, to, p.read_text(encoding="utf-8"))
    p.write_text(t, encoding="utf-8", newline="\n")
    print(path, n)

v = re.escape(old)
sub("Cargo.toml", f'version = "{v}"', f'version = "{new}"')
for p in root.glob("crates/*/Cargo.toml"):
    sub(p.relative_to(root), f'(path = "[^"]*", version = ")={{0,1}}{v}"', rf'\g<1>{new}"')
sub("crates/orbitdesk/nsh.json", f'"version": "{v}"', f'"version": "{new}"')
sub("Cargo.lock", rf'(name = "(?:orbitdesk[a-z-]*|xtask)"\nversion = "){v}"', rf'\g<1>{new}"')
