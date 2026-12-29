//! What Lookhere is doing now, and everything that moves it on.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result};
use jiff::tz::TimeZone;
use lookhere::bundle::{Thread, free_folder};
use lookhere::maker::Maker;
use lookhere::models;
use lookhere::take::Take;
use serde::Serialize;
use tauri::async_runtime::spawn;
use tauri::{AppHandle, Emitter, Manager};

use crate::handoff::Agent;
use crate::keys::{Keys, Pressed};
use crate::platform::{self, Share, Streams};
use crate::recorder::{Recorder, Recording, Writer};
use crate::review::Open;
use crate::settings::{self, Settings};
use crate::{drive, library, window};

/// Long enough for a desktop to fade our window out of the picture.
const WINDOW_GONE: Duration = Duration::from_millis(400);
const FIRST_PICTURE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Stage {
    Idle,
    /// The desktop is asking which screen to share.
    Asking,
    Recording,
    Making {
        step: String,
    },
    Review,
    /// `kept` means the recording is still in memory, to try again.
    Failed {
        problem: String,
        kept: bool,
    },
}

pub struct App {
    pub(crate) handle: AppHandle,
    state: Mutex<State>,
}

pub(crate) struct State {
    stage: Stage,
    recorder: Option<Recorder>,
    /// Stop and send, instead of stop and review.
    send: bool,
    kept: Option<Recording>,
    pub(crate) open: Option<Open>,
    keys: Keys,
    pub(crate) settings: Settings,
    pub(crate) drive: drive::Status,
}

impl App {
    pub fn new(handle: AppHandle, settings: Settings) -> Self {
        let state = State {
            stage: Stage::Idle,
            recorder: None,
            send: false,
            kept: None,
            open: None,
            keys: Keys::default(),
            settings,
            drive: drive::Status::default(),
        };
        Self { handle, state: Mutex::new(state) }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no thread panics while holding this")
    }

    pub fn stage(&self) -> Stage {
        self.lock().stage.clone()
    }

    pub fn keys(&self) -> Keys {
        self.lock().keys.clone()
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut state = self.lock();
        change(&mut state.settings);
        state.settings.save(&settings::path()?)
    }

    fn enter(&self, stage: Stage) {
        eprintln!("{} {stage:?}", jiff::Timestamp::now());
        self.lock().stage = stage;
        self.changed();
    }

    /// Tell the window and the tray to look again.
    pub fn changed(&self) {
        let _ = self.handle.emit("changed", ());
        window::update_tray(&self.handle, &self.stage(), self.agent());
    }

    fn fail(&self, problem: &anyhow::Error) {
        eprintln!("{problem:#}");
        let kept = self.lock().kept.is_some();
        self.enter(Stage::Failed { problem: format!("{problem:#}"), kept });
        window::show(&self.handle);
    }

    pub fn listen_for_shortcuts(&self) {
        let handle = self.handle.clone();
        spawn(async move {
            let on_keys = |keys| {
                eprintln!("Listening for {keys:?}");
                let app = handle.state::<App>();
                app.lock().keys = keys;
                app.changed();
            };
            let on_press = |pressed| {
                let app = handle.state::<App>();
                match pressed {
                    Pressed::Record => app.toggle(),
                    Pressed::Highlight(held) => app.highlight(held),
                }
            };
            if let Err(error) = platform::shortcuts(&handle, on_keys, on_press).await {
                eprintln!("No shortcuts: {error:#}");
            }
        });
    }

    fn highlight(&self, held: bool) {
        if let Some(recorder) = &self.lock().recorder {
            recorder.highlight(held);
        }
    }

    /// Start, or stop. Does nothing while the desktop is asking or a bundle is being made.
    pub fn toggle(&self) {
        self.hand_over();
        let mut state = self.lock();
        match state.stage {
            Stage::Recording => {
                if let Some(recorder) = &state.recorder {
                    recorder.stop();
                }
            }
            Stage::Asking | Stage::Making { .. } => (),
            // Starting now would throw away a recording that could not be made into a bundle yet.
            Stage::Failed { kept: true, .. } => {
                drop(state);
                window::show(&self.handle);
            }
            Stage::Idle | Stage::Review | Stage::Failed { .. } => {
                state.stage = Stage::Asking;
                state.send = false;
                state.open = None;
                drop(state);
                self.changed();
                let handle = self.handle.clone();
                spawn(async move {
                    let app = handle.state::<App>();
                    if let Err(error) = app.record().await {
                        app.fail(&error);
                    }
                });
            }
        }
    }

    /// Without a chosen agent this is a plain stop, so the review opens.
    pub fn stop_and_send(&self) {
        let send = self.agent().is_some();
        let mut state = self.lock();
        if state.stage == Stage::Recording {
            state.send = send;
            if let Some(recorder) = &state.recorder {
                recorder.stop();
            }
        }
    }

