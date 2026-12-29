//! What the window can ask for.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::app::{App, Stage};
use crate::drive::DriveView;
use crate::handoff::Agent;
use crate::keys::Keys;
use crate::review::{Part, Review};
use crate::{handoff, library, platform};

/// Problems reach the window as plain text.
type Answer<T> = Result<T, String>;

fn plain(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[derive(Serialize)]
struct AgentView {
    id: Agent,
    name: &'static str,
    takes_folder: bool,
}

impl From<Agent> for AgentView {
    fn from(agent: Agent) -> Self {
        Self { id: agent, name: agent.name(), takes_folder: agent.takes_folder() }
    }
}

#[derive(Serialize)]
pub struct View {
    system: &'static str,
    stage: Stage,
    review: Option<Review>,
    keys: Keys,
    knows_screen: bool,
    starts_at_login: bool,
    /// Agents on this computer that Lookhere can open.
    agents: Vec<AgentView>,
    agent: Option<AgentView>,
    agent_folder: Option<PathBuf>,
    recent: Vec<library::Entry>,
    drive: Option<DriveView>,
}

#[tauri::command(async)]
pub fn view(app: State<'_, App>) -> View {
    let stage = app.stage();
    let review =
        (stage == Stage::Review).then(|| app.with_open(|open| open.review()).ok()).flatten();
    View {
        system: std::env::consts::OS,
        recent: library::folder().map(|folder| library::recent(&folder)).unwrap_or_default(),
        stage,
        review,
        keys: app.keys(),
        knows_screen: app.settings().screen.is_some(),
        starts_at_login: platform::starts_at_login(),
        agents: Agent::found().into_iter().map(AgentView::from).collect(),
        agent: app.agent().map(AgentView::from),
        agent_folder: app.settings().agent_folder,
        drive: app.drive_view(),
    }
}

#[tauri::command]
pub fn toggle(app: State<'_, App>) {
    app.toggle();
}

#[tauri::command]
pub fn stop_and_send(app: State<'_, App>) {
    app.stop_and_send();
}

#[tauri::command]
pub fn try_again(handle: AppHandle, with_speech: bool) {
    std::thread::spawn(move || handle.state::<App>().make(with_speech));
}

#[tauri::command]
pub fn discard(app: State<'_, App>) {
    app.discard();
}

#[tauri::command(async)]
pub fn open(app: State<'_, App>, folder: PathBuf) -> Answer<()> {
    app.open(folder).map_err(plain)
}

#[tauri::command]
pub fn close_review(app: State<'_, App>) {
    app.close_review();
}

#[tauri::command(async)]
pub fn rename(app: State<'_, App>, title: String) -> Answer<()> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err("A recording needs a name.".into());
    }
    app.edit(|open| open.thread.title = title).map_err(plain)
}

#[tauri::command(async)]
pub fn delete(app: State<'_, App>, part: Part) -> Answer<()> {
    app.edit(|open| open.delete(&part)).map_err(plain)
}

#[tauri::command(async)]
pub fn delete_all(app: State<'_, App>) -> Answer<()> {
    let folder = app.with_open(|open| open.folder.clone()).map_err(plain)?;
    let zip = library::zip_path(&folder);
    let mut paths = vec![folder];
    paths.extend(zip.exists().then_some(zip));
    platform::trash(&paths).map_err(plain)?;
    app.leave_review();
    Ok(())
}

#[tauri::command]
pub fn copy_prompt(handle: AppHandle, app: State<'_, App>) -> Answer<()> {
    let prompt = app.with_open(|open| lookhere::bundle::prompt(&open.folder)).map_err(plain)?;
    handle
        .run_on_main_thread(move || platform::copy(&prompt))
        .map_err(|error| error.to_string())?;
    app.hand_over();
    Ok(())
}

#[tauri::command]
pub fn open_folder(app: State<'_, App>) -> Answer<()> {
    let opened = app.with_open(|open| handoff::open(&open.folder.to_string_lossy()));
    opened.and_then(|opened| opened).map_err(plain)
}

/// Save a zip beside the bundle and show where it is.
#[tauri::command(async)]
pub fn save_zip(app: State<'_, App>) -> Answer<PathBuf> {
    let saved = app.with_open(|open| {
        let path = library::zip_path(&open.folder);
        std::fs::write(&path, open.thread.zip()?)?;
        handoff::open(&path.parent().expect("zips sit in a folder").to_string_lossy())?;
        Ok(path)
    });
    let path = saved.and_then(|saved| saved).map_err(plain)?;
    app.hand_over();
    Ok(path)
}

#[tauri::command]
pub fn send(app: State<'_, App>) -> Answer<()> {
    app.send().map_err(plain)
}

#[tauri::command]
pub fn choose_agent(app: State<'_, App>, agent: Option<Agent>) -> Answer<()> {
    app.change_settings(|settings| settings.agent = agent).map_err(plain)?;
    app.changed();
    Ok(())
}

#[tauri::command]
pub async fn choose_agent_folder(app: State<'_, App>) -> Answer<()> {
    let chosen = platform::choose_folder("Which project should your agent start in?")
        .await
        .map_err(plain)?;
    if let Some(folder) = chosen {
        app.change_settings(|settings| settings.agent_folder = Some(folder)).map_err(plain)?;
        app.changed();
    }
    Ok(())
}

/// The desktop asks again next time.
#[tauri::command]
pub fn forget_screen(app: State<'_, App>) -> Answer<()> {
    app.change_settings(|settings| settings.screen = None).map_err(plain)?;
    app.changed();
    Ok(())
}

#[tauri::command]
pub fn start_at_login(app: State<'_, App>, wanted: bool) -> Answer<()> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    platform::start_at_login(&program, wanted).map_err(plain)?;
    app.changed();
    Ok(())
}

#[tauri::command]
pub fn quit(app: State<'_, App>) {
    app.quit();
}

#[tauri::command]
pub fn connect_drive(app: State<'_, App>) {
    app.connect_drive();
}

#[tauri::command]
pub fn stop_asking(app: State<'_, App>) {
    app.stop_asking();
}

#[tauri::command(async)]
pub fn disconnect_drive(app: State<'_, App>) -> Answer<()> {
    app.disconnect_drive().map_err(plain)
}

#[tauri::command]
pub fn add_from_drive(app: State<'_, App>) {
    app.add_from_drive();
}

#[tauri::command]
pub fn list_drive(app: State<'_, App>) {
    app.list_drive();
}

#[tauri::command]
pub fn open_story(app: State<'_, App>, link: String) {
    app.open_story(link);
}

#[tauri::command]
pub fn upload(app: State<'_, App>) {
    app.upload();
}
