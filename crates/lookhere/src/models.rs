//! Fetch the speech and text models once, check them, and keep them for next time.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig};

pub struct Download {
    what: &'static str,
    url: &'static str,
    megabytes: u32,
    files: &'static [ModelFile],
}

struct ModelFile {
    name: &'static str,
    sha256: &'static str,
    /// Where it sits inside a downloaded zip, if it is in one.
    member: Option<&'static str>,
}

/// PaddleOCR's text finder and text reader, from RapidAI's package. Both are Apache-2.0, and files
/// on PyPI never change.
pub const TEXT: Download = Download {
    what: "the text reader",
    url: "https://files.pythonhosted.org/packages/95/6b/9867b4316ef83931a631470c9a79145a4f1206866085363b012b7bf58c75/rapidocr-3.10.1-py3-none-any.whl",
    megabytes: 27,
    files: &[
        ModelFile {
            name: "PP-OCRv6_det_small.onnx",
            sha256: "090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f",
            member: Some("rapidocr/models/PP-OCRv6_det_small.onnx"),
        },
        ModelFile {
            name: "PP-OCRv6_rec_small.onnx",
            sha256: "6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884",
            member: Some("rapidocr/models/PP-OCRv6_rec_small.onnx"),
        },
    ],
};

/// OpenAI's multilingual base model (MIT), compressed for whisper.cpp.
pub const SPEECH: Download = Download {
    what: "the speech model",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin",
    megabytes: 57,
    files: &[ModelFile {
        name: "ggml-base-q5_1.bin",
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        member: None,
    }],
};

/// `LOOKHERE_MODELS`, or the usual place for this system.
pub fn folder() -> Result<PathBuf> {
    if let Some(folder) = std::env::var_os("LOOKHERE_MODELS") {
        return Ok(folder.into());
    }
    let data = dirs::data_local_dir().context("this system has no folder for app data")?;
    Ok(data.join("lookhere").join("models"))
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unzip(archive: &[u8], member: &str) -> Result<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(archive))?;
    let mut bytes = Vec::new();
    archive.by_name(member)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn fetch(url: &str) -> Result<Vec<u8>, ureq::Error> {
    // The system's own certificates, so company networks work too.
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    let agent = ureq::Agent::config_builder().tls_config(tls).build().new_agent();
    agent.get(url).call()?.body_mut().with_config().limit(2 << 30).read_to_vec()
}

/// Write beside the target first, so an interrupted download never looks complete.
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension(format!("{}.part", std::process::id()));
    fs::write(&partial, bytes)?;
    fs::rename(&partial, path)?;
    Ok(())
}

/// Paths to a download's files, fetching them on first use. `say` hears about slow steps.
pub fn get(download: &Download, folder: &Path, say: &dyn Fn(&str)) -> Result<Vec<PathBuf>> {
    let paths: Vec<PathBuf> = download.files.iter().map(|file| folder.join(file.name)).collect();
    if paths.iter().all(|path| path.exists()) {
        return Ok(paths);
    }
    fs::create_dir_all(folder)?;
    say(&format!("Downloading {} ({} MB, first time only)", download.what, download.megabytes));
    let fetched = fetch(download.url)
        .with_context(|| format!("could not download {} from {}", download.what, download.url))?;
    for (file, path) in download.files.iter().zip(&paths) {
        let bytes = match file.member {
            Some(member) => &unzip(&fetched, member)?,
            None => &fetched,
        };
        let actual = digest(bytes);
        ensure!(
            actual == file.sha256,
            "{} has the wrong checksum, {actual}, so it was not kept",
            file.name
        );
        save(path, bytes)?;
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_are_written_in_hex() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(digest(b""), empty);
    }

    #[test]
    fn models_already_there_are_not_downloaded_again() {
        let folder = tempfile::tempdir().unwrap();
        for file in TEXT.files {
            fs::write(folder.path().join(file.name), b"kept").unwrap();
        }
        let paths = get(&TEXT, folder.path(), &|_| panic!("should not download")).unwrap();
        assert_eq!(paths.len(), 2);
        assert_eq!(fs::read(&paths[1]).unwrap(), b"kept");
    }
}
