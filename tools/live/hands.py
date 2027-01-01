"""A mouse and a keyboard of a person, made in the kernel: `move`, `click`, `type abc` on standard input."""
import sys, time
import evdev
from evdev import ecodes as e

k = evdev.UInput({e.EV_KEY: list(range(1, 120))}, name="Live keyboard")
m = evdev.UInput({e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT], e.EV_REL: [e.REL_X, e.REL_Y]}, name="Live mouse")
way = 1
for line in sys.stdin:
    c, _, rest = line.strip().partition(" ")
    if c == "move":
        for _ in range(8):
            m.write(e.EV_REL, e.REL_X, 12 * way)
            m.write(e.EV_REL, e.REL_Y, 7 * way)
            m.syn()
            time.sleep(0.02)
        way = -way
    elif c == "click":
        for v in (1, 0):
            m.write(e.EV_KEY, e.BTN_LEFT, v)
            m.syn()
            time.sleep(0.05)
    elif c == "type":
        for ch in rest:
            code = getattr(e, "KEY_" + ch.upper())
            for v in (1, 0):
                k.write(e.EV_KEY, code, v)
                k.syn()
                time.sleep(0.03)
