"""What macOS itself does with keys and single letters under other keyboard layouts, without Orbitdesk: the measure for what a visitor's keys do there."""
from live import *
live_ = WORK / "typed.txt"
L, P = WORK / "layout", WORK / "press"
H = {}


@part
def begin():
    note("macOS", sh(["sw_vers", "-productVersion"], quiet=True)[1].strip())
    for f, out, fw in (("typed.m", WORK / "typed", "-framework Cocoa"), ("layout.m", L, "-framework Carbon -framework Foundation"), ("press.m", P, "-framework Carbon -framework Cocoa")):
        c, o = sh(f"clang -fobjc-arc {fw} {ROOT}/tools/live/{f} -o {out}")
        check(c == 0, f"{f} is built", o[-400:])
    H["us"] = sh([str(L)], quiet=True)[1].strip()


def got(*what):
    """What is in an empty text box after these keys."""
    if H.get("t"):
        H["t"].kill()
        time.sleep(0.7)
    live_.unlink(missing_ok=True)
    H["t"] = Proc([WORK / "typed", live_], "typed")
    time.sleep(2.5)
    sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "typed" to true'], 20, quiet=True)
    time.sleep(0.8)
    sh([str(P), *what], 30, quiet=True)
    time.sleep(0.8)
    return live_.read_text(encoding="utf-8") if live_.exists() else None


@part
def each_layout():
    for name in ("US", "French", "German", "Vietnamese", "Russian", "US"):
        i = "com.apple.keylayout." + name
        sh([str(L), i], quiet=True)
        now = sh([str(L)], quiet=True)[1].strip()
        if not check(now == i, f"{name}: the layout is chosen", now):
            continue
        note(f"{name}: the keys it has for these", sh([str(P), "table", "/+*=-.,1!@đă"], quiet=True)[1].strip().replace("\n", " | "))
        a = "12" if name == "French" else "0"
        note(f"{name}: one, Control+A, x, Control+E, y by this Mac's own keys", repr(got("=one", a + "+ctrl", "=x", "14+ctrl", "=y")))
        note(f"{name}: Home and End's other keys, Control and Left, Right", repr(got("=one", "123+ctrl", "=x", "124+ctrl", "=y")))
        note(f"{name}: letters one by one, each a text of its own", repr(got(*("=" + c for c in "ăđếệắộựỳĐẾ"))))
        note(f"{name}: two letters a text", repr(got("=ếệ", "=ắộ", "=ựỳ")))
        note(f"{name}: the same in one text", repr(got("=ếệắộựỳ")))
        note(f"{name}: a text, then one letter", repr(got("=Ti", "=ế", "=ng")))
        note(f"{name}: keys 44, 75, 77, 69, 70, without Shift", [repr(got(k)) for k in ("44", "75", "77", "69", "70")])
        note(f"{name}: and with it", [repr(got(k + "+shift")) for k in ("44", "75", "77", "69", "70")])
        if name == "Vietnamese":
            note("Vietnamese: as a person types them there: the letter's key and the mark's", [repr(got(*k)) for k in (("20", "28"), ("20", "25"), ("18", "28"), ("21", "25"), ("33", "25"), ("16", "23"))])
            shot("vietnamese")
    sh([str(L), H["us"]], quiet=True)


@part
def mixed():
    """Keys and single letters as text in turn, as a visitor's letters come: those the layout has by key, the others as text."""
    for name in ("Vietnamese", "US"):
        sh([str(L), "com.apple.keylayout." + name], quiet=True)
        check(sh([str(L)], quiet=True)[1].strip().endswith(name), f"{name}: the layout is chosen")
        note(f"{name}: the keys it has for these", sh([str(P), "table", "ăâđêôơưếệắộựỳ"], quiet=True)[1].strip().replace("\n", " | "))
        for src in ((), ("-private",)):
            t = f"{name}{' (a source of its own)' if src else ''}"
            note(f"{t}: seven keys, then six letters as text", repr(got(*src, "18", "19", "29", "20", "21", "30", "33", "=ế", "=ệ", "=ắ", "=ộ", "=ự", "=ỳ")))
            note(f"{t}: one key (33), then letters as text", repr(got(*src, "33", "=ế", "=ệ", "=b")))
            note(f"{t}: the key a (0), then letters as text", repr(got(*src, "0", "=ế", "=ệ", "=b")))
            note(f"{t}: the key 33, then a text of three", repr(got(*src, "33", "=ếệắ")))
            note(f"{t}: the key 33, text, the key 0, text, the key 1", repr(got(*src, "33", "=ế", "0", "=ệ", "1")))
            note(f"{t}: text first, then the key 33, then text", repr(got(*src, "=ế", "33", "=ệ")))
    shot("mixed")
    sh([str(L), H["us"]], quiet=True)


