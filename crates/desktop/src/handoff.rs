//! Give a bundle to an agent.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use lookhere::bundle::prompt;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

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

/// Open a folder or link with whatever the system uses for it.
pub fn open(target: &str) -> Result<()> {
    open::that_detached(target).with_context(|| format!("Could not open {target}"))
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
