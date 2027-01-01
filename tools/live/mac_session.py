"""A session with a Mac on the newest build: picture, pointer, keys, clipboard, files both ways, terminal, a tunnel, a message, a recording."""
import unicodedata, urllib.request
from mac import *

H = {}
typed = lambda: (time.sleep(0.4), (WORK / "typed.txt").read_text() if (WORK / "typed.txt").exists() else "")[1]


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/typed.m -o {WORK}/typed")
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--wait", "2", log="v-first")
    v.done(40)
    dismiss(4)
    p = Proc([WORK / "typed", WORK / "typed.txt"], "typed")
    time.sleep(2)
    # By a click on itself: where the .dmg was opened, Finder is in front.
    for _ in range(3):
        ws = [x for x in windows(p.pid) if x[4][2] > 100]
        say("the window to type in:", ws)
        if ws:
            x, y, w, h = ws[0][4]
            click_at(x + w // 2, y + 12)
            click_at(x + w // 2, y + h // 2)
            break
        time.sleep(2)


@part
def picture_and_keys():
    f = OUT / "mac-session-seen.png"
    v = visitor("v", H["id"], "--snapshot", f, "--move", "300,300", "--type", "Plain keys, CAPITALS & signs: {}[]@#%", "--wait", "2", log="v-keys")
    v.done(40)
    shot("mac-session-truth")
    check(f.exists() and mostly(f)[1] > 3, "the picture", (image(f).size, mostly(f)) if f.exists() else v.text()[-300:])
    check("Typed here" in text_of(f), "and it shows the window that is on this Mac", text_of(f)[:200])
    check("Plain keys, CAPITALS & signs: {}[]@#%" in typed(), "keys: letters, capitals and signs", typed())
    v = visitor("v", H["id"], "--type", " Tiếng Việt: đường phố Huế, ß é 日本", "--wait", "2", log="v-keys-vi")
    v.done(40)
    check("Tiếng Việt: đường phố Huế, ß é 日本" in unicodedata.normalize("NFC", typed()), "keys: Vietnamese and other letters", typed())


@part
def clipboard():
    sh("printf before | pbcopy")
    t = "từ người xem " + str(os.getpid())
    v = visitor("v", H["id"], "--clip", t, "--wait", "3", log="v-clip")
    got = until(lambda: sh("LANG=en_US.UTF-8 pbpaste", quiet=True)[1] == t, 12, 0.5)
    v.done(30)
    check(got, "the visitor's clipboard arrives at this Mac", sh("LANG=en_US.UTF-8 pbpaste", quiet=True)[1])
    sh("printf before | pbcopy")
    change_config("host", access_mode="custom", own_perms=dict({k: True for k in ("view", "input", "audio", "file_transfer", "terminal", "tunnel", "camera", "recording", "privacy", "block_input", "actions")}, clipboard=False))
    H["p"].stop()
    H["p"], _ = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--clip", t, "--wait", "4", log="v-clip-off")
    v.done(30)
    check("connected;" in v.text() and sh("pbpaste", quiet=True)[1] == "before", "and without the permission it doesn't", sh("pbpaste", quiet=True)[1])
    change_config("host", access_mode="full")
    H["p"].stop()
    H["p"], _ = host("host", ORBITDESK_TEST_NO_REBOOT="1")


@part
def files_and_the_rest():
    nfc = lambda d: sorted(unicodedata.normalize("NFC", str(x.relative_to(d))) for x in d.rglob("*"))
    src = WORK / "từ đây"
    (src / "trong").mkdir(parents=True, exist_ok=True)
    (src / "trong" / "Số liệu quý.bin").write_bytes(os.urandom(5_000_000))
    (src / "empty").write_bytes(b"")
    there, back = WORK / "there", WORK / "back"
    there.mkdir(exist_ok=True), back.mkdir(exist_ok=True)
    visitor("v", H["id"], "--put", src, "--into", there, log="v-put").done(60)
    same = lambda a, b: nfc(a) == nfc(b) and all(x.read_bytes() == next(y for y in b.rglob("*") if unicodedata.normalize("NFC", y.name) == unicodedata.normalize("NFC", x.name)).read_bytes() for x in a.rglob("*") if x.is_file())
    got = next(iter(there.iterdir()), None)
    check(got and same(src, got), "a folder with Vietnamese names goes to the Mac, whole", nfc(there))
    visitor("v", H["id"], "--get", got, "--into", back, log="v-get").done(60)
    b = next(iter(back.iterdir()), None)
    check(b and same(src, b), "and comes back, whole", nfc(back))
    v = visitor("v", H["id"], "--terminal", f"echo xin-chào-$((6*7)) > {WORK}/term.txt; cat {WORK}/term.txt", "--wait", "3", log="v-term")
    v.done(30)
    check((WORK / "term.txt").exists() and "xin-chào-42" in (WORK / "term.txt").read_text() and "xin-chào-42" in v.text(), "the terminal", v.text()[-300:])
    Proc([sys.executable, "-m", "http.server", "18099", "--bind", "127.0.0.1", "--directory", there], "web")
    v = visitor("v", H["id"], "--forward", "18100:127.0.0.1:18099", "--wait", "12", log="v-forward")

    def page():
        try:
            return urllib.request.urlopen("http://127.0.0.1:18100/", timeout=3).status == 200
        except Exception:
            return False
    check(until(page, 12, 0.5), "a tunnel")
    v.kill()
    v = visitor("v", H["id"], "--record", "--chat", "hello Mac", "--wait", "6", log="v-rec")
    v.done(40)
    cli("v", "recordings")
    recs = [(p.name, p.stat().st_size) for p in (WORK / "rec-v").rglob("*.orbitdesk-rec")]
    check(recs and recs[0][1] > 5000, "a recording is saved", recs)
    note("the message", "hello Mac" in H["p"].text())


if __name__ == "__main__":
    main()
