"""A window with a text box: what is typed there goes into one file, presses and the wheel, and where, into another. target_tk.py <geometry> <text file> <log file>"""
import os, sys, tkinter as t

r = t.Tk()
r.title("Typed here")
r.geometry(sys.argv[1])
r.attributes("-topmost", True)
b = t.Text(r, font=("TkDefaultFont", 11), undo=False, wrap="char")
b.pack(fill="both", expand=True)
b.focus_force()
log = open(sys.argv[3], "w", buffering=1, encoding="utf-8")
last = [None]


def told(e):
    print(e, flush=True)
    if str(e.type) in ("38", "MouseWheel"):
        log.write(f"wheel {e.delta} {e.x_root} {e.y_root}\n")
    elif e.num in (4, 5) and sys.platform != "win32":
        if "Press" in str(e.type) or str(e.type) == "4":
            log.write(f"wheel {120 if e.num == 4 else -120} {e.x_root} {e.y_root}\n")
    else:
        down = "Press" in str(e.type) or str(e.type) == "4"
        log.write(f"{'down' if down else 'up'} {e.num} {e.x_root} {e.y_root}\n")


for n in ("<ButtonPress>", "<ButtonRelease>", "<MouseWheel>"):
    r.bind_all(n, told, add="+")
# The middle button pastes on Linux; here it only counts.
b.bind("<<PasteSelection>>", lambda e: "break")


def save():
    s = b.get("1.0", "end-1c")
    if s != last[0]:
        last[0] = s
        with open(sys.argv[2] + ".new", "w", encoding="utf-8", newline="") as f:
            f.write(s)
        os.replace(sys.argv[2] + ".new", sys.argv[2])
    if os.path.exists(sys.argv[2] + ".empty"):
        os.remove(sys.argv[2] + ".empty")
        b.delete("1.0", "end")
    b.see("end")
    r.after(60, save)


save()
r.mainloop()
