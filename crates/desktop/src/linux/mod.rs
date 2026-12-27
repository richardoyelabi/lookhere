//! Recording on Linux through the desktop portal. See docs/adr/0005.

pub mod desktop_file;
pub mod portal;
pub mod streams;

/// Has to run on the main thread. Clipboard libraries that work without a window need X11, or
/// something GNOME does not offer.
pub fn copy(text: &str) {
    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(text);
}
