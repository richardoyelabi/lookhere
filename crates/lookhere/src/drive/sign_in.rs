//! Sign in to Google in the user's browser, and let them pick files there on the same page.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig};
use url::Url;

/// Files Lookhere made and files the user picks. Nothing else in their Drive.
const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
/// What phones and computers record. The picker hides everything else.
const VIDEOS: &str = "video/mp4,video/quicktime,video/webm,video/x-matroska,video/3gpp";
const PATIENCE: Duration = Duration::from_secs(10 * 60);

/// Lookhere's own identity at Google, not the user's.
#[derive(Clone, Debug)]
pub struct Client {
    pub id: String,
    /// Google issues one for desktop apps but does not treat it as confidential.
    pub secret: Option<String>,
}

impl Client {
    /// From the environment, or built in. It is never in the repository.
    pub fn find() -> Result<Self> {
        let find = |name: &str, built_in: Option<&str>| {
            std::env::var(name).ok().or(built_in.map(String::from)).filter(|text| !text.is_empty())
        };
        let id = find("LOOKHERE_GOOGLE_CLIENT_ID", option_env!("LOOKHERE_GOOGLE_CLIENT_ID"));
        Ok(Self {
            id: id.context(
                "this copy of Lookhere was built without Google Drive. See docs/google-drive.md",
            )?,
            secret: find(
                "LOOKHERE_GOOGLE_CLIENT_SECRET",
                option_env!("LOOKHERE_GOOGLE_CLIENT_SECRET"),
            ),
        })
    }
}

#[derive(Clone, Debug)]
pub struct Google {
    pub(super) client: Client,
    pub(super) sign_in: String,
    pub(super) token: String,
    pub(super) drive: String,
    pub(super) agent: ureq::Agent,
    /// How long to wait before the first retry. It doubles each time.
    pub(super) pause: Duration,
    /// Shared by copies, so one can be kept to cancel what another is waiting for.
    pub(super) cancelled: Arc<AtomicBool>,
}

#[derive(Debug)]
pub struct SignedIn {
    pub refresh_token: String,
    pub(super) access: Access,
    /// IDs of the files the user picked, if they were asked to.
    pub picked: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Access {
    pub token: String,
    pub until: Instant,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
    #[serde(default)]
    scope: String,
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
    #[serde(default)]
    error_description: String,
}

impl Google {
    pub fn new(client: Client) -> Self {
        // The system's own certificates, so company networks work too.
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build()
            .new_agent();
        Self {
            client,
            sign_in: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            drive: "https://www.googleapis.com".into(),
            agent,
            pause: Duration::from_secs(1),
            cancelled: Arc::default(),
        }
    }

    /// Ask the user to let Lookhere keep files in their Drive. `open` shows them a web page.
    pub fn connect(&self, open: impl FnOnce(&str)) -> Result<SignedIn> {
        self.ask(&[], open)
    }

    /// Ask the user to pick videos in their Drive. `account` is their email address, if known, so
    /// Google does not ask which account to use.
    pub fn pick_videos(&self, account: Option<&str>, open: impl FnOnce(&str)) -> Result<SignedIn> {
        let mut extra =
            vec![("trigger_onepick", "true"), ("allow_multiple", "true"), ("mimetypes", VIDEOS)];
        extra.extend(account.map(|account| ("login_hint", account)));
        let signed_in = self.ask(&extra, open)?;
        ensure!(!signed_in.picked.is_empty(), "no video was picked");
        Ok(signed_in)
    }

    /// Stop waiting for the user to finish in their browser. Works on any copy of this.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    fn ask(&self, extra: &[(&str, &str)], open: impl FnOnce(&str)) -> Result<SignedIn> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let back = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let (state, verifier) = (random()?, random()?);
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let page = Url::parse_with_params(
            &self.sign_in,
            [
                ("client_id", self.client.id.as_str()),
                ("redirect_uri", &back),
                ("response_type", "code"),
                ("scope", SCOPE),
                ("state", &state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("access_type", "offline"),
                // Without this, Google leaves out the refresh token the second time.
                ("prompt", "consent"),
            ]
            .iter()
            .chain(extra),
        )?;
        open(page.as_str());
        let answer = wait_for_answer(&listener, &state, PATIENCE, &self.cancelled)?;
        let tokens = self.tokens(&[
            ("grant_type", "authorization_code"),
            ("code", &answer.code),
            ("code_verifier", &verifier),
            ("redirect_uri", &back),
        ])?;
        ensure!(
            tokens.scope.split(' ').any(|scope| scope == SCOPE),
            "Lookhere was not given permission to keep files in Drive"
        );
        Ok(SignedIn {
            access: access(&tokens),
            refresh_token: tokens.refresh_token.context("Google did not send a refresh token")?,
            picked: answer.picked,
        })
    }

    pub(super) fn refresh(&self, refresh_token: &str) -> Result<Access> {
        let tokens =
            self.tokens(&[("grant_type", "refresh_token"), ("refresh_token", refresh_token)])?;
        Ok(access(&tokens))
    }

    fn tokens(&self, form: &[(&str, &str)]) -> Result<Tokens> {
        let mut form = form.to_vec();
        form.push(("client_id", &self.client.id));
        form.extend(self.client.secret.as_deref().map(|secret| ("client_secret", secret)));
        let mut response =
            self.agent.post(&self.token).send_form(form).context("could not reach Google")?;
        let body = response.body_mut().read_to_vec()?;
        if response.status().is_success() {
            return serde_json::from_slice(&body).context("Google sent an unexpected answer");
        }
        match serde_json::from_slice::<Refusal>(&body) {
            Ok(refusal) if refusal.error == "invalid_grant" => {
                bail!("the connection to Google Drive has ended. Connect again")
            }
            Ok(refusal) => bail!("Google refused: {} {}", refusal.error, refusal.error_description),
            Err(_) => bail!("Google answered with an error ({})", response.status()),
        }
    }
}

fn access(tokens: &Tokens) -> Access {
    // Renew a minute early, so it cannot run out on the way.
    let lasts = Duration::from_secs(tokens.expires_in.saturating_sub(60));
    Access { token: tokens.access_token.clone(), until: Instant::now() + lasts }
}

fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| anyhow::anyhow!("no random numbers: {error}"))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

