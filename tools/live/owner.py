"""A program somebody copies in: `owner.py gtk|qt text|image <file>` puts the file on the clipboard the way such a program does, and stays."""
import sys

kit, kind, file = sys.argv[1:4]
if kit == "gtk":
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, GdkPixbuf, GLib, Gtk
    c = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
    if kind == "text":
        c.set_text(open(file, encoding="utf-8").read(), -1)
    else:
        c.set_image(GdkPixbuf.Pixbuf.new_from_file(file))
    print("copied", flush=True)
    Gtk.main()
else:
    from PyQt5.QtGui import QImage
    from PyQt5.QtWidgets import QApplication
    a = QApplication(sys.argv[:1])
    if kind == "text":
        a.clipboard().setText(open(file, encoding="utf-8").read())
    else:
        a.clipboard().setImage(QImage(file))
    print("copied", flush=True)
    a.exec_()
