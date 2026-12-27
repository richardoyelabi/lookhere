//! Takes in Drive, and which of them tell one story.
//!
//! `Lookhere/<thread>/<take>/` holds each take as a bundle of its own. The folder a take sits in is
//! the thread it belongs to, so moving a take is moving its folder.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use sha2::{Digest, Sha256};

use super::api::{Drive, DriveFile, FOLDER};
use crate::bundle::Thread;
use crate::take::Take;

const HOME: &str = "Lookhere";
const DATA: &str = "thread.json";
/// A take joins a thread when no more than this passed between them.
const NEARBY: SignedDuration = SignedDuration::from_mins(30);

/// Marks what a file or folder is. Drive lets us search by it.
const KIND: &str = "lookhere";
const TAKE: &str = "take";
const STARTED: &str = "started";
const ENDED: &str = "ended";
/// Shows whether a take was edited since it was saved.
const CONTENT: &str = "content";

#[derive(Clone, Debug, PartialEq)]
pub struct SavedThread {
    pub title: String,
    /// In the order they started.
    pub takes: Vec<SavedTake>,
    folder: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTake {
    pub id: String,
    pub name: String,
    pub started_at: Timestamp,
    pub ended_at: Timestamp,
    folder: String,
    content: String,
}

impl SavedThread {
    /// Its address in the browser.
    pub fn link(&self) -> String {
        format!("https://drive.google.com/drive/folders/{}", self.folder)
    }

    fn started_at(&self) -> Timestamp {
        self.takes[0].started_at
    }

    fn time_from(&self, take: &Take) -> SignedDuration {
        let (started, ended) = (take.started_at, ended_at(take));
        let gap = |other: &SavedTake| {
            let after = started.duration_since(other.ended_at);
            let before = other.started_at.duration_since(ended);
            after.max(before).max(SignedDuration::ZERO)
        };
        self.takes.iter().map(gap).min().unwrap_or(SignedDuration::MAX)
    }
}

impl SavedTake {
    /// IDs are short, so two takes made years apart can share one.
    fn is(&self, take: &Take) -> bool {
        self.id == take.id && self.started_at == take.started_at
    }
}

fn ended_at(take: &Take) -> Timestamp {
    take.started_at + SignedDuration::from_millis(take.duration_ms as i64)
}

fn folder_name(take: &Take) -> String {
    let started =
        TimeZone::system().to_datetime(take.started_at).strftime("%Y-%m-%d %H.%M").to_string();
    format!("{started} {}", take.device)
}

/// Everything Lookhere has in this Drive.
struct Shelf {
    home: Option<String>,
    threads: Vec<SavedThread>,
    folders: HashMap<String, DriveFile>,
}

impl Drive {
    /// Every thread, latest first.
    pub fn threads(&self) -> Result<Vec<SavedThread>> {
        Ok(self.shelf()?.threads)
    }

    fn shelf(&self) -> Result<Shelf> {
        let folders: HashMap<String, DriveFile> = self
            .find(&format!("mimeType = '{FOLDER}'"))?
            .into_iter()
            .map(|folder| (folder.id.clone(), folder))
            .collect();
        // Two devices connected at the same moment can each make one. They agree on the older.
        let home = folders
            .values()
            .filter(|folder| folder.properties.get(KIND).is_some_and(|kind| kind == "home"))
            .min_by_key(|folder| (folder.created_time, &folder.id))
            .map(|folder| folder.id.clone());
        let mut threads: HashMap<&str, SavedThread> = HashMap::new();
        let mut seen = HashSet::new();
        let mut finished =
            self.find(&format!("properties has {{ key='{KIND}' and value='take' }}"))?;
        // If replacing a take was cut off, both copies are there and the newer one counts.
        finished.sort_by_key(|file| std::cmp::Reverse(file.created_time));
        for file in &finished {
            // Without both folders, someone rearranged this by hand in a way we cannot follow.
            let Some(take) = file.parents.first().and_then(|id| folders.get(id)) else { continue };
            let Some(thread) = take.parents.first().and_then(|id| folders.get(id)) else {
                continue;
            };
            let Some(saved) = saved_take(file, take) else { continue };
            if !seen.insert((saved.id.clone(), saved.started_at)) {
                continue;
            }
            let thread = threads.entry(&thread.id).or_insert_with(|| SavedThread {
                title: thread.name.clone(),
                takes: Vec::new(),
                folder: thread.id.clone(),
            });
            thread.takes.push(saved);
        }
        let mut threads: Vec<SavedThread> = threads.into_values().collect();
        for thread in &mut threads {
            thread.takes.sort_by_key(|take| take.started_at);
        }
        threads.sort_by_key(|thread| std::cmp::Reverse(thread.started_at()));
        Ok(Shelf { home, threads, folders })
    }

