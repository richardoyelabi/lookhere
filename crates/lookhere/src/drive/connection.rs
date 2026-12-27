//! Remember that this computer is connected to someone's Drive.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// What Google gives us to come back later without asking again. It opens only Lookhere's own files
/// and the ones the user picked.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Connection {
    pub refresh_token: String,
}

impl Connection {
    /// `LOOKHERE_CONFIG`, or the usual place for this system.
    pub fn file() -> Result<PathBuf> {
        let folder = match std::env::var_os("LOOKHERE_CONFIG") {
            Some(folder) => folder.into(),
            None => dirs::config_dir()
                .context("this system has no folder for settings")?
                .join("lookhere"),
        };
        Ok(folder.join("google-drive.json"))
    }

    pub fn load(file: &Path) -> Result<Option<Self>> {
        let json = match fs::read(file) {
            Ok(json) => json,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", file.display()));
            }
        };
        serde_json::from_slice(&json)
            .map(Some)
            .with_context(|| format!("{} is damaged", file.display()))
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        let folder = file.parent().context("the settings file needs a folder")?;
        fs::create_dir_all(folder)?;
        // Temporary files are readable only by their owner, and renaming keeps that.
        let mut partial = tempfile::NamedTempFile::new_in(folder)?;
        partial.write_all(&serde_json::to_vec_pretty(self)?)?;
        partial.persist(file)?;
        Ok(())
    }

    /// Forget the connection here. Other devices stay connected, which is why this does not ask
    /// Google to withdraw access: that would disconnect all of them.
    pub fn forget(file: &Path) -> Result<bool> {
        match fs::remove_file(file) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => {
                Err(error).with_context(|| format!("could not remove {}", file.display()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_remembered_until_it_is_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("lookhere").join("google-drive.json");
        assert_eq!(Connection::load(&file).unwrap(), None);
        let connection = Connection { refresh_token: "secret".into() };
        connection.save(&file).unwrap();
        connection.save(&file).unwrap();
        assert_eq!(Connection::load(&file).unwrap(), Some(connection));
        assert!(Connection::forget(&file).unwrap());
        assert!(!Connection::forget(&file).unwrap());
        assert_eq!(Connection::load(&file).unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("google-drive.json");
        Connection { refresh_token: "secret".into() }.save(&file).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