    async fn record(&self) -> Result<()> {
        let token = self.settings().screen;
        let Some(share) = Share::ask(token.as_deref()).await? else {
            self.enter(Stage::Idle);
            return Ok(());
        };
        // Each one works once, so keep the new one.
        self.change_settings(|settings| settings.screen = share.token.clone())?;
        // The window is the only sign of recording on desktops that show none of their own.
        if platform::shows_recording().await && window::hide(&self.handle) {
            tokio::time::sleep(WINDOW_GONE).await;
        }
        let (recorder, writer) = Recorder::start()?;
        let streams = share.record(recorder.clone()).await?;
        self.lock().recorder = Some(recorder.clone());
        self.enter(Stage::Recording);

        let ended = tauri::async_runtime::spawn_blocking({
            let recorder = recorder.clone();
            move || recorder.wait()
        });
        let no_picture = async {
            tokio::time::sleep(FIRST_PICTURE).await;
            if recorder.has_started() {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            _ = ended => (),
            () = share.closed() => (),
            () = no_picture => (),
        }
        recorder.stop();
        self.enter(Stage::Making { step: "Finishing the recording".into() });
        share.close().await;
        self.lock().recorder = None;
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let app = handle.state::<App>();
            match finish(streams, recorder, writer) {
                Ok(recording) => {
                    app.lock().kept = Some(recording);
                    app.make(true);
                }
                Err(error) => app.fail(&error),
            }
        });
        if !self.lock().send {
            window::show(&self.handle);
        }
        Ok(())
    }

    /// Make a bundle from the recording in memory. Takes a while, so not for the main thread.
    pub fn make(&self, with_speech: bool) {
        let Some(recording) = self.lock().kept.take() else { return };
        self.enter(Stage::Making { step: "Starting".into() });
        let say = |step: &str| self.enter(Stage::Making { step: step.into() });
        let made = make_take(&recording, with_speech, &say).and_then(|take| {
            let title = library::title(&take, TimeZone::system());
            let thread = Thread::join(&title, vec![take])?;
            let folder = free_folder(&library::folder()?, &title);
            thread.save(&folder)?;
            Ok(Open::new(thread, folder))
        });
        match made {
            Ok(open) => {
                let send = {
                    let mut state = self.lock();
                    state.open = Some(open);
                    state.send
                };
                self.enter(Stage::Review);
                let sent = if send { self.send() } else { Ok(()) };
                if let Err(error) = &sent {
                    eprintln!("{error:#}");
                }
                if !send || sent.is_err() {
                    window::show(&self.handle);
                }
            }
            Err(error) => {
                self.lock().kept = Some(recording);
                self.fail(&error);
            }
        }
    }

    pub fn discard(&self) {
        self.lock().kept = None;
        self.enter(Stage::Idle);
    }

    pub fn open(&self, folder: PathBuf) -> Result<()> {
        let thread = Thread::open(&folder)?;
        self.hand_over();
        let mut state = self.lock();
        anyhow::ensure!(
            matches!(state.stage, Stage::Idle | Stage::Review),
            "Finish what is on screen first."
        );
        state.open = Some(Open { thread, folder, changed: Vec::new() });
        drop(state);
        self.enter(Stage::Review);
        Ok(())
    }

    pub fn close_review(&self) {
        self.hand_over();
        self.leave_review();
    }

    pub fn quit(&self) {
        // What cannot be saved to Drive before Lookhere is gone is saved the next time it starts.
        self.hand_over();
        self.handle.exit(0);
    }

    /// Close the open bundle without saving it to Drive.
    pub fn leave_review(&self) {
        let mut state = self.lock();
        if state.stage == Stage::Review {
            state.open = None;
            drop(state);
            self.enter(Stage::Idle);
        }
    }

    pub fn with_open<T>(&self, action: impl FnOnce(&mut Open) -> T) -> Result<T> {
        self.lock().open.as_mut().map(action).context("No recording is open.")
    }

    /// Change the open bundle and its files together. If saving fails, neither changes.
    pub fn edit(&self, change: impl FnOnce(&mut Open)) -> Result<()> {
        self.with_open(|open| {
            let before = open.thread.clone();
            change(open);
            let saved = library::replace(&open.thread, &open.folder);
            if saved.is_err() {
                open.thread = before;
            }
            saved
        })??;
        self.changed();
        Ok(())
    }

    /// The agent chosen in the settings, if it is still on this computer.
    pub fn agent(&self) -> Option<Agent> {
        self.settings().agent.filter(|agent| agent.is_here())
    }

    pub fn send(&self) -> Result<()> {
        let agent = self.agent().context("Choose an agent under Settings first.")?;
        let folder = self.settings().agent_folder;
        self.with_open(|open| agent.send(&open.folder, folder.as_ref()))??;
        self.hand_over();
        Ok(())
    }
}

fn finish(streams: Streams, recorder: Recorder, writer: Writer) -> Result<Recording> {
    let captured = streams.stop();
    let recording = recorder.finish(writer, platform::device_name());
    // What was captured before a problem is still worth keeping.
    if recording.is_err() {
        captured?;
    }
    recording
}

fn make_take(recording: &Recording, with_speech: bool, say: &dyn Fn(&str)) -> Result<Take> {
    let sound: &[f32] = if with_speech { &recording.sound } else { &[] };
    Maker::new(say).recorded(&recording.video, sound, &recording.highlights)
}

/// Fetch the models before they are needed, so the first recording is not kept waiting.
pub fn fetch_models() {
    std::thread::spawn(|| {
        for download in [&models::TEXT, &models::SPEECH] {
            if let Err(error) =
                models::folder().and_then(|folder| models::get(download, &folder, &|_| ()))
            {
                eprintln!("{error:#}");
            }
        }
    });
}
