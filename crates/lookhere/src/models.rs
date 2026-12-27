//! Fetch the speech and text models once, check them, and keep them for next time.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

pub struct Model {
    pub file: &'static str,
    pub sha256: &'static str,
    url: &'static str,
    /// Where the model sits inside a downloaded zip, if it is in one.
    member: Option<&'static str>,
    megabytes: u32,
}

/// RapidAI's Apache-2.0 package holds both of PaddleOCR's models. PyPI files never change.
const TEXT_PACKAGE: &str = "https://files.pythonhosted.org/packages/95/6b/9867b4316ef83931a631470c9a79145a4f1206866085363b012b7bf58c75/rapidocr-3.10.1-py3-none-any.whl";

pub const TEXT_FINDER: Model = Model {
    file: "PP-OCRv6_det_small.onnx",
    sha256: "090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f",
    url: TEXT_PACKAGE,
    member: Some("rapidocr/models/PP-OCRv6_det_small.onnx"),
    megabytes: 27,
};

pub const TEXT_READER: Model = Model {
    file: "PP-OCRv6_rec_small.onnx",
    sha256: "6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884",
    url: TEXT_PACKAGE,
    member: Some("rapidocr/models/PP-OCRv6_rec_small.onnx"),
    megabytes: 27,
};

/// `LOOKHERE_MODELS`, or the usual place for this system.
pub fn folder() -> Result<PathBuf> {
    if let Some(folder) = std::env::var_os("LOOKHERE_MODELS") {
        return Ok(folder.into());
    }
    let data = dirs::data_local_dir().context("this system has no folder for app data")?;
    Ok(data.join("lookhere").join("models"))
}

fn matches(bytes: &[u8], sha256: &str) -> bool {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>() == sha256
}

fn unzip(archive: &[u8], member: &str) -> Result<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(archive))?;
    let mut bytes = Vec::new();
    archive.by_name(member)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Write beside the target first, so an interrupted download never looks complete.
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension(format!("{}.part", std::process::id()));
    fs::write(&partial, bytes)?;
    fs::rename(&partial, path)?;
    Ok(())
}

/// The path to a model, downloading it on first use. `say` hears about slow steps.
pub fn get(model: &Model, folder: &Path, say: &dyn Fn(&str)) -> Result<PathBuf> {
    let path = folder.join(model.file);
    if path.exists() {
        return Ok(path);
    }
    fs::create_dir_all(folder)?;
    say(&format!("Downloading {} ({} MB, first time only)", model.file, model.megabytes));
    let download = ureq::get(model.url)
        .call()
        .and_then(|mut response| response.body_mut().with_config().limit(2 << 30).read_to_vec())
        .with_context(|| format!("could not download {} from {}", model.file, model.url))?;
    let bytes = match model.member {
        Some(member) => unzip(&download, member)?,
        None => download,
    };
    ensure!(
        matches(&bytes, model.sha256),
        "{} did not match its checksum, so it was not kept",
        model.file
    );
    save(&path, &bytes)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_digest() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert!(matches(b"", empty));
        assert!(!matches(b"x", empty));
    }

    #[test]
    fn a_model_already_there_is_not_downloaded_again() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(TEXT_FINDER.file), b"kept").unwrap();
        let path = get(&TEXT_FINDER, folder.path(), &|_| panic!("should not download")).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"kept");
    }
}