@part
def paced():
    """The same with the text's key let go as well, and at a person's pace."""
    for name in ("Vietnamese", "US"):
        sh([str(L), "com.apple.keylayout." + name], quiet=True)
        check(sh([str(L)], quiet=True)[1].strip().endswith(name), f"{name}: the layout is chosen")
        for pause in ((), ("~150",), ("~400",)):
            def put(*keys_):
                return repr(got(*(x for k in keys_ for x in (k, *pause))))
            t = f"{name}, {60 + int(pause[0][1:]) if pause else 60} ms between"
            note(f"{t}: key 33, then letters as text, down only", put("33", "=ế", "=ệ", "=b"))
            note(f"{t}: key 33, then letters as text, down and up", put("33", "^ế", "^ệ", "^b"))
            note(f"{t}: key 0, then letters as text, down only", put("0", "=ế", "=ệ", "=b"))
            note(f"{t}: key 0, then letters as text, down and up", put("0", "^ế", "^ệ", "^b"))
            note(f"{t}: in turn, down only", put("33", "=ế", "0", "=ệ", "1"))
            note(f"{t}: in turn, down and up", put("33", "^ế", "0", "^ệ", "1"))
    sh([str(L), H["us"]], quiet=True)


@part
def after_which_key():
    """Which keys before it make a text get lost, and whether another way of sending one doesn't."""
    for name, i in (("Vietnamese", "com.apple.keylayout.Vietnamese"), ("Telex", "com.apple.inputmethod.VietnameseIM.VietnameseSimpleTelex"), ("Pinyin", "com.apple.inputmethod.SCIM.ITABC")):
        out = sh([str(L), i], quiet=True)[1].strip()
        now = sh([str(L)], quiet=True)[1].strip()
        if now != i:
            note(f"{name}: can't be chosen here", (out, now))
            continue
        for what, k in (("nothing", ()), ("Return", ("36",)), ("Backspace", ("=q", "51")), ("Space", ("49",)), ("Right", ("124",)), ("Command+A", ("=q", "0+cmd")), ("Shift alone", ("56",)), ("the key a", ("0",))):
            note(f"{name}: {what}, then ế ệ b as text, then Xin chào", repr(got(*k, "=ế", "=ệ", "=b", "= Xin chào")))
        for code in (49, 10, 52, 127, 255):
            note(f"{name}: the key a, then the texts on key {code}", repr(got("0", f"%{code}=ế", f"%{code}=ệ", f"%{code}= Xin chào")))
        shot("after-" + name)
    sh([str(L), H["us"]], quiet=True)


@part
def what_ends_it():
    """How long a text is lost after a letter's key under the Vietnamese layout."""
    sh([str(L), "com.apple.keylayout.Vietnamese"], quiet=True)
    for what, k in (("two seconds", ("0", "~2000")), ("the key Space", ("0", "49")), ("the key Return", ("0", "36")), ("Right", ("0", "124")), ("Left and Right", ("0", "123", "124")), ("Shift alone", ("0", "56")), ("a text, then Space", ("0", "=ế", "49")), ("the key e and the acute key: a letter made of both", ("20", "28"))):
        note(f"Vietnamese: a letter's key, {what}, then ế ệ as text", repr(got(*k, "=ế", "=ệ")))
    sh([str(L), H["us"]], quiet=True)


@part
def which_layouts():
    """The same under many layouts: a letter's key, then a text."""
    for name in "USExtended British French Canadian-CSA German Spanish-ISO Portuguese Italian Swedish Polish PolishPro Czech Slovak Hungarian Romanian-Standard Croatian-PC Turkish-QWERTY Greek GreekPolytonic Ukrainian Bulgarian-Phonetic Hebrew Arabic Persian-ISIRI2901 Thai Hawaiian Vietnamese Devanagari-QWERTY Bangla-QWERTY Tamil99 Georgian-QWERTY Armenian-HMQWERTY 2SetHangul".split():
        i = "com.apple.keylayout." + name
        sh([str(L), i], quiet=True)
        if sh([str(L)], quiet=True)[1].strip() != i:
            note(f"{name}: not here")
            continue
        g = got("0", "=ế", "=ệ", "=b")
        note(f"{name}: {'complete' if g and g.endswith('ếệb') else 'LOST'}", (repr(g), sh([str(P), "marks"], quiet=True)[1].strip()[:400]))
    for name, parent, i in (("Telex", "com.apple.inputmethod.VietnameseIM", "com.apple.inputmethod.VietnameseIM.VietnameseSimpleTelex"), ("Pinyin", "com.apple.inputmethod.SCIM", "com.apple.inputmethod.SCIM.ITABC")):
        outs = [sh([str(L), x], quiet=True)[1].strip() for x in (parent, i)]
        if sh([str(L)], quiet=True)[1].strip() == i:
            note(f"{name}: text alone; a letter's key, then text", (repr(got("=ế", "=ệ", "=b")), repr(got("0", "=ế", "=ệ", "=b"))))
            shot("with-" + name)
        else:
            note(f"{name}: can't be chosen here", outs)
    sh([str(L), H["us"]], quiet=True)


