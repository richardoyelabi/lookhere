//! Recording on Windows. See docs/adr/0011.

mod screen;

use std::path::PathBuf;

use anyhow::Result;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::w;

pub use screen::{Share, Streams};

pub use crate::native::*;

/// Whether `claude-cli:` links open Claude Code.
pub fn has_claude_code() -> bool {
    let command = w!(r"Software\Classes\claude-cli\shell\open\command");
    // SAFETY: the texts are constants, and nothing is written back.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, command, None, RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}

/// What this computer is called in a bundle.
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

pub fn trash(paths: &[PathBuf]) -> Result<()> {
    Ok(trash::delete_all(paths)?)
}
