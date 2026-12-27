//! Save recordings to the person's Google Drive, and bring in ones from their other devices.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use lookhere::bundle::{Thread, free_folder};
use lookhere::drive::{Client, Connection, Drive, Google, SavedThread, add_from_drive};
use lookhere::maker::Maker;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use crate::app::{App, Stage};
use crate::{handoff, library};

/// A bundle to save to Drive. It is remembered between runs, so being offline or quitting early
/// only delays it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Upload {
    pub folder: PathBuf,
    /// IDs of the takes that are new or were edited here. The others may have been edited on
    /// another device since, so they are left alone.
    pub takes: Vec<String>,
}

impl Upload {
    /// What to save, or nothing if the bundle was deleted meanwhile.
    fn read(&self) -> Result<Option<Thread>> {
        if !self.folder.exists() {
            return Ok(None);
        }
        let mut thread = Thread::open(&self.folder)?;
        thread.takes.retain(|take| self.takes.contains(&take.id));
        Ok((!thread.takes.is_empty()).then_some(thread))
    }
}

#[derive(Default)]
pub struct Status {
    /// What is happening now, in words.
    busy: Option<String>,
    /// The same for uploads, which run beside everything else.
    uploading: Option<String>,
    /// Set while the person is in their browser.
    asking: Option<Google>,
    problem: Option<String>,
    stories: Option<Vec<SavedThread>>,
    /// Held while uploading, so that uploads take turns.
    turn: Arc<Mutex<()>>,
}

#[derive(Serialize)]
pub struct DriveView {
    connected: bool,
    busy: Option<String>,
    /// Whether something else can be started.
    free: bool,
    asking: bool,
    problem: Option<String>,
    /// How many bundles are still to be saved.
    waiting: usize,
    stories: Option<Vec<Story>>,
}

#[derive(Serialize)]
struct Story {
    title: String,
    link: String,
    started_at: String,
    recordings: usize,
}

fn google() -> Result<Google> {
    Ok(Google::new(Client::find()?))
}

fn drive() -> Result<Drive> {
    let connection = Connection::load(&Connection::file()?)?;
    Ok(Drive::new(google()?, &connection.context("Google Drive is not connected.")?))
}

fn is_connected() -> bool {
    Connection::file().and_then(|file| Connection::load(&file)).is_ok_and(|found| found.is_some())
}

fn open_browser(page: &str) {
    if let Err(error) = handoff::open(page) {
        eprintln!("{error:#}");
    }
}

/// Keep a bundle from Drive in the person's Lookhere folder, unless the same one is there already.
fn keep(thread: &Thread, library: &Path) -> Result<PathBuf> {
    let same = |folder: &PathBuf| Thread::open(folder).is_ok_and(|kept| kept.takes == thread.takes);
    if let Some(folder) = library::recent(library).into_iter().map(|entry| entry.folder).find(same)
    {
        return Ok(folder);
    }
    let folder = free_folder(library, &thread.title);
    thread.save(&folder)?;
    Ok(folder)
}

impl App {
    /// `None` when this copy of Lookhere was built without Google Drive.
    pub fn drive_view(&self) -> Option<DriveView> {
        Client::find().ok()?;
        let connected = is_connected();
        let state = self.lock();
        let status = &state.drive;
        let stories = status.stories.as_ref().map(|stories| {
            let stories = stories.iter().map(|story| Story {
                title: story.title.clone(),
                link: story.link(),
                started_at: story.takes[0].started_at.to_string(),
                recordings: story.takes.len(),
            });
            stories.collect()
        });
        Some(DriveView {
            connected,
            busy: status.busy.clone().or(status.uploading.clone()),
            free: status.busy.is_none(),
            asking: status.asking.is_some(),
            problem: status.problem.clone(),
            waiting: state.settings.uploads.len(),
            stories,
        })
    }

    fn change_drive(&self, change: impl FnOnce(&mut Status)) {
        change(&mut self.lock().drive);
        // Not "changed", because that would redraw a name while someone types it.
        let _ = self.handle.emit("drive", ());
    }