@part
def all_as_text():
    """Every letter a text of its own, as it is to be under such a layout: a sentence with capitals under a held Shift, Return, Backspace and Command+A between."""
    def letters(t):
        out = []
        for c in t:
            out += ["<56", "=" + c, ">56"] if c.isupper() else ["49"] if c == " " else ["=" + c]
        return out
    first, second = "Tôi đang gõ tiếng Việt, rất tốt.", "Dòng thứ hai: Ế Ộ Đ"
    for name in ("Vietnamese", "US"):
        sh([str(L), "com.apple.keylayout." + name], quiet=True)
        check(sh([str(L)], quiet=True)[1].strip().endswith(name), f"{name}: the layout is chosen")
        for pause in ("~0", "~150"):
            def put(*keys_):
                return got(*(x for k in keys_ for x in ((k,) if k[0] in "<>" else (k, pause))))
            t = f"{name}, {60 + int(pause[1:])} ms between"
            g = put(*letters(first), "36", *letters(second), "51", "51", *letters("ế ạ"))
            want = first + "\n" + second[:-2] + "ế ạ"
            check(g == want, f"{t}: two lines, Return and Backspace between", (g, want) if g != want else repr(g))
            g = put(*letters("Bỏ đi"), "0+cmd", *letters("Viết lại: ờ ữ"))
            check(g == "Viết lại: ờ ữ", f"{t}: Command+A, then written over", repr(g))
            g = put(*letters("một"), "0+cmd", "8+cmd", "124", *letters(" hai "), "9+cmd", *letters(" ổ"))
            check(g == "một hai một ổ", f"{t}: copied and pasted between", repr(g))
    sh([str(L), H["us"]], quiet=True)


@part
def what_waits():
    """What the keys of a layout give, and a text after a key that waits and after one that doesn't."""
    for name, cases in (("Vietnamese", (("s", "1"), ("b", "11"), ("đ", "29"), ("ư", "33"), ("o", "31"), ("i", "34"), ("the acute alone", "28"))), ("French", (("^", "33"), ("`", "42"), ("é", "19"))), ("Spanish-ISO", (("`", "33"), ("´", "39"), ("ñ", "41"))), ("German", (("^", "10"), ("´", "24"))), ("Greek", (("the accent", "41"),))):
        sh([str(L), "com.apple.keylayout." + name], quiet=True)
        check(sh([str(L)], quiet=True)[1].strip().endswith(name), f"{name}: the layout is chosen")
        note(f"{name}: its keys", sh([str(P), "keys"], quiet=True)[1].strip())
        for what, k in cases:
            note(f"{name}: the key {what}, then ế b as text", repr(got(k, "=ế", "=b")))
            note(f"{name}: the key {what}, then the key a", repr(got(k, "12" if name == "French" else "0")))
    for name, parent, i in (("Telex", "com.apple.inputmethod.VietnameseIM", "com.apple.inputmethod.VietnameseIM.VietnameseSimpleTelex"),):
        for x in (parent, i):
            sh([str(L), x], quiet=True)
        check(sh([str(L)], quiet=True)[1].strip() == i, f"{name}: it is chosen")
        note(f"{name}: the keys a s", repr(got("0", "1")))
        note(f"{name}: the keys a a, then ế as text", repr(got("0", "0", "=ế")))
        note(f"{name}: the keys v i e t, then ế and Space", repr(got("9", "34", "14", "17", "=ế", "49")))
        note(f"{name}: a and s as texts", repr(got("=a", "=s")))
        note(f"{name}: the key a, then s as text", repr(got("0", "=s")))
    sh([str(L), H["us"]], quiet=True)


@part
def plus_sign():
    """Which of a Mac's own keys a program's Command and "+" answers to: the row's (24), with Shift as a person presses it, and the keypad's (69)."""
    for name, row in (("US", "24"), ("French", "44"), ("German", "30"), ("Spanish-ISO", "30"), ("US", "24")):
        i = "com.apple.keylayout." + name
        sh([str(L), i], quiet=True)
        check(sh([str(L)], quiet=True)[1].strip() == i, f"{name}: the layout is chosen")
        note(f"{name}: the keys it has for these", sh([str(P), "table", "+=/"], quiet=True)[1].strip().replace("\n", " | "))
        for k in (row, "69", "70", "75", "44"):
            note(f"{name}: key {k} with Command, and with Command and Shift", (got(k + "+cmd"), got(k + "+cmd+shift")))
    sh([str(L), H["us"]], quiet=True)


if __name__ == "__main__":
    main()
