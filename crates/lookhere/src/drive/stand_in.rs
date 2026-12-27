//! A small imitation of Google for tests: sign-in, the picker, and Drive with the `drive.file` rule
//! that an app sees only files it made or the user picked. It is built from Google's documentation,
//! so it shows that our side is consistent, not that Google behaves this way.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tiny_http::{Header, Method, Request, Response, Server};
use url::Url;

use super::{Client, Connection, Drive, Google};

/// Few enough that every listing in the tests needs several pages.
const PAGE: usize = 2;

type Parameters = HashMap<String, String>;

#[derive(Clone, Default)]
struct Stored {
    name: String,
    mime: String,
    parents: Vec<String>,
    properties: BTreeMap<String, String>,
    bytes: Vec<u8>,
    trashed: bool,
    visible: bool,
}

#[derive(Default)]
struct State {
    files: BTreeMap<String, Stored>,
    asked: Parameters,
    codes: HashMap<String, Parameters>,
    failures: VecDeque<(u16, String)>,
    requests_left: Option<usize>,
}

pub struct StandIn {
    address: String,
    server: Arc<Server>,
    state: Arc<Mutex<State>>,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.server.unblock();
    }
}

impl StandIn {
    pub fn start() -> Self {
        let server = Arc::new(Server::http("127.0.0.1:0").unwrap());
        let address = format!("http://{}", server.server_addr());
        let state = Arc::new(Mutex::new(State::default()));
        let (listening, shared) = (server.clone(), state.clone());
        std::thread::spawn(move || {
            for mut request in listening.incoming_requests() {
                let mut body = Vec::new();
                request.as_reader().read_to_end(&mut body).unwrap();
                let (status, body) = answer(&mut shared.lock().unwrap(), &request, &body);
                let json = Header::from_bytes("Content-Type", "application/json").unwrap();
                let _ = request
                    .respond(Response::from_data(body).with_status_code(status).with_header(json));
            }
        });
        Self { address, server, state }
    }

    pub fn google(&self) -> Google {
        let client = Client { id: "lookhere".into(), secret: Some("not really secret".into()) };
        Google {
            sign_in: format!("{}/auth", self.address),
            token: format!("{}/token", self.address),
            drive: self.address.clone(),
            pause: Duration::from_millis(1),
            ..Google::new(client)
        }
    }

    pub fn connected(&self) -> Drive {
        Drive::new(self.google(), &Connection { refresh_token: "refresh".into() })
    }

    /// Act as the user: agree, and pick these files if the page offers to.
    pub fn agree(&self, page: &str, pick: &[&str]) {
        let asked: Parameters = Url::parse(page).unwrap().query_pairs().into_owned().collect();
        let mut state = self.state.lock().unwrap();
        for id in pick {
            if let Some(file) = state.files.get_mut(*id) {
                file.visible = true;
            }
        }
        state.codes.insert("4/code".into(), asked.clone());
        state.asked = asked.clone();
        drop(state);
        let pick = pick.join(",");
        let mut answer = vec![("code", "4/code")];
        if !pick.is_empty() {
            answer.push(("picked_file_ids", &pick));
        }
        go_back(&asked, &answer);
    }

    pub fn refuse(&self, page: &str) {
        let asked = Url::parse(page).unwrap().query_pairs().into_owned().collect();
        go_back(&asked, &[("error", "access_denied")]);
    }

    pub fn asked(&self) -> Parameters {
        self.state.lock().unwrap().asked.clone()
    }

    pub fn shared_by_another_app(&self, name: &str, bytes: &[u8]) -> String {
        let file = Stored {
            name: name.into(),
            mime: "video/mp4".into(),
            bytes: bytes.into(),
            ..Stored::default()
        };
        add(&mut self.state.lock().unwrap(), file)
    }

    pub fn fail_next(&self, failures: &[(u16, &str)]) {
        let failures = failures.iter().map(|(status, reason)| (*status, reason.to_string()));
        self.state.lock().unwrap().failures.extend(failures);
    }

    pub fn lose_connection_after(&self, requests: usize) {
        self.state.lock().unwrap().requests_left = Some(requests);
    }

    pub fn restore_connection(&self) {
        self.state.lock().unwrap().requests_left = None;
    }

    pub fn count(&self) -> usize {
        self.state.lock().unwrap().files.len()
    }

