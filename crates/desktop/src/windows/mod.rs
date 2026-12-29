//! Recording on Windows. See docs/adr/0011.

mod screen;

use std::path::PathBuf;

use anyhow::Result;
use windows::Win32::UI::Shell::{ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW};
use windows::core::HSTRING;

pub use screen::{Share, Streams};

pub use crate::native::*;

/// Whether an app here opens links that start with `scheme`. Asking for its name also finds apps
/// from the Store, which the registry's usual place for links leaves out.
pub fn opens(scheme: &str) -> bool {
    let mut length = 0;
    // SAFETY: only the length of the name is written, to a number that outlives the call.
    let answer = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_FRIENDLYAPPNAME,
            &HSTRING::from(scheme),
            None,
            None,
            &raw mut length,
        )
    };
    answer.is_ok() && length > 1
}

/// What this computer is called in a bundle.
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

pub fn trash(paths: &[PathBuf]) -> Result<()> {
    Ok(trash::delete_all(paths)?)
}