    /// Save every take that is not in Drive yet, and return the thread they are in now. They stay
    /// together, and join a thread recorded within half an hour of them. Takes already in Drive
    /// stay as they are, so an old copy cannot bring back what the user deleted on another device.
    ///
    /// `progress` hears how many files are done, and how many there are.
    pub fn save(&self, bundle: &Thread, progress: &dyn Fn(usize, usize)) -> Result<SavedThread> {
        self.put(bundle, false, progress)
    }

    /// The same, but takes that the user edited here replace the ones in Drive. The old ones go to
    /// Drive's trash.
    pub fn update(&self, bundle: &Thread, progress: &dyn Fn(usize, usize)) -> Result<SavedThread> {
        self.put(bundle, true, progress)
    }

    fn put(
        &self,
        bundle: &Thread,
        replace: bool,
        progress: &dyn Fn(usize, usize),
    ) -> Result<SavedThread> {
        let shelf = self.shelf()?;
        let mut waiting = Vec::new();
        for take in &bundle.takes {
            let saved =
                shelf.threads.iter().flat_map(|thread| &thread.takes).find(|saved| saved.is(take));
            let files = Files::of(take)?;
            if saved.is_none_or(|saved| replace && saved.content != files.content) {
                waiting.push((take, files));
            }
        }
        let mut thread = match shelf.place_for(bundle) {
            Some(thread) => thread.clone(),
            None => self.new_thread(shelf.home.as_deref(), &bundle.title)?,
        };
        let total = waiting.iter().map(|(_, files)| files.count()).sum();
        let done = Cell::new(0);
        let step = || {
            done.set(done.get() + 1);
            progress(done.get(), total);
        };
        for (take, files) in waiting {
            // An edited take stays in the thread it is in, even if the rest of the bundle is not.
            let current =
                shelf.threads.iter().find(|thread| thread.takes.iter().any(|saved| saved.is(take)));
            let folder = current.map_or(&thread.folder, |current| &current.folder).clone();
            let saved = self.upload_take(&folder, take, &files, &step)?;
            // The copy this replaces, or what was left when an earlier try was cut off.
            for old in shelf.folders.values().filter(|folder| is_folder_of(folder, take)) {
                self.trash(&old.id)?;
            }
            if folder == thread.folder {
                thread.takes.retain(|saved| !saved.is(take));
                thread.takes.push(saved);
            }
        }
        thread.takes.sort_by_key(|take| take.started_at);
        Ok(thread)
    }

    fn new_thread(&self, home: Option<&str>, title: &str) -> Result<SavedThread> {
        let home = match home {
            Some(home) => home.to_string(),
            None => self.make_folder(HOME, None, &[(KIND, "home")])?,
        };
        let folder = self.make_folder(title, Some(&home), &[(KIND, "thread")])?;
        Ok(SavedThread { title: title.into(), takes: Vec::new(), folder })
    }

    fn upload_take(
        &self,
        thread: &str,
        take: &Take,
        files: &Files,
        step: &dyn Fn(),
    ) -> Result<SavedTake> {
        let saved = SavedTake {
            id: take.id.clone(),
            name: folder_name(take),
            started_at: take.started_at,
            ended_at: ended_at(take),
            content: files.content.clone(),
            folder: String::new(),
        };
        let (started, ended) = (saved.started_at.to_string(), saved.ended_at.to_string());
        let marks = [
            (TAKE, saved.id.as_str()),
            (STARTED, &started),
            (ENDED, &ended),
            (CONTENT, &saved.content),
        ];
        let folder = self.make_folder(&saved.name, Some(thread), &marks)?;
        if let Err(error) = self.upload_files(&folder, files, &marks, step) {
            // Only tidying up. The first error is the one to report.
            let _ = self.trash(&folder);
            return Err(error);
        }
        Ok(SavedTake { folder, ..saved })
    }