    pub fn named(&self, name: &str) -> usize {
        let state = self.state.lock().unwrap();
        state.files.iter().filter(|(id, file)| file.name == name && !in_trash(&state, id)).count()
    }

    pub fn trash(&self, id: &str) {
        self.state.lock().unwrap().files.get_mut(id).unwrap().trashed = true;
    }
}

fn go_back(asked: &Parameters, answer: &[(&str, &str)]) {
    let state = [("state", asked["state"].as_str())];
    let url = Url::parse_with_params(&asked["redirect_uri"], state.iter().chain(answer)).unwrap();
    // The app reads this only after the page is open, so the browser must not wait for it here.
    std::thread::spawn(move || {
        ureq::get(url.as_str()).call().unwrap().body_mut().read_to_string().unwrap()
    });
}

fn add(state: &mut State, file: Stored) -> String {
    let id = format!("file{:03}", state.files.len());
    state.files.insert(id.clone(), file);
    id
}

fn in_trash(state: &State, id: &str) -> bool {
    state.files.get(id).is_some_and(|file| {
        file.trashed || file.parents.iter().any(|parent| in_trash(state, parent))
    })
}

fn describe(state: &State, id: &str) -> Value {
    let file = &state.files[id];
    json!({
        "id": id,
        "name": file.name,
        "mimeType": file.mime,
        "parents": file.parents,
        "properties": file.properties,
        "trashed": in_trash(state, id),
        // IDs count up, so later files are newer.
        "createdTime": format!("2026-12-27T09:20:10.{}Z", id.trim_start_matches("file")),
        "modifiedTime": "2026-12-27T09:20:10.000Z",
    })
}

fn failure(status: u16, reason: &str) -> (u16, Vec<u8>) {
    let error = json!({ "error": { "message": reason, "errors": [{ "reason": reason }] } });
    (status, error.to_string().into_bytes())
}

fn answer(state: &mut State, request: &Request, body: &[u8]) -> (u16, Vec<u8>) {
    let url = Url::parse("http://stand-in").unwrap().join(request.url()).unwrap();
    let parameters: Parameters = url.query_pairs().into_owned().collect();
    if url.path() == "/token" {
        return token(state, &url::form_urlencoded::parse(body).into_owned().collect());
    }
    if !request
        .headers()
        .iter()
        .any(|header| header.field.equiv("Authorization") && header.value == "Bearer access")
    {
        return failure(401, "authError");
    }
    if let Some(left) = &mut state.requests_left {
        if *left == 0 {
            return failure(503, "backendError");
        }
        *left -= 1;
    }
    if let Some((status, reason)) = state.failures.pop_front() {
        return failure(status, &reason);
    }
    let result = match (request.method(), url.path()) {
        (Method::Get, "/drive/v3/about") => json!({ "user": { "emailAddress": "me@example.com" } }),
        (Method::Get, "/drive/v3/files") => list(state, &parameters),
        (Method::Post, "/drive/v3/files") => {
            let id = add(state, stored(&serde_json::from_slice(body).unwrap(), &[]));
            describe(state, &id)
        }
        (Method::Post, "/upload/drive/v3/files") => {
            let (details, bytes) = parts(request, body);
            let id = add(state, stored(&details, bytes));
            describe(state, &id)
        }
        (method, path) => {
            let id = path.strip_prefix("/drive/v3/files/").unwrap().to_string();
            if !state.files.get(&id).is_some_and(|file| file.visible) {
                return failure(404, "notFound");
            }
            if *method == Method::Get && parameters.get("alt").is_some_and(|alt| alt == "media") {
                return (200, state.files[&id].bytes.clone());
            }
            if *method == Method::Patch {
                change(
                    state.files.get_mut(&id).unwrap(),
                    &parameters,
                    &serde_json::from_slice(body).unwrap(),
                );
            }
            describe(state, &id)
        }
    };
    (200, result.to_string().into_bytes())
}

