//! Recording on macOS. See docs/adr/0010.

mod screen;

use std::path::PathBuf;
use std::process::Command;

use anyhow::Result;
use trash::macos::{DeleteMethod, TrashContextExtMacos};

pub use screen::{Share, Streams};

pub use crate::native::*;

/// Whether `claude-cli:` links open Claude Code.
pub fn has_claude_code() -> bool {
    let handler = "Applications/Claude Code URL Handler.app";
    dirs::home_dir().is_some_and(|home| home.join(handler).exists())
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
