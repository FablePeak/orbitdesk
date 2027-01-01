"""Row 64 on Windows without any sound device: calling, refusing, answering and hanging up, and what is said."""
from win32 import *

H = {}


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    ps("Get-PnpDevice -Class AudioEndpoint,MEDIA -ErrorAction SilentlyContinue | Format-Table Status, Class, FriendlyName; Get-Service Audiosrv | Format-List Status")
    H["A"] = Win("voice-host")
    until(lambda: config("voice-host").get("last_id"), 20)
    quiet_config("voice-visitor", default_password=PW)
    H["B"] = Win("voice-visitor", x=780, y=300)
    check(H["B"].connect(config("voice-host")["last_id"]), "connected")
    time.sleep(2)


def connection():
    """The host's small window about its visitor."""
    w = next((x for x in windows(H["A"].p.pid) if "Connection" in x[3]), None)
    if w:
        send(key_event(0x87), key_event(0x87, flags=2))
        u.SetWindowPos(w[0], W.HWND(-1), 0, 0, 0, 0, 0x1)
        time.sleep(0.6)
        r = W.RECT()
        u.GetWindowRect(w[0], C.byref(r))
        return r.left, max(r.top, 0), r.right, r.bottom
    return None


def words_of(box, name):
    return text_of(shot(name), box=box)


def button(b, word):
    """Where a button of the question is: its words on colour are missed by the reader of words, the question beside them isn't."""
    f = shot("look")
    p = where(f, word, box=b)
    q = where(f, "Wants a", box=b)
    return p or (q and (q[0] + (95 if word == "Answer" else 190), q[1] + 17))


@part
def refused():
    B = H["B"]
    B.front()
    B.tool("call", wait=1.5)
    shot("winvoice-calling")
    b = connection()
    t = words_of(b, "winvoice-asked") if b else ""
    if not check(b and ("Decline" in t or "Answer" in t or "call" in t.lower()), "the person at the host is asked", t[:300] or [x[2:5] for x in windows(H["A"].p.pid)]):
        return
    p = button(b, "Decline")
    check(p, "there is Decline", t[:300])
    if p:
        click_at(*p, wait=1)
    shot("winvoice-declined")
    B.front()
    t = B.says()
    check("ended" in t or "declin" in t.lower(), "the visitor is told", t[:400])


@part
def answered_without_devices():
    B = H["B"]
    time.sleep(3)
    B.front()
    B.tool("call", wait=1.5)
    b = connection()
    p = b and button(b, "Answer")
    if not check(p, "asked again, there is Answer", words_of(b, "winvoice-again") if b else "no window"):
        return
    click_at(*p, wait=1.2)
    f = shot("winvoice-answered")
    a, v = text_of(f, box=connection()), None
    B.front()
    v = B.says()
    shot("winvoice-answered-visitor")
    check(re.search(r"no sound|no microphone|can't", (a + v).replace("’", "'"), re.I) or says_dark(f, "no sound output"), "answered without a sound device: it is said", (a[:300], v[:300]))
    say(H["A"].p.text()[-600:], H["B"].p.text()[-600:])
    time.sleep(1)
    b = connection()
    shot("winvoice-on-host")
    p = b and where(shot("look"), "Hang up", box=b)
    note("the call is still shown as on at the host", bool(p))
    if p:
        click_at(*p, wait=1.5)
        check(not where(shot("look"), "Hang up", box=connection()), "the host hangs up")
    B.front()
    shot("winvoice-over")
    check(B.p.alive() and H["A"].p.alive() and not B.sees("Calling", 1), "both programs go on, no call is left")
    B.p.stop()
    H["A"].p.stop()


if __name__ == "__main__":
    main()
