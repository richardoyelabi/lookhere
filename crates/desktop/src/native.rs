//! What macOS and Windows do the same way. On Linux the desktop portal does these.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::keys::{Keys, Pressed};

pub fn introduce(_: &Path) -> Result<()> {
    Ok(())
}

/// Say which keys work, then report presses for as long as the app runs.
pub async fn shortcuts(
    handle: &AppHandle,
    on_keys: impl Fn(Keys),
    on_press: impl Fn(Pressed),
) -> Result<()> {
    let (sender, mut presses) = tauri::async_runtime::channel(8);
    // Another app may already have one of them.
    let register = |letter: char, highlight: bool| {
        let sender = sender.clone();
        let keys = format!("control+alt+Key{letter}");
        let shown =
            format!("{}{letter}", if cfg!(target_os = "macos") { "⌃⌥" } else { "Ctrl+Alt+" });
        let added = handle.global_shortcut().on_shortcut(&*keys, move |_, _, event| {
            let held = event.state == ShortcutState::Pressed;
            let pressed = match highlight {
                true => Pressed::Highlight(held),
                false if held => Pressed::Record,
                false => return,
            };
            let _ = sender.try_send(pressed);
        });
        match added {
            Ok(()) => Some(shown),
            Err(error) => {
                eprintln!("{shown} does not work: {error}");
                None
            }
        }
    };
    on_keys(Keys { record: register('R', false), highlight: register('H', true) });
    while let Some(pressed) = presses.recv().await {
        on_press(pressed);
    }
    Ok(())
}

/// The menu bar or taskbar always has our button.
pub async fn shows_recording() -> bool {
    true
}

pub async fn choose_folder(title: &str) -> Result<Option<PathBuf>> {
    let chosen = rfd::AsyncFileDialog::new().set_title(title).pick_folder().await;
    Ok(chosen.map(|folder| folder.path().to_owned()))
}

fn login_item(program: &Path) -> Result<AutoLaunch> {
    Ok(AutoLaunchBuilder::new()
        .set_app_name(crate::APP_ID)
        .set_app_path(&program.to_string_lossy())
        .set_args(&["--hidden"])
        .build()?)
}

pub fn starts_at_login() -> bool {
    let item = std::env::current_exe().map_err(Into::into).and_then(|program| login_item(&program));
    item.is_ok_and(|item| item.is_enabled().unwrap_or(false))
}

pub fn start_at_login(program: &Path, wanted: bool) -> Result<()> {
    let item = login_item(program)?;
    let done = if wanted { item.enable() } else { item.disable() };
    Ok(done?)
}

/// Has to run on the main thread.
pub fn copy(text: &str) {
    let copied = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text));
    if let Err(error) = copied.context("Could not copy") {
        eprintln!("{error:#}");
    }
}
