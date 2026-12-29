//! The few things worth remembering between runs.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::drive::Upload;
use crate::handoff::Agent;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    /// Lets the desktop share the same screen again without asking. Useless to any other app.
    pub screen: Option<String>,
    /// The agent to send bundles to. Without one, people copy the prompt.
    pub agent: Option<Agent>,
    /// The project the agent starts in.
    #[serde(alias = "claude_folder")]
    pub agent_folder: Option<PathBuf>,
    /// Bundles still to be saved to Google Drive.
    pub uploads: Vec<Upload>,
}

pub fn path() -> Result<PathBuf> {
    let folder = dirs::config_dir().context("There is no folder for settings.")?;
    Ok(folder.join("lookhere/settings.json"))
}

impl Settings {
    /// `None` the first time. Settings that cannot be read are not worth failing over.
    pub fn load(path: &Path) -> Option<Self> {
        let text = fs::read(path).ok()?;
        Some(serde_json::from_slice(&text).unwrap_or_default())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        fs::create_dir_all(path.parent().expect("settings sit in a folder"))?;
        Ok(fs::write(path, serde_json::to_vec_pretty(self)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept_and_damage_is_forgiven() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lookhere/settings.json");
        assert_eq!(Settings::load(&path), None);
        let settings = Settings {
            screen: Some("abc".into()),
            agent: Some(Agent::Codex),
            uploads: vec![Upload { folder: "/tmp/one".into(), takes: vec!["k3f9".into()] }],
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), Some(settings));
        fs::write(&path, "{").unwrap();
        assert_eq!(Settings::load(&path), Some(Settings::default()));
    }
}