fn token(state: &mut State, form: &Parameters) -> (u16, Vec<u8>) {
    let good = match form["grant_type"].as_str() {
        "refresh_token" => form["refresh_token"] == "refresh",
        _ => state.codes.remove(&form["code"]).is_some_and(|asked| {
            let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
            asked["code_challenge"] == challenge && asked["redirect_uri"] == form["redirect_uri"]
        }),
    };
    if !good || form["client_id"] != "lookhere" {
        return (400, br#"{ "error": "invalid_grant" }"#.to_vec());
    }
    let tokens = json!({
        "access_token": "access",
        "expires_in": 3599,
        "refresh_token": "refresh",
        "scope": "https://www.googleapis.com/auth/drive.file",
        "token_type": "Bearer",
    });
    (200, tokens.to_string().into_bytes())
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().map(|text| text.as_str().unwrap().into()).collect()
}

fn stored(details: &Value, bytes: &[u8]) -> Stored {
    let properties: BTreeMap<String, String> =
        serde_json::from_value(details["properties"].clone()).unwrap();
    for (key, value) in &properties {
        assert!(key.len() + value.len() <= 124, "Drive limits how long a property can be");
    }
    Stored {
        name: details["name"].as_str().unwrap().into(),
        mime: details["mimeType"].as_str().unwrap().into(),
        parents: match strings(&details["parents"]) {
            none if none.is_empty() => vec!["root".into()],
            parents => parents,
        },
        properties,
        bytes: bytes.into(),
        trashed: false,
        visible: true,
    }
}

fn change(file: &mut Stored, parameters: &Parameters, change: &Value) {
    let list = |name: &str| -> HashSet<String> {
        parameters.get(name).into_iter().flat_map(|ids| ids.split(',')).map(String::from).collect()
    };
    let removed = list("removeParents");
    file.parents.retain(|parent| !removed.contains(parent));
    file.parents.extend(list("addParents"));
    assert!(file.parents.len() <= 1, "Drive allows one folder per file");
    if let Some(trashed) = change["trashed"].as_bool() {
        file.trashed = trashed;
    }
}

/// Split a `multipart/related` body into its details and its content.
fn parts<'a>(request: &Request, body: &'a [u8]) -> (Value, &'a [u8]) {
    let kind = request.headers().iter().find(|header| header.field.equiv("Content-Type")).unwrap();
    let boundary = kind.value.as_str().strip_prefix("multipart/related; boundary=").unwrap();
    let find = |from: usize, text: &str| {
        from + body[from..].windows(text.len()).position(|bytes| bytes == text.as_bytes()).unwrap()
    };
    let details = find(0, "\r\n\r\n") + 4;
    let details_end = find(details, &format!("\r\n--{boundary}\r\n"));
    let content = find(details_end + 4, "\r\n\r\n") + 4;
    let content_end = find(content, &format!("\r\n--{boundary}--"));
    (serde_json::from_slice(&body[details..details_end]).unwrap(), &body[content..content_end])
}

fn list(state: &State, parameters: &Parameters) -> Value {
    let from: usize = parameters.get("pageToken").map_or(0, |token| token.parse().unwrap());
    let found: Vec<Value> = state
        .files
        .iter()
        .filter(|(id, file)| file.visible && matches(state, id, file, &parameters["q"]))
        .map(|(id, _)| describe(state, id))
        .collect();
    let mut page = json!({ "files": found.iter().skip(from).take(PAGE).collect::<Vec<_>>() });
    if found.len() > from + PAGE {
        page["nextPageToken"] = json!((from + PAGE).to_string());
    }
    page
}

/// The parts of Drive's search language that Lookhere uses.
fn matches(state: &State, id: &str, file: &Stored, query: &str) -> bool {
    let property = Regex::new(r"properties has \{ key='(\w+)' and value='(\w+)' \}").unwrap();
    let mut rest = query.to_string();
    if let Some(found) = property.captures(query) {
        if file.properties.get(&found[1]).map(String::as_str) != Some(&found[2]) {
            return false;
        }
        rest = rest.replace(&found[0], "trashed = false");
    }
    rest.split(" and ").all(|term| {
        let quoted = term.split('\'').nth(1).unwrap_or_default();
        match term {
            "trashed = false" => !in_trash(state, id),
            _ if term.starts_with("mimeType = ") => file.mime == quoted,
            _ if term.starts_with("mimeType != ") => file.mime != quoted,
            _ if term.ends_with(" in parents") => {
                file.parents.iter().any(|parent| parent == quoted)
            }
            _ => panic!("the stand-in does not know \"{term}\""),
        }
    })
}