    fn upload_files(
        &self,
        folder: &str,
        files: &Files,
        marks: &[(&str, &str)],
        step: &dyn Fn(),
    ) -> Result<()> {
        let mut inner: HashMap<&str, String> = HashMap::new();
        for (path, bytes) in &files.first {
            let (parent, name) = match path.split_once('/') {
                Some((parent, name)) => {
                    if !inner.contains_key(parent) {
                        inner.insert(parent, self.make_folder(parent, Some(folder), &[])?);
                    }
                    (inner[parent].as_str(), name)
                }
                None => (folder, path.as_str()),
            };
            let kind = if name.ends_with(".png") { "image/png" } else { "text/markdown" };
            self.upload(name, parent, kind, &[], bytes)?;
            step();
        }
        let marks = [marks, &[(KIND, "take")]].concat();
        self.upload(DATA, folder, "application/json", &marks, &files.last)?;
        step();
        Ok(())
    }

    /// Bring every take of a thread back as one bundle.
    pub fn fetch(&self, thread: &SavedThread) -> Result<Thread> {
        let takes = thread
            .takes
            .iter()
            .map(|take| {
                self.fetch_take(take)
                    .with_context(|| format!("could not read \"{}\" from Drive", take.name))
            })
            .collect::<Result<Vec<_>>>()?;
        Thread::join(&thread.title, takes)
    }

    fn fetch_take(&self, take: &SavedTake) -> Result<Take> {
        let copy = tempfile::tempdir()?;
        for file in self.inside(&take.folder)? {
            if file.mime_type != FOLDER {
                self.copy_to(copy.path(), &file)?;
            } else if matches!(file.name.as_str(), "look" | "screens") {
                let inner = copy.path().join(&file.name);
                fs::create_dir_all(&inner)?;
                for picture in self.inside(&file.id)? {
                    self.copy_to(&inner, &picture)?;
                }
            }
        }
        let mut takes = Thread::open(copy.path())?.takes;
        ensure!(takes.len() == 1, "it holds more than one recording");
        Ok(takes.remove(0))
    }

    fn copy_to(&self, folder: &Path, file: &DriveFile) -> Result<()> {
        let ours = file.name == DATA || file.name.ends_with(".png");
        if ours && !file.name.contains(['/', '\\', ':']) {
            fs::write(folder.join(&file.name), self.bytes(&file.id)?)?;
        }
        Ok(())
    }

    /// Put a take in another thread.
    pub fn move_take(&self, take: &SavedTake, to: &SavedThread) -> Result<()> {
        let parents = self.file(&take.folder)?.parents;
        if parents.contains(&to.folder) {
            return Ok(());
        }
        self.relocate(&take.folder, &parents, &to.folder)
    }

    /// Give a take a thread of its own.
    pub fn split_take(&self, take: &SavedTake, title: &str) -> Result<()> {
        let home = self.shelf()?.home;
        let thread = self.new_thread(home.as_deref(), title)?;
        self.move_take(take, &thread)
    }
}

fn saved_take(file: &DriveFile, folder: &DriveFile) -> Option<SavedTake> {
    Some(SavedTake {
        id: file.properties.get(TAKE)?.clone(),
        name: folder.name.clone(),
        started_at: file.properties.get(STARTED)?.parse().ok()?,
        ended_at: file.properties.get(ENDED)?.parse().ok()?,
        content: file.properties.get(CONTENT)?.clone(),
        folder: folder.id.clone(),
    })
}

fn is_folder_of(folder: &DriveFile, take: &Take) -> bool {
    folder.properties.get(TAKE) == Some(&take.id)
        && folder.properties.get(STARTED) == Some(&take.started_at.to_string())
}

/// A take as a bundle of its own.
struct Files {
    first: Vec<(String, Vec<u8>)>,
    /// `thread.json`. A take counts as saved once this is there, so other devices never see half
    /// of one.
    last: Vec<u8>,
    content: String,
}

impl Files {
    fn of(take: &Take) -> Result<Self> {
        let mut first = Thread::in_order(&take.device, vec![take.clone()])?.files()?;
        let mut digest = Sha256::new();
        for (path, bytes) in &first {
            digest.update(path);
            digest.update(bytes.len().to_le_bytes());
            digest.update(bytes);
        }
        let content = digest.finalize().iter().take(16).map(|byte| format!("{byte:02x}")).collect();
        let data = first
            .iter()
            .position(|(path, _)| path == DATA)
            .context("a bundle has a thread.json")?;
        let (_, last) = first.remove(data);
        Ok(Self { first, last, content })
    }

