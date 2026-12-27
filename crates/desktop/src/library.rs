//! Finished recordings, kept as bundles in the person's Lookhere folder.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lookhere::bundle::Thread;
use lookhere::take::Take;
use serde::{Deserialize, Serialize};

const LONGEST_TITLE: usize = 60;
const RECENT: usize = 8;

pub fn folder() -> Result<PathBuf> {
    let parent =
        dirs::document_dir().or_else(dirs::home_dir).context("There is no home folder.")?;
    Ok(parent.join("Lookhere"))
}

/// The first sentence said, or when it was recorded.
pub fn title(take: &Take, zone: TimeZone) -> String {
    let said = take.narration.iter().map(|said| said.text.as_str()).collect::<Vec<_>>().join(" ");
    let end = said.find(['.', '?', '!', '。', '？', '！']).unwrap_or(said.len());
    let sentence = said[..end].trim();
    if sentence.chars().filter(|c| c.is_alphanumeric()).count() < 4 {
        let at = take.started_at.to_zoned_datetime(zone);
        return at.strftime("Recording %-d %B %Y, %H:%M").to_string();
    }
    if sentence.chars().count() <= LONGEST_TITLE {
        return sentence.into();
    }
    let start: String = sentence.chars().take(LONGEST_TITLE).collect();
    let whole_words = start.rfind(' ').map_or(start.as_str(), |space| &start[..space]);
    format!("{}…", whole_words.trim_end_matches([',', ' ']))
}

/// Save changes to a bundle, so that nothing deleted is left behind, and nothing is lost if
/// writing fails halfway.
pub fn replace(thread: &Thread, folder: &Path) -> Result<()> {
    let beside = |ending: &str| {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        folder.with_file_name(format!(".{name}.{ending}"))
    };
    let (new, old) = (beside("new"), beside("old"));
    for leftover in [&new, &old] {
        if leftover.exists() {
            fs::remove_dir_all(leftover)?;
        }
    }
    thread.save(&new)?;
    fs::rename(folder, &old)?;
    if let Err(error) = fs::rename(&new, folder) {
        fs::rename(&old, folder)?;
        return Err(error.into());
    }
    let zip = zip_path(folder);
    if zip.exists() {
        fs::write(zip, thread.zip()?)?;
    }
    Ok(fs::remove_dir_all(&old)?)
}

pub fn zip_path(folder: &Path) -> PathBuf {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    folder.with_file_name(format!("{name}.zip"))
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Entry {
    pub title: String,
    pub started_at: Timestamp,
    pub folder: PathBuf,
}

#[derive(Deserialize)]
struct Summary {
    title: String,
    takes: Vec<Started>,
}

#[derive(Deserialize)]
struct Started {
    started_at: Timestamp,
}

/// The latest bundles, newest first. Anything else in the folder is ignored.
pub fn recent(library: &Path) -> Vec<Entry> {
    let Ok(found) = fs::read_dir(library) else { return Vec::new() };
    let mut found: Vec<Entry> = found
        .filter_map(|item| {
            let item = item.ok()?;
            if item.file_name().to_string_lossy().starts_with('.') {
                return None;
            }
            let folder = item.path();
            let summary = fs::read(folder.join("thread.json")).ok()?;
            let summary: Summary = serde_json::from_slice(&summary).ok()?;
            let started_at = summary.takes.first()?.started_at;
            Some(Entry { title: summary.title, started_at, folder })
        })
        .collect();
    found.sort_by_key(|entry| std::cmp::Reverse(entry.started_at));
    found.truncate(RECENT);
    found
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use lookhere::speech::Said;
    use lookhere::take::{Moment, Picture};

    pub fn take(said: &[&str]) -> Take {
        let narration = said.iter().enumerate().map(|(index, text)| {
            let from_ms = index as u64 * 5000;
            Said { from_ms, to_ms: from_ms + 4000, text: text.to_string() }
        });
        let moment = |index: u64| Moment {
            id: format!("k3f9-0{index}"),
            at_ms: index * 4000,
            line: format!("\"Thing {index}\" appeared"),
            look: Some(Picture { png: vec![index as u8], width: 28, height: 28, area: [0; 4] }),
            screen: None,
        };
        Take {
            id: "k3f9".into(),
            device: "laptop".into(),
            started_at: "2026-12-27T18:05:00Z".parse().unwrap(),
            duration_ms: 20_000,
            narration: narration.collect(),
            moments: vec![moment(1), moment(2)],
            left_out: 0,
        }
    }

    #[test]
    fn titles_come_from_the_first_sentence_or_the_time() {
        let title = |said: &[&str]| title(&take(said), TimeZone::fixed(jiff::tz::offset(1)));
        assert_eq!(
            title(&["The save button", "does nothing. Look."]),
            "The save button does nothing"
        );
        assert_eq!(title(&[]), "Recording 27 December 2026, 19:05");
        assert_eq!(title(&["Um."]), "Recording 27 December 2026, 19:05");
        let long = title(&[
            "I want to show you how the orders page behaves, when I filter it by unpaid orders",
        ]);
        assert_eq!(long, "I want to show you how the orders page behaves, when I…");
    }

    #[test]
    fn a_deleted_moment_leaves_nothing_behind() {
        let library = tempfile::tempdir().unwrap();
        let folder = library.path().join("one");
        let mut thread = Thread::join("One", vec![take(&["Hello there."])]).unwrap();
        thread.save(&folder).unwrap();
        fs::write(zip_path(&folder), thread.zip().unwrap()).unwrap();
        let before = fs::metadata(zip_path(&folder)).unwrap().len();
        thread.takes[0].moments.remove(0);
        replace(&thread, &folder).unwrap();
        assert!(!folder.join("look/k3f9-01.png").exists());
        assert!(folder.join("look/k3f9-02.png").exists());
        assert!(!fs::read_to_string(folder.join("index.md")).unwrap().contains("Thing 1"));
        assert!(fs::metadata(zip_path(&folder)).unwrap().len() < before);
        assert_eq!(fs::read_dir(library.path()).unwrap().count(), 2);
    }

    #[test]
    fn recent_lists_bundles_only_newest_first() {
        let library = tempfile::tempdir().unwrap();
        for (name, day) in [("older", 1), ("newer", 2)] {
            let mut take = take(&[]);
            take.started_at = format!("2026-12-0{day}T10:00:00Z").parse().unwrap();
            Thread::join(name, vec![take]).unwrap().save(&library.path().join(name)).unwrap();
        }
        fs::create_dir(library.path().join("something else")).unwrap();
        let titles: Vec<String> =
            recent(library.path()).into_iter().map(|entry| entry.title).collect();
        assert_eq!(titles, ["newer", "older"]);
        assert!(recent(&library.path().join("missing")).is_empty());
    }
}