    /// Do something that takes a while, and show how it ended.
    fn work(&self, doing: &str, work: impl FnOnce(&App) -> Result<()> + Send + 'static) {
        let mut free = false;
        self.change_drive(|status| {
            free = status.busy.is_none();
            if free {
                status.busy = Some(doing.into());
                status.problem = None;
            }
        });
        if !free {
            return;
        }
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let app = handle.state::<App>();
            let result = work(&app);
            app.change_drive(|status| {
                status.busy = None;
                status.asking = None;
                status.problem = result.err().map(|error| format!("{error:#}"));
            });
        });
    }

    fn ask_in_browser(&self) -> Result<Google> {
        let google = google()?;
        self.change_drive(|status| status.asking = Some(google.clone()));
        Ok(google)
    }

    pub fn connect_drive(&self) {
        self.work("Sign in to Google in your browser", |app| {
            let signed_in = app.ask_in_browser()?.connect(open_browser)?;
            Connection { refresh_token: signed_in.refresh_token }.save(&Connection::file()?)
        });
    }

    pub fn stop_asking(&self) {
        if let Some(google) = &self.lock().drive.asking {
            google.cancel();
        }
    }

    pub fn disconnect_drive(&self) -> Result<()> {
        Connection::forget(&Connection::file()?)?;
        self.change_settings(|settings| settings.uploads.clear())?;
        self.change_drive(|status| {
            status.stories = None;
            status.problem = None;
        });
        Ok(())
    }

    /// Bring in a phone's video that is in Drive, with everything recorded around the same time.
    pub fn add_from_drive(&self) {
        self.work("Pick a video in your browser", |app| {
            let google = app.ask_in_browser()?;
            let step = |step: &str| {
                app.change_drive(|status| {
                    status.asking = None;
                    status.busy = Some(step.into());
                });
            };
            let mut maker = Maker::new(&step);
            let mut make = |video: &Path| maker.take(video, None);
            let progress = |done, total| step(&saving(done, total));
            let (drive, story) =
                add_from_drive(google, &Connection::file()?, open_browser, &mut make, &progress)?;
            app.show_story(&drive, &story)
        });
    }

    pub fn list_drive(&self) {
        self.work("Looking in Google Drive", |app| {
            let stories = drive()?.threads()?;
            app.change_drive(|status| status.stories = Some(stories));
            Ok(())
        });
    }

    pub fn open_story(&self, link: String) {
        self.work("Getting it from Google Drive", move |app| {
            let found = {
                let state = app.lock();
                let mut stories = state.drive.stories.iter().flatten();
                stories.find(|story| story.link() == link).cloned()
            };
            app.show_story(&drive()?, &found.context("It is no longer in the list.")?)
        });
    }

    fn show_story(&self, drive: &Drive, story: &SavedThread) -> Result<()> {
        let folder = keep(&drive.fetch(story)?, &library::folder()?)?;
        // Otherwise it waits under Recent, because the person is doing something else.
        if self.stage() == Stage::Idle { self.open(folder) } else { Ok(()) }
    }

    /// The person is done looking at the open bundle, or gave it to someone. Save what is new.
    pub fn hand_over(&self) {
        let connected = Client::find().is_ok() && is_connected();
        let upload = self.lock().open.as_mut().and_then(|open| {
            let takes = std::mem::take(&mut open.changed);
            (!takes.is_empty()).then(|| Upload { folder: open.folder.clone(), takes })
        });
        let Some(upload) = upload.filter(|_| connected) else { return };
        if let Err(error) = self.change_settings(|settings| settings.uploads.push(upload)) {
            eprintln!("{error:#}");
        }
        self.upload();
    }

    /// Save everything that is waiting. Whatever fails keeps waiting.
    pub fn upload(&self) {
        if self.settings().uploads.is_empty() || Client::find().is_err() {
            return;
        }
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let app = handle.state::<App>();
            let turn = app.lock().drive.turn.clone();
            let _turn = turn.lock().expect("no thread panics while uploading");
            let mut problem = None;
            for upload in app.settings().uploads {
                match app.upload_one(&upload) {
                    Ok(()) => {
                        let saved = app.change_settings(|settings| {
                            if let Some(index) =
                                settings.uploads.iter().position(|it| *it == upload)
                            {
                                settings.uploads.remove(index);
                            }
                        });
                        problem = problem.or(saved.err());
                    }
                    Err(error) => problem = Some(error),
                }
            }
            app.change_drive(|status| {
                status.uploading = None;
                status.problem =
                    problem.map(|error| format!("Not saved to Google Drive yet: {error:#}"));
            });
        });
    }

    fn upload_one(&self, upload: &Upload) -> Result<()> {
        let Some(thread) = upload.read()? else { return Ok(()) };
        let progress = |done, total| {
            self.change_drive(|status| status.uploading = Some(saving(done, total)));
        };
        drive()?.update(&thread, &progress)?;
        Ok(())
    }
}

fn saving(done: usize, total: usize) -> String {
    format!("Saving to Google Drive, {}%", done * 100 / total.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::take;

    fn two() -> Thread {
        let phone = lookhere::take::Take {
            id: "p7p7".into(),
            moments: Vec::new(),
            started_at: "2026-12-27T18:10:00Z".parse().unwrap(),
            ..take(&["And on the phone."])
        };
        Thread::join("Both", vec![take(&["Hello there."]), phone]).unwrap()
    }

    #[test]
    fn only_takes_changed_here_are_uploaded() {
        let library = tempfile::tempdir().unwrap();
        let folder = library.path().join("both");
        two().save(&folder).unwrap();
        let read = |takes: &[&str]| {
            let takes = takes.iter().map(ToString::to_string).collect();
            Upload { folder: folder.clone(), takes }.read().unwrap()
        };
        assert_eq!(read(&["p7p7"]).unwrap().takes, two().takes[1..]);
        assert!(read(&["gone"]).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(read(&["p7p7"]).is_none());
    }

    #[test]
    fn a_story_opened_twice_is_kept_once() {
        let library = tempfile::tempdir().unwrap();
        let first = keep(&two(), library.path()).unwrap();
        assert_eq!(keep(&two(), library.path()).unwrap(), first);
        let mut edited = two();
        edited.takes[1].narration.clear();
        assert_ne!(keep(&edited, library.path()).unwrap(), first);
    }
}
