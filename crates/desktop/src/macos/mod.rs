//! Recording on macOS. See docs/adr/0010.

mod screen;

use std::path::PathBuf;
use std::process::Command;

use anyhow::Result;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use trash::macos::{DeleteMethod, TrashContextExtMacos};

pub use screen::{Share, Streams};

pub use crate::native::*;

/// Whether an app here opens links that start with `scheme`.
pub fn opens(scheme: &str) -> bool {
    let link = NSURL::URLWithString(&NSString::from_str(&format!("{scheme}://open")));
    link.is_some_and(|link| {
        NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&link).is_some()
    })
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
