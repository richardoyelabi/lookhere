//! The few Google Drive requests Lookhere needs.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use jiff::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::Body;
use ureq::http::{Method, Request, Response};
use url::Url;

use super::Connection;
use super::sign_in::{Access, Google, SignedIn};

pub(super) const FOLDER: &str = "application/vnd.google-apps.folder";
const FIELDS: &str = "id,name,mimeType,parents,properties,createdTime,modifiedTime";
const TRIES: u32 = 5;

/// Someone's Google Drive, as far as Lookhere may see it.
pub struct Drive {
    google: Google,
    refresh_token: String,
    access: Mutex<Option<Access>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DriveFile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub properties: HashMap<String, String>,
    pub created_time: Timestamp,
    pub modified_time: Timestamp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    files: Vec<DriveFile>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct Failure {
    error: FailureDetail,
}

#[derive(Deserialize)]
struct FailureDetail {
    message: String,
    #[serde(default)]
    errors: Vec<Reason>,
}

#[derive(Deserialize)]
struct Reason {
    reason: String,
}

struct Call {
    method: Method,
    url: Url,
    body: Option<(String, Vec<u8>)>,
}

impl Drive {
    pub fn new(google: Google, connection: &Connection) -> Self {
        Self { google, refresh_token: connection.refresh_token.clone(), access: Mutex::new(None) }
    }

    /// Use a sign-in that just happened. Files picked in it can be read this way.
    pub fn just_signed_in(google: Google, signed_in: &SignedIn) -> Self {
        Self {
            google,
            refresh_token: signed_in.refresh_token.clone(),
            access: Mutex::new(Some(signed_in.access.clone())),
        }
    }

    /// The email address of the connected account.
    pub fn account(&self) -> Result<String> {
        let about: Value =
            self.json(Method::GET, "/drive/v3/about", &[("fields", "user(emailAddress)")], None)?;
        Ok(about["user"]["emailAddress"]
            .as_str()
            .context("Google did not say whose Drive this is")?
            .into())
    }

    /// Save a file the user picked into `folder`, under its own name.
    pub fn download(&self, id: &str, folder: &Path) -> Result<PathBuf> {
        let file = self.file(id)?;
        let path = folder.join(safe_name(&file.name));
        let mut response = self.read(id)?;
        let mut target = File::create_new(&path)?;
        std::io::copy(&mut response.body_mut().as_reader(), &mut target)
            .with_context(|| format!("could not download \"{}\"", file.name))?;
        // Videos that do not say when they were made are dated by this.
        let modified = Duration::try_from(file.modified_time.as_duration())?;
        target.set_modified(SystemTime::UNIX_EPOCH + modified)?;
        Ok(path)
    }

    pub(super) fn file(&self, id: &str) -> Result<DriveFile> {
        self.json(Method::GET, &format!("/drive/v3/files/{id}"), &[("fields", FIELDS)], None)
    }

    pub(super) fn bytes(&self, id: &str) -> Result<Vec<u8>> {
        Ok(self.read(id)?.body_mut().with_config().limit(1 << 30).read_to_vec()?)
    }

    fn read(&self, id: &str) -> Result<Response<Body>> {
        self.send(&self.call(
            Method::GET,
            &format!("/drive/v3/files/{id}"),
            &[("alt", "media")],
            None,
        )?)
    }

    pub(super) fn find(&self, query: &str) -> Result<Vec<DriveFile>> {
        let fields = format!("nextPageToken,files({FIELDS})");
        let query = format!("{query} and trashed = false");
        let mut files = Vec::new();
        let mut next: Option<String> = None;
        loop {
            let mut parameters =
                vec![("q", query.as_str()), ("fields", &fields), ("pageSize", "1000")];
            parameters.extend(next.as_deref().map(|token| ("pageToken", token)));
            let page: Page = self.json(Method::GET, "/drive/v3/files", &parameters, None)?;
            files.extend(page.files);
            next = page.next_page_token;
            if next.is_none() {
                return Ok(files);
            }
        }
    }