#[derive(Debug, PartialEq)]
struct Answer {
    code: String,
    picked: Vec<String>,
}

/// The browser comes back to a page on this computer with Google's answer.
fn wait_for_answer(
    listener: &TcpListener,
    state: &str,
    patience: Duration,
    cancelled: &AtomicBool,
) -> Result<Answer> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + patience;
    while Instant::now() < deadline {
        ensure!(!cancelled.load(Ordering::Relaxed), "signing in to Google was cancelled");
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        // Browsers also open spare connections and ask for an icon. Those are not the answer.
        if let Some(answer) = read_answer(stream, state) {
            return answer;
        }
    }
    bail!("nobody finished signing in to Google, so Lookhere stopped waiting")
}

fn read_answer(mut stream: TcpStream, state: &str) -> Option<Result<Answer>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    // Read all of it, because closing with unread data can lose the reply.
    let mut lines = BufReader::new((&stream).take(1 << 20)).lines();
    let request = lines.next()?.ok()?;
    lines.map_while(Result::ok).find(String::is_empty);
    let answer = parse_answer(&request, state);
    let (status, text) = match &answer {
        Some(Ok(_)) => ("200 OK", "Done. You can close this page and go back to Lookhere."),
        Some(Err(_)) => {
            ("200 OK", "Nothing was connected. You can close this page and go back to Lookhere.")
        }
        None => ("404 Not Found", ""),
    };
    // The answer counts even if the browser has already gone.
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    answer
}

fn parse_answer(request: &str, state: &str) -> Option<Result<Answer>> {
    let path = request.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let find = |name: &str| {
        url.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned())
    };
    if find("state")? != state {
        return None;
    }
    if let Some(error) = find("error") {
        return Some(Err(match error.as_str() {
            "access_denied" => anyhow::anyhow!("signing in to Google was cancelled"),
            _ => anyhow::anyhow!("Google refused: {error}"),
        }));
    }
    let picked = find("picked_file_ids").unwrap_or_default();
    Some(Ok(Answer {
        code: find("code")?,
        picked: picked.split(',').filter(|id| !id.is_empty()).map(String::from).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::stand_in::StandIn;
    use super::*;

    #[test]
    fn connecting_asks_for_lookheres_own_files_only() {
        let google = StandIn::start();
        let signed_in = google.google().connect(|page| google.agree(page, &[])).unwrap();
        assert_eq!(signed_in.picked, [""; 0]);
        assert!(google.google().refresh(&signed_in.refresh_token).is_ok());
        let asked = google.asked();
        assert_eq!(asked["scope"], SCOPE);
        assert!(!asked.contains_key("trigger_onepick"));
    }

    #[test]
    fn picking_shows_only_videos_and_returns_the_ones_picked() {
        let google = StandIn::start();
        let signed_in = google
            .google()
            .pick_videos(Some("me@example.com"), |page| google.agree(page, &["a1", "b2"]))
            .unwrap();
        assert_eq!(signed_in.picked, ["a1", "b2"]);
        let asked = google.asked();
        assert_eq!(asked["trigger_onepick"], "true");
        assert_eq!(asked["mimetypes"], VIDEOS);
        assert_eq!(asked["login_hint"], "me@example.com");
    }

    #[test]
    fn picking_nothing_is_an_error() {
        let google = StandIn::start();
        let error = google.google().pick_videos(None, |page| google.agree(page, &[])).unwrap_err();
        assert_eq!(error.to_string(), "no video was picked");
    }

    #[test]
    fn saying_no_is_reported_plainly() {
        let google = StandIn::start();
        let error = google.google().connect(|page| google.refuse(page)).unwrap_err();
        assert_eq!(error.to_string(), "signing in to Google was cancelled");
    }

    #[test]
    fn a_withdrawn_connection_says_to_connect_again() {
        let google = StandIn::start();
        let error = google.google().refresh("withdrawn").unwrap_err();
        assert!(error.to_string().contains("Connect again"));
    }

    #[test]
    fn answers_meant_for_someone_else_are_ignored() {
        assert!(parse_answer("GET /favicon.ico HTTP/1.1", "mine").is_none());
        assert!(parse_answer("GET /?state=other&code=1 HTTP/1.1", "mine").is_none());
        assert!(parse_answer("POST /?state=mine&code=1 HTTP/1.1", "mine").is_none());
        let answer =
            parse_answer("GET /?state=mine&code=4%2F1&picked_file_ids=a%2Cb HTTP/1.1", "mine");
        assert_eq!(
            answer.unwrap().unwrap(),
            Answer { code: "4/1".into(), picked: vec!["a".into(), "b".into()] }
        );
    }

    #[test]
    fn waiting_ends() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        // A spare connection that never says anything must not end the wait or hold it up for long.
        let _spare = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        assert!(
            wait_for_answer(&listener, "mine", Duration::from_millis(100), &AtomicBool::new(false))
                .is_err()
        );
    }

    #[test]
    fn waiting_can_be_cancelled_from_a_copy() {
        let google = StandIn::start().google();
        let copy = google.clone();
        let error = google.connect(|_| copy.cancel()).unwrap_err();
        assert_eq!(error.to_string(), "signing in to Google was cancelled");
    }
}
