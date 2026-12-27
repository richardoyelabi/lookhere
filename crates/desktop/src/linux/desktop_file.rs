//! App entries: the one desktops know Lookhere by, and the one that starts it at login.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

fn entry(program: &Path, arguments: &str, more: &str) -> String {
    let program = program.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Desktop Entry]\nType=Application\nName=Lookhere\nExec=\"{program}\"{arguments}\nIcon={id}\n{more}",
        id = crate::APP_ID
    )
}

/// Portals only give shortcuts to apps with an entry. Packages install one, so this is for copies
/// run from anywhere else.
pub fn ensure(program: &Path) -> Result<()> {
    let name = format!("applications/{}.desktop", crate::APP_ID);
    let shared = std::env::var("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
    let mine = dirs::data_dir().context("There is no folder for app data.")?;
    let known = shared.split(':').map(PathBuf::from).any(|folder| folder.join(&name).exists());
    let path = mine.join(name);
    if known || path.exists() {
        return Ok(());
    }
    write(&path, &entry(program, "", "Categories=Utility;\n"))
}

fn login_path() -> Result<PathBuf> {
    let folder = dirs::config_dir().context("There is no folder for settings.")?;
    Ok(folder.join(format!("autostart/{}.desktop", crate::APP_ID)))
}

pub fn starts_at_login() -> bool {
    login_path().is_ok_and(|path| path.exists())
}

pub fn start_at_login(program: &Path, wanted: bool) -> Result<()> {
    let path = login_path()?;
    if wanted {
        write(&path, &entry(program, " --hidden", ""))
    } else if path.exists() {
        Ok(fs::remove_file(path)?)
    } else {
        Ok(())
    }
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::create_dir_all(path.parent().expect("entries sit in a folder"))?;
    Ok(fs::write(path, text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_in_folders_with_spaces_still_start() {
        let text = entry(Path::new("/home/a b/lookhere-desktop"), " --hidden", "");
        assert!(text.contains("\nExec=\"/home/a b/lookhere-desktop\" --hidden\n"));
        assert!(text.contains(&format!("\nIcon={}\n", crate::APP_ID)));
    }
}
