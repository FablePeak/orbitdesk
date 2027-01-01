"""UDP hole punching: two computers behind two routers of their own, each hiding what is behind it, and the server on the net between them. Does the session go straight from one to the other, and by the relay when it can't?"""
from live import *
import live
import x11
from x11 import *

packages(*BASE, "iptables", "iproute2", "conntrack")
H = {}
NET = "203.0.113."


def ns(name, cmd, quiet=True):
    return sh(f"sudo ip netns exec {name} {cmd}", 30, quiet=quiet)


@part
def begin():
    check(install_app(), "installed")
    sh("sudo ip link add wan type bridge; sudo ip addr add 203.0.113.1/24 dev wan; sudo ip link set wan up; sudo sysctl -qw net.ipv4.ip_forward=1; sudo iptables -I FORWARD -j ACCEPT")
    for k, side in enumerate(("host", "vis"), 1):
        r, c = f"r{side}", f"c{side}"
        sh(f"""set -e; sudo ip netns add {r}; sudo ip netns add {c}
sudo ip link add w{side} type veth peer name wan0 netns {r}; sudo ip link set w{side} master wan up
sudo ip netns exec {r} ip link add lan0 type veth peer name eth0 netns {c}
sudo ip netns exec {r} sh -c 'ip link set lo up; ip addr add {NET}{k + 1}/24 dev wan0; ip link set wan0 up; ip addr add 10.{k}.0.1/24 dev lan0; ip link set lan0 up; sysctl -qw net.ipv4.ip_forward=1; iptables -t nat -A POSTROUTING -o wan0 -j MASQUERADE; iptables -A FORWARD -i wan0 -m state --state NEW -j DROP; iptables -A INPUT -i wan0 -m state --state NEW -j DROP'
sudo ip netns exec {c} sh -c 'ip link set lo up; ip addr add 10.{k}.0.2/24 dev eth0; ip link set eth0 up; ip route add default via 10.{k}.0.1'""")
    a = ns("chost", "ping -c1 -W2 203.0.113.1")[0] == 0 and ns("cvis", "ping -c1 -W2 203.0.113.1")[0] == 0
    b = ns("cvis", "ping -c1 -W2 10.1.0.2")[0] != 0
    check(a and b, "both reach the server, neither reaches the other (the check itself works)", (a, b))
    live.SERVER = "203.0.113.1:9810"
    globals()["SERVER"] = live.SERVER
    server(ORBITDESK_STUN_BIND="203.0.113.1:21800")
    H["d"] = xvfb(95)
    on(H["d"], "xsetroot -solid '#30a060'")


def inside(name):
    return ["sudo", "-E", "ip", "netns", "exec", name, "sudo", "-E", "-u", os.environ.get("USER") or "runner", "env", f"PATH={os.environ['PATH']}"]


def go(what, **kv):
    for n in ("host", "v"):
        if not (WORK / n / "config.json").exists():
            quiet_config(n)
    change_config("host", **{"punch": True, **kv.get("host", {})})
    change_config("v", **{"punch": True, **kv.get("v", {})})
    p, i = host("host", wrap=inside("chost"), DISPLAY=H["d"])
    f = OUT / f"punch-{what}.png"
    f.unlink(missing_ok=True)
    since = len(p.text())
    ns("rvis", "conntrack -F")
    v = Proc([*inside("cvis"), app(), "connect", i, "--password", PW, "--snapshot", str(f), "--wait", "6"], f"v-{what}", env_of("v"))
    v.wait_for("frame 1:", 40)
    time.sleep(2)
    flows = ns("rvis", "conntrack -L -p udp")[1]
    t0 = {s: int(ns(s, f"cat /sys/class/net/wan0/statistics/rx_bytes")[1] or 0) for s in ("rhost", "rvis")}
    v.done(40)
    a = re.findall(r"direct path[^\n]*|no direct path[^\n]*", v.text()), re.findall(r"direct path[^\n]*", p.text()[since:])
    straight = bool(re.search(rf"dst={re.escape(NET)}2 ", flows)) and "ASSURED" in flows
    sh(f"sudo pkill -f 'orbitdesk host'", quiet=True)
    p.done(10)
    return f.exists(), a, straight, v, flows[-500:]


@part
def straight():
    """Several times: who knocks first is chance. The routers drop what nobody asked for, as those at home do."""
    for n in range(6):
        ok, said, flow, v, flows = go(f"on-{n}")
        check(ok and any("hole punching" in x for x in said[0]) and any("hole punching" in x for x in said[1]) and flow, f"both behind routers, time {n + 1}: the session goes straight from one to the other", (said, flows if not flow else "", v.text()[-200:] if not ok else ""))
    # A router that answers such a knock itself and keeps it in mind, as a bare Linux one does.
    for r in ("rhost", "rvis"):
        ns(r, "iptables -D INPUT -i wan0 -m state --state NEW -j DROP")
    n = 0
    for k in range(4):
        ok, said, flow, v, flows = go(f"bare-{k}")
        n += bool(flow)
        check(ok, f"routers that answer themselves, time {k + 1}: a session, straight or by the relay", said)
    note("of four times straight there", n)
    for r in ("rhost", "rvis"):
        ns(r, "iptables -A INPUT -i wan0 -m state --state NEW -j DROP")


@part
def switched_off():
    for who in ("v", "host"):
        ok, said, flow, v, flows = go(f"off-{who}", **{who: dict(punch=False)})
        check(ok and not any("hole punching" in x for x in said[0]) and not flow, f"hole punching off at the {'visitor' if who == 'v' else 'host'}: a session, and none of it straight", (said, flows if flow else "", v.text()[-200:] if not ok else ""))


@part
def not_possible():
    """A router that lets no UDP through but the question to the server."""
    ns("rvis", "iptables -I FORWARD -p udp ! --dport 21800 -j DROP")
    ok, said, flow, v, flows = go("blocked")
    check(ok, "no way through: the relay takes over", (said, v.text()[-300:] if not ok else ""))
    ns("rvis", "iptables -D FORWARD -p udp ! --dport 21800 -j DROP")


@part
def always_by_the_relay():
    """ORBITDESK_ALWAYS_USE_RELAY=Y at the server: what went straight a moment ago doesn't."""
    ok, said, flow, v, flows = go("before-relay")
    check(ok and flow, "without it the session goes straight (the check itself works)", (said, flows if not flow else ""))
    live.SRV.stop()
    time.sleep(1)
    server(ORBITDESK_STUN_BIND="203.0.113.1:21800", ORBITDESK_ALWAYS_USE_RELAY="Y")
    for n in range(3):
        ok, said, flow, v, flows = go(f"relay-{n}")
        check(ok and not said[0] and not any("hole punching" in x for x in said[1]) and not flow, f"ORBITDESK_ALWAYS_USE_RELAY, time {n + 1}: a session, and none of it straight", (said, flows if flow else "", v.text()[-300:] if not ok else ""))
    say(live.SRV.text()[:1500])
    c, out = sh([find("orbitdeskd"), "doctor"], 30, dict(os.environ, ORBITDESK_DATA=str(WORK / "srv"), ORBITDESK_BIND=SERVER, ORBITDESK_ALWAYS_USE_RELAY="Y"))
    check("every session goes through a relay" in out, "doctor says so", out[-500:])


if __name__ == "__main__":
    main()