    pub(super) fn inside(&self, folder: &str) -> Result<Vec<DriveFile>> {
        self.find(&format!("'{folder}' in parents"))
    }

    pub(super) fn make_folder(
        &self,
        name: &str,
        parent: Option<&str>,
        properties: &[(&str, &str)],
    ) -> Result<String> {
        let details = details(name, parent, FOLDER, properties);
        let body = ("application/json".into(), serde_json::to_vec(&details)?);
        let made: DriveFile =
            self.json(Method::POST, "/drive/v3/files", &[("fields", FIELDS)], Some(body))?;
        Ok(made.id)
    }

    pub(super) fn upload(
        &self,
        name: &str,
        parent: &str,
        kind: &str,
        properties: &[(&str, &str)],
        bytes: &[u8],
    ) -> Result<()> {
        let details = details(name, Some(parent), kind, properties);
        // Any line that the content cannot contain. PNGs and our own text never contain this one.
        let line = "lookhere-6f1d0c5e9b3a4c7f";
        let mut body = format!(
            "--{line}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{details}\r\n--{line}\r\nContent-Type: {kind}\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{line}--").as_bytes());
        let body = (format!("multipart/related; boundary={line}"), body);
        let parameters = [("uploadType", "multipart"), ("fields", FIELDS)];
        let _: DriveFile =
            self.json(Method::POST, "/upload/drive/v3/files", &parameters, Some(body))?;
        Ok(())
    }

    pub(super) fn relocate(&self, id: &str, from: &[String], to: &str) -> Result<()> {
        let from = from.join(",");
        let mut parameters = vec![("addParents", to), ("fields", FIELDS)];
        if !from.is_empty() {
            parameters.push(("removeParents", &from));
        }
        self.change(id, &parameters, &json!({}))
    }

    /// Move to Drive's trash, where the user can still get it back.
    pub(super) fn trash(&self, id: &str) -> Result<()> {
        self.change(id, &[("fields", FIELDS)], &json!({ "trashed": true }))
    }

    fn change(&self, id: &str, parameters: &[(&str, &str)], change: &Value) -> Result<()> {
        let body = ("application/json".into(), serde_json::to_vec(change)?);
        let _: DriveFile =
            self.json(Method::PATCH, &format!("/drive/v3/files/{id}"), parameters, Some(body))?;
        Ok(())
    }

    fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        parameters: &[(&str, &str)],
        body: Option<(String, Vec<u8>)>,
    ) -> Result<T> {
        let mut response = self.send(&self.call(method, path, parameters, body)?)?;
        let body = response.body_mut().read_to_vec()?;
        serde_json::from_slice(&body).context("Google Drive sent an unexpected answer")
    }

    fn call(
        &self,
        method: Method,
        path: &str,
        parameters: &[(&str, &str)],
        body: Option<(String, Vec<u8>)>,
    ) -> Result<Call> {
        let url = Url::parse_with_params(&format!("{}{path}", self.google.drive), parameters)?;
        Ok(Call { method, url, body })
    }

    fn token(&self) -> Result<String> {
        let mut access = self.access.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(access) = access.as_ref().filter(|access| access.until > Instant::now()) {
            return Ok(access.token.clone());
        }
        let fresh = self.google.refresh(&self.refresh_token)?;
        Ok(access.insert(fresh).token.clone())
    }

    /// Try again when Google is busy or the network drops, as its documentation asks.
    fn send(&self, call: &Call) -> Result<Response<Body>> {
        let mut pause = self.google.pause;
        for tries_left in (0..TRIES).rev() {
            let request = Request::builder()
                .method(call.method.clone())
                .uri(call.url.as_str())
                .header("Authorization", format!("Bearer {}", self.token()?));
            let result = match &call.body {
                Some((kind, bytes)) => self
                    .google
                    .agent
                    .run(request.header("Content-Type", kind).body(bytes.as_slice())?),
                None => self.google.agent.run(request.body(())?),
            };
            let error = match result {
                Ok(response) if response.status().is_success() => return Ok(response),
                Ok(mut response) => {
                    let status = response.status();
                    let body = response.body_mut().read_to_vec().unwrap_or_default();
                    let failure =
                        serde_json::from_slice::<Failure>(&body).ok().map(|failure| failure.error);
                    let too_fast =
                        failure.iter().flat_map(|failure| &failure.errors).any(|error| {
                            matches!(
                                error.reason.as_str(),
                                "rateLimitExceeded" | "userRateLimitExceeded"
                            )
                        });
                    let text = failure.map_or(status.to_string(), |failure| failure.message);
                    let error = anyhow::anyhow!("Google Drive refused: {text}");
                    if !(status.is_server_error() || status.as_u16() == 429 || too_fast) {
                        return Err(error);
                    }
                    error
                }
                Err(error) => anyhow::Error::from(error).context("could not reach Google Drive"),
            };
            if tries_left == 0 {
                return Err(error);
            }
            std::thread::sleep(pause);
            pause *= 2;
        }
        bail!("could not reach Google Drive")
    }
}

