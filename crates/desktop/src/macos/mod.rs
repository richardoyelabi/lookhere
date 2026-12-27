//! Recording on macOS. See docs/adr/0010.

mod screen;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use trash::macos::{DeleteMethod, TrashContextExtMacos};

pub use screen::{Share, Streams};

use crate::keys::{Keys, Pressed};

/// Opens a folder or link.
pub const OPENER: &str = "open";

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
    let register = |keys: &str, shown: &str, highlight: bool| {
        let sender = sender.clone();
        let added = handle.global_shortcut().on_shortcut(keys, move |_, _, event| {
            let held = event.state == ShortcutState::Pressed;
            let pressed = match highlight {
                true => Pressed::Highlight(held),
                false if held => Pressed::Record,
                false => return,
            };
            let _ = sender.try_send(pressed);
        });
        match added {
            Ok(()) => Some(shown.to_owned()),
            Err(error) => {
                eprintln!("{shown} does not work: {error}");
                None
            }
        }
    };
    on_keys(Keys {
        record: register("control+alt+KeyR", "⌃⌥R", false),
        highlight: register("control+alt+KeyH", "⌃⌥H", true),
    });
    while let Some(pressed) = presses.recv().await {
        on_press(pressed);
    }
    Ok(())
}

/// The menu bar always has our button.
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
    std::env::current_exe().is_ok_and(|program| {
        login_item(&program).is_ok_and(|item| item.is_enabled().is_ok_and(|on| on))
    })
}

pub fn start_at_login(program: &Path, wanted: bool) -> Result<()> {
    let item = login_item(program)?;
    let done = if wanted { item.enable() } else { item.disable() };
    Ok(done?)
}

pub fn claude_handler() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join("Applications/Claude Code URL Handler.app"))
}

/// What this computer is called in a bundle.
pub fn device_name() -> String {
    let named = Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output();
    let name = named.map(|named| String::from_utf8_lossy(&named.stdout).trim().to_owned());
    name.ok().filter(|name| !name.is_empty()).unwrap_or_else(|| "Mac".into())
}

/// The other way asks for permission to control the Finder.
pub fn trash(paths: &[PathBuf]) -> Result<()> {
    let mut trash = trash::TrashContext::new();
    trash.set_delete_method(DeleteMethod::NsFileManager);
    Ok(trash.delete_all(paths)?)
}

/// Has to run on the main thread.
pub fn copy(text: &str) {
    let copied = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text));
    if let Err(error) = copied.context("Could not copy") {
        eprintln!("{error:#}");
    }
}
