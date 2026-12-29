//! Give a bundle to an agent.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use lookhere::bundle::prompt;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};

use crate::platform;

/// Agents with a documented link that opens them with a prompt typed in. None of them send it by
/// themselves. Every other agent gets the prompt by copy and paste.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    /// <https://code.claude.com/docs/en/deep-links>
    ClaudeCode,
    /// <https://learn.chatgpt.com/docs/reference/commands>
    Codex,
    /// Called Cursor until November 2026. <https://cursor.com/docs/reference/deeplinks>
    GrokBuild,
}

impl Agent {
    /// Those this computer can open.
    pub fn found() -> Vec<Self> {
        let all = [Self::ClaudeCode, Self::Codex, Self::GrokBuild];
        all.into_iter().filter(|agent| agent.is_here()).collect()
    }

    pub fn is_here(self) -> bool {
        let link = self.link("", None);
        platform::opens(link.split(':').next().expect("links have a scheme"))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::GrokBuild => "Grok Build (Cursor)",
        }
    }

    /// Whether it can be told which folder to start in.
    pub fn takes_folder(self) -> bool {
        self != Self::GrokBuild
    }

    fn link(self, prompt: &str, folder: Option<&Path>) -> String {
        let encode = |text: &str| utf8_percent_encode(text, NON_ALPHANUMERIC).to_string();
        let (start, folder_key) = match self {
            Self::ClaudeCode => ("claude-cli://open?q=", "cwd"),
            Self::Codex => ("codex://new?prompt=", "path"),
            Self::GrokBuild => ("cursor://anysphere.cursor-deeplink/prompt?text=", ""),
        };
        let mut link = format!("{start}{}", encode(prompt));
        if let Some(folder) = folder.filter(|_| self.takes_folder()) {
            link += &format!("&{folder_key}={}", encode(&folder.to_string_lossy()));
        }
        link
    }

    pub fn send(self, bundle: &Path, folder: Option<&PathBuf>) -> Result<()> {
        let folder = folder.filter(|folder| folder.is_dir());
        open(&self.link(&prompt(bundle), folder.map(PathBuf::as_path)))
    }
}

/// Open a folder or link with whatever the system uses for it.
pub fn open(target: &str) -> Result<()> {
    open::that_detached(target).with_context(|| format!("Could not open {target}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_survive_awkward_names() {
        let folder = Some(Path::new("/home/a/my app"));
        let link = |agent: Agent| agent.link("Read /R&D #1.", folder);
        assert_eq!(
            link(Agent::ClaudeCode),
            "claude-cli://open?q=Read%20%2FR%26D%20%231%2E&cwd=%2Fhome%2Fa%2Fmy%20app"
        );
        assert_eq!(
            link(Agent::Codex),
            "codex://new?prompt=Read%20%2FR%26D%20%231%2E&path=%2Fhome%2Fa%2Fmy%20app"
        );
        assert_eq!(
            link(Agent::GrokBuild),
            "cursor://anysphere.cursor-deeplink/prompt?text=Read%20%2FR%26D%20%231%2E"
        );
        assert!(!Agent::Codex.link("Hi", None).contains("path"));
    }
}
