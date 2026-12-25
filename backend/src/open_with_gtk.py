import sys

try:
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gio, GLib, Gtk
except (ImportError, ValueError):
    sys.exit("Open with requires python3-gi and gir1.2-gtk-3.0.")

file = Gio.File.new_for_path(sys.argv[1])
dialog = Gtk.AppChooserDialog.new(None, Gtk.DialogFlags.MODAL, file)
try:
    if dialog.run() == Gtk.ResponseType.OK:
        app = dialog.get_app_info()
        if app:
            app.launch([file], None)
except GLib.Error as error:
    sys.exit(error.message)
finally:
    dialog.destroy()