fn details(name: &str, parent: Option<&str>, kind: &str, properties: &[(&str, &str)]) -> Value {
    let properties: HashMap<&str, &str> = properties.iter().copied().collect();
    let mut details = json!({ "name": name, "mimeType": kind, "properties": properties });
    if let Some(parent) = parent {
        details["parents"] = json!([parent]);
    }
    details
}

/// Drive allows any name, including ones that would leave the folder.
fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c })
        .collect();
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() { "video".into() } else { name.into() }
}

#[cfg(test)]
mod tests {
    use super::super::stand_in::StandIn;
    use super::*;
    use std::fs;

    #[test]
    fn a_phone_video_can_be_read_only_once_it_is_picked() {
        let google = StandIn::start();
        let video = google.shared_by_another_app("Screen recording.mp4", b"video");
        let folder = tempfile::tempdir().unwrap();
        let connected = google.connected();
        assert!(connected.download(&video, folder.path()).is_err());
        assert!(connected.find("mimeType != 'nothing'").unwrap().is_empty());

        let signed_in =
            google.google().pick_videos(None, |page| google.agree(page, &[&video])).unwrap();
        let drive = Drive::just_signed_in(google.google(), &signed_in);
        let path = drive.download(&signed_in.picked[0], folder.path()).unwrap();
        assert_eq!(path, folder.path().join("Screen recording.mp4"));
        assert_eq!(fs::read(&path).unwrap(), b"video");
        let modified: Timestamp =
            fs::metadata(&path).unwrap().modified().unwrap().try_into().unwrap();
        assert_eq!(modified, "2026-12-27T09:20:10Z".parse().unwrap());
    }

    #[test]
    fn a_busy_drive_is_asked_again() {
        let google = StandIn::start();
        google.fail_next(&[(503, ""), (429, ""), (403, "userRateLimitExceeded")]);
        assert_eq!(google.connected().account().unwrap(), "me@example.com");
    }

    #[test]
    fn a_refusal_is_reported_at_once_in_googles_words() {
        let google = StandIn::start();
        google.fail_next(&[(403, "storageQuotaExceeded")]);
        let error = google.connected().account().unwrap_err();
        assert_eq!(error.to_string(), "Google Drive refused: storageQuotaExceeded");
    }

    #[test]
    fn names_from_drive_stay_inside_the_folder() {
        assert_eq!(safe_name("../../etc/passwd"), "-..-etc-passwd");
        assert_eq!(safe_name(".."), "video");
        assert_eq!(safe_name("Screen recording 10:20.mp4"), "Screen recording 10-20.mp4");
    }
}