    fn count(&self) -> usize {
        self.first.len() + 1
    }
}

impl Shelf {
    /// Where a bundle's takes belong: where one of them already is, or else the nearest thread.
    fn place_for(&self, bundle: &Thread) -> Option<&SavedThread> {
        let holds_one = |thread: &&SavedThread| {
            bundle.takes.iter().any(|take| thread.takes.iter().any(|saved| saved.is(take)))
        };
        let distance = |thread: &SavedThread| {
            bundle
                .takes
                .iter()
                .map(|take| thread.time_from(take))
                .min()
                .unwrap_or(SignedDuration::MAX)
        };
        self.threads.iter().find(holds_one).or_else(|| {
            let nearest = self.threads.iter().min_by_key(|thread| distance(thread))?;
            (distance(nearest) <= NEARBY).then_some(nearest)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::stand_in::StandIn;
    use super::*;
    use crate::speech::Said;
    use crate::take::{Moment, Picture};

    fn take(id: &str, device: &str, started_at: &str) -> Take {
        let picture = |png: &[u8]| {
            Some(Picture { png: png.into(), width: 28, height: 28, area: [0, 0, 28, 28] })
        };
        Take {
            id: id.into(),
            device: device.into(),
            started_at: started_at.parse().unwrap(),
            duration_ms: 90_500,
            narration: vec![Said { from_ms: 0, to_ms: 900, text: "Look here.".into() }],
            moments: vec![Moment {
                id: format!("{id}-01"),
                at_ms: 500,
                line: "\"Saved\" appeared".into(),
                look: picture(b"look"),
                screen: picture(b"screen"),
            }],
            left_out: 1,
        }
    }

    fn quiet(_: usize, _: usize) {}

    fn one(title: &str, take: Take) -> Thread {
        Thread::join(title, vec![take]).unwrap()
    }

    fn laptop() -> Take {
        take("aaaa", "laptop", "2026-12-27T09:00:00Z")
    }

    fn phone() -> Take {
        take("bbbb", "Pixel 9", "2026-12-27T09:18:40Z")
    }

    fn titles(threads: &[SavedThread]) -> Vec<(&str, usize)> {
        threads.iter().map(|thread| (thread.title.as_str(), thread.takes.len())).collect()
    }

    #[test]
    fn takes_from_two_devices_come_back_as_one_bundle() {
        let google = StandIn::start();
        google.connected().save(&one("Slow orders", laptop()), &quiet).unwrap();
        // Another device has its own connection and knows nothing but what is in Drive.
        let other = google.connected();
        let joined = other.save(&one("Screen recording", phone()), &quiet).unwrap();
        assert_eq!((joined.title.as_str(), joined.takes.len()), ("Slow orders", 2));
        let threads = google.connected().threads().unwrap();
        assert_eq!(threads, [joined]);
        let bundle = other.fetch(&threads[0]).unwrap();
        assert_eq!(bundle.takes, [laptop(), phone()]);
        assert_eq!(bundle.title, "Slow orders");
    }

    #[test]
    fn a_take_joins_the_nearest_thread_within_half_an_hour_even_if_it_came_first() {
        let google = StandIn::start();
        let drive = google.connected();
        drive
            .save(&one("Morning", take("aaaa", "laptop", "2026-12-27T09:00:00Z")), &quiet)
            .unwrap();
        drive.save(&one("Later", take("bbbb", "laptop", "2026-12-27T09:50:00Z")), &quiet).unwrap();
        // 09:31:30 is 30 minutes after "Morning" ended, but only 17 before "Later" began.
        let nearest = drive
            .save(&one("Phone", take("cccc", "phone", "2026-12-27T09:31:30Z")), &quiet)
            .unwrap();
        assert_eq!(nearest.title, "Later");
        let just_too_late = take("dddd", "phone", "2026-12-27T10:21:31Z");
        drive.save(&one("Afternoon", just_too_late), &quiet).unwrap();
        let threads = drive.threads().unwrap();
        assert_eq!(titles(&threads), [("Afternoon", 1), ("Later", 2), ("Morning", 1)]);
    }

    #[test]
    fn recordings_made_into_one_bundle_stay_together() {
        let google = StandIn::start();
        let evening = take("bbbb", "phone", "2026-12-27T20:00:00Z");
        let bundle = Thread::join("All day", vec![laptop(), evening]).unwrap();
        google.connected().save(&bundle, &quiet).unwrap();
        assert_eq!(titles(&google.connected().threads().unwrap()), [("All day", 2)]);
    }

    #[test]
    fn saving_again_changes_nothing_but_a_reused_id_is_a_new_take() {
        let google = StandIn::start();
        let drive = google.connected();
        let first = drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
        let files = google.count();
        assert_eq!(drive.save(&one("Again", laptop()), &quiet).unwrap(), first);
        assert_eq!(google.count(), files);
        drive
            .save(&one("Next year", take("aaaa", "laptop", "2027-12-27T09:00:00Z")), &quiet)
            .unwrap();
        assert_eq!(titles(&drive.threads().unwrap()), [("Next year", 1), ("Slow orders", 1)]);
    }

    #[test]
    fn a_take_cut_off_while_saving_is_never_seen_and_can_be_saved_again() {
        let google = StandIn::start();
        let drive = google.connected();
        google.lose_connection_after(5);
        assert!(drive.save(&one("Slow orders", laptop()), &quiet).is_err());
        google.restore_connection();
        assert_eq!(drive.threads().unwrap(), []);
        drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
        let threads = drive.threads().unwrap();
        assert_eq!(titles(&threads), [("Slow orders", 1)]);
        assert_eq!(google.named(&folder_name(&laptop())), 1);
        assert_eq!(google.named("Lookhere"), 1);
        assert_eq!(drive.fetch(&threads[0]).unwrap().takes, [laptop()]);
    }

    #[test]
    fn a_take_can_be_moved_out_and_back() {
        let google = StandIn::start();
        let drive = google.connected();
        drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
        let both = drive.save(&one("Phone", phone()), &quiet).unwrap();
        drive.split_take(&both.takes[1], "Other story").unwrap();
        let threads = drive.threads().unwrap();
        assert_eq!(titles(&threads), [("Other story", 1), ("Slow orders", 1)]);
        drive.move_take(&threads[0].takes[0], &threads[1]).unwrap();
        assert_eq!(titles(&drive.threads().unwrap()), [("Slow orders", 2)]);
    }

    #[test]
    fn threads_deleted_in_drive_are_gone() {
        let google = StandIn::start();
        let drive = google.connected();
        let thread = drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
        google.trash(&thread.folder);
        assert_eq!(drive.threads().unwrap(), []);
        drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
        assert_eq!(drive.threads().unwrap().len(), 1);
    }

    #[test]
    fn an_edited_take_replaces_the_saved_one_where_it_is() {
        let google = StandIn::start();
        let drive = google.connected();
        drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
        let both = drive.save(&one("Phone", phone()), &quiet).unwrap();
        drive.split_take(&both.takes[1], "Other story").unwrap();

        let mut edited = laptop();
        edited.moments[0].look = None;
        let bundle = Thread::join("Slow orders", vec![edited.clone(), phone()]).unwrap();
        let steps = std::cell::RefCell::new(Vec::new());
        drive.update(&bundle, &|done, total| steps.borrow_mut().push((done, total))).unwrap();
        // Text, one whole screen and the data. The phone's take did not change.
        assert_eq!(*steps.borrow(), [(1, 3), (2, 3), (3, 3)]);
        let threads = drive.threads().unwrap();
        assert_eq!(titles(&threads), [("Other story", 1), ("Slow orders", 1)]);
        assert_eq!(drive.fetch(&threads[1]).unwrap().takes, [edited]);
        assert_eq!(google.named("aaaa-01.png"), 1);
    }

    #[test]
    fn an_old_copy_does_not_bring_back_what_was_deleted() {
        let google = StandIn::start();
        let drive = google.connected();
        let mut edited = laptop();
        edited.moments.clear();
        drive.update(&one("Slow orders", edited.clone()), &quiet).unwrap();
        let bundle = Thread::join("Both", vec![laptop(), phone()]).unwrap();
        let joined = drive.save(&bundle, &quiet).unwrap();
        assert_eq!(drive.fetch(&joined).unwrap().takes, [edited, phone()]);
    }

    #[test]
    fn a_replacement_that_was_cut_off_leaves_one_whole_take() {
        let mut edited = laptop();
        edited.narration.clear();
        for requests in 0.. {
            let google = StandIn::start();
            let drive = google.connected();
            drive.save(&one("Slow orders", laptop()), &quiet).unwrap();
            google.lose_connection_after(requests);
            let result = drive.update(&one("Slow orders", edited.clone()), &quiet);
            google.restore_connection();
            let threads = drive.threads().unwrap();
            assert_eq!(titles(&threads), [("Slow orders", 1)]);
            let kept = drive.fetch(&threads[0]).unwrap().takes;
            assert!(kept == [edited.clone()] || (result.is_err() && kept == [laptop()]));
            if result.is_ok() {
                break;
            }
        }
    }
}
