//! Recording on Linux through the desktop portal. See docs/adr/0005.

mod desktop_file;
mod portal;
mod streams;

use std::path::{Path, PathBuf};

use anyhow::Result;
use tauri::AppHandle;

pub use desktop_file::{start_at_login, starts_at_login};
pub use portal::{Share, choose_folder, shows_recording};
pub use streams::Streams;

use crate::keys::{Keys, Pressed};

/// Tell the desktop who we are, before anything else is asked of it.
pub fn introduce(program: &Path) -> Result<()> {
    desktop_file::ensure(program)?;
    tauri::async_runtime::block_on(portal::introduce(crate::APP_ID));
    Ok(())
}

/// Say which keys work, then report presses for as long as the app runs.
pub async fn shortcuts(
    _: &AppHandle,
    on_keys: impl Fn(Keys),
    on_press: impl Fn(Pressed),
) -> Result<()> {
    portal::shortcuts(on_keys, on_press).await
}

/// Whether `claude-cli:` links open Claude Code.
pub fn has_claude_code() -> bool {
    let entry = "applications/claude-code-url-handler.desktop";
    dirs::data_dir().is_some_and(|data| data.join(entry).exists())
}

/// What this computer is called in a bundle.
pub fn device_name() -> String {
    let pretty = std::fs::read_to_string("/etc/machine-info").ok().and_then(|text| {
        let name = text.lines().find_map(|line| line.strip_prefix("PRETTY_HOSTNAME="))?;
        Some(name.trim_matches('"').to_owned())
    });
    let plain = || rustix::system::uname().nodename().to_string_lossy().into_owned();
    pretty.filter(|name| !name.is_empty()).unwrap_or_else(plain)
}

pub fn trash(paths: &[PathBuf]) -> Result<()> {
    Ok(trash::delete_all(paths)?)
}

/// Has to run on the main thread. Clipboard libraries that work without a window need X11, or
/// something GNOME does not offer.
pub fn copy(text: &str) {
    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(text);
}
