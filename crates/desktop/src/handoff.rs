//! Give a bundle to an agent.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use lookhere::bundle::prompt;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

/// Claude Code adds this the first time it is used, so that `claude-cli:` links open it.
pub fn has_claude_code() -> bool {
    let entry = "applications/claude-code-url-handler.desktop";
    dirs::data_dir().is_some_and(|data| data.join(entry).exists())
}

/// Opens Claude Code in a terminal with the prompt typed in. The person still presses Enter.
/// See https://code.claude.com/docs/en/deep-links
fn claude_link(bundle: &Path, project: Option<&Path>) -> String {
    let encode = |text: &str| utf8_percent_encode(text, NON_ALPHANUMERIC).to_string();
    let mut link = format!("claude-cli://open?q={}", encode(&prompt(bundle)));
    if let Some(project) = project {
        link += &format!("&cwd={}", encode(&project.to_string_lossy()));
    }
    link
}

/// `project` is the folder Claude Code starts in, or the home folder if there is none.
pub fn send_to_claude(bundle: &Path, project: Option<&PathBuf>) -> Result<()> {
    let project = project.filter(|project| project.is_dir());
    open(&claude_link(bundle, project.map(PathBuf::as_path)))
}

/// Open a folder or link with whatever the desktop uses for it.
pub fn open(target: &str) -> Result<()> {
    let mut opener = Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .context("Could not run xdg-open. Install the xdg-utils package.")?;
    // It can last as long as what it opened, so do not wait here.
    std::thread::spawn(move || opener.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_claude_link_survives_awkward_names() {
        let link = claude_link(Path::new("/home/a/R&D #1"), Some(Path::new("/home/a/my app")));
        assert!(
            link.starts_with(
                "claude-cli://open?q=Read%20%2Fhome%2Fa%2FR%26D%20%231%2Findex%2Emd%2E"
            )
        );
        assert!(link.ends_with("&cwd=%2Fhome%2Fa%2Fmy%20app"));
        assert!(!claude_link(Path::new("/a"), None).contains("cwd"));
    }
}
