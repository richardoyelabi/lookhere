//! What the window shows of a finished bundle, and what can be deleted from it.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use lookhere::bundle::Thread;
use lookhere::take::Picture;
use serde::{Deserialize, Serialize};

/// A bundle on screen.
pub struct Open {
    pub thread: Thread,
    pub folder: PathBuf,
    /// IDs of takes that are new or edited since they were last handed over.
    pub changed: Vec<String>,
}

#[derive(Serialize)]
pub struct Review {
    title: String,
    folder: PathBuf,
    /// Tokens to read the text and small pictures.
    tokens: u32,
    silent: bool,
    takes: Vec<TakeView>,
}

#[derive(Serialize)]
struct TakeView {
    device: String,
    started_at: String,
    duration_ms: u64,
    items: Vec<Item>,
}

#[derive(Serialize)]
struct Item {
    at_ms: u64,
    text: String,
    part: Part,
    /// As data URLs.
    pictures: Vec<String>,
}

/// Something that can be deleted.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// By its place in the narration of a take.
    Said { take: String, index: usize },
    /// By ID.
    Moment(String),
}

impl Open {
    /// A bundle that was just made.
    pub fn new(thread: Thread, folder: PathBuf) -> Self {
        let changed = thread.takes.iter().map(|take| take.id.clone()).collect();
        Self { thread, folder, changed }
    }

    pub fn review(&self) -> Review {
        let (_, tokens) = self.thread.index();
        let url =
            |picture: &Picture| format!("data:image/png;base64,{}", STANDARD.encode(&picture.png));
        let takes = self.thread.takes.iter().map(|take| {
            let said = take.narration.iter().enumerate().map(|(index, said)| Item {
                at_ms: said.from_ms,
                text: said.text.clone(),
                part: Part::Said { take: take.id.clone(), index },
                pictures: Vec::new(),
            });
            let moments = take.moments.iter().map(|moment| Item {
                at_ms: moment.at_ms,
                text: moment.line.clone(),
                part: Part::Moment(moment.id.clone()),
                pictures: [&moment.look, &moment.screen].into_iter().flatten().map(url).collect(),
            });
            let mut items: Vec<Item> = said.chain(moments).collect();
            items.sort_by_key(|item| item.at_ms);
            TakeView {
                device: take.device.clone(),
                started_at: take.started_at.to_string(),
                duration_ms: take.duration_ms,
                items,
            }
        });
        Review {
            title: self.thread.title.clone(),
            folder: self.folder.clone(),
            tokens: tokens.index + tokens.look,
            silent: self.thread.takes.iter().all(|take| take.narration.is_empty()),
            takes: takes.collect(),
        }
    }

    pub fn delete(&mut self, part: &Part) {
        for take in &mut self.thread.takes {
            let before = (take.narration.len(), take.moments.len());
            match part {
                Part::Said { take: id, index }
                    if *id == take.id && *index < take.narration.len() =>
                {
                    take.narration.remove(*index);
                }
                Part::Said { .. } => (),
                Part::Moment(id) => take.moments.retain(|moment| moment.id != *id),
            }
            let after = (take.narration.len(), take.moments.len());
            if before != after && !self.changed.contains(&take.id) {
                self.changed.push(take.id.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::take;

    fn open() -> Open {
        let thread = Thread::join("One", vec![take(&["First.", "Second."])]).unwrap();
        Open { thread, folder: "/tmp/one".into(), changed: Vec::new() }
    }

    #[test]
    fn speech_and_moments_are_shown_in_time_order() {
        let review = open().review();
        let texts: Vec<&str> =
            review.takes[0].items.iter().map(|item| item.text.as_str()).collect();
        assert_eq!(texts, ["First.", "\"Thing 1\" appeared", "Second.", "\"Thing 2\" appeared"]);
        assert_eq!(review.takes[0].items[1].pictures, ["data:image/png;base64,AQ=="]);
        assert!(!review.silent && review.tokens > 0);
    }

    #[test]
    fn only_what_was_chosen_is_deleted() {
        let mut open = open();
        open.delete(&Part::Said { take: "k3f9".into(), index: 7 });
        assert!(open.changed.is_empty());
        open.delete(&Part::Said { take: "k3f9".into(), index: 0 });
        assert_eq!(open.changed, ["k3f9"]);
        open.delete(&Part::Moment("k3f9-02".into()));
        let take = &open.thread.takes[0];
        assert_eq!((take.narration.len(), take.moments.len()), (1, 1));
        assert_eq!(
            (take.narration[0].text.as_str(), take.moments[0].id.as_str()),
            ("Second.", "k3f9-01")
        );
    }
}
