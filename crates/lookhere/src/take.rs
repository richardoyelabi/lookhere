//! One recording on one device, reduced to what was said and the moments worth knowing about.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read};

use anyhow::{Context, Result};
use image::imageops::{self, FilterType};
use image::{ImageFormat, Rgb, RgbImage};
use jiff::Timestamp;
use sha2::{Digest, Sha256};

use crate::changes::{SAMPLES_PER_SECOND, Watcher};
use crate::choose::{Choice, Crop, choose};
use crate::geometry::Rect;
use crate::moments::{Pause, Recording, Scene, guess_scale};
use crate::redact;
use crate::screen_text::{ReadText, read_screen};
use crate::speech::Said;
use crate::video::{Source, Video};

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Where it sits on the recorded screen: left, top, right, bottom, in video pixels.
    pub area: [u32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub id: String,
    pub at_ms: u64,
    pub line: String,
    pub look: Option<Picture>,
    pub screen: Option<Picture>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub id: String,
    pub device: String,
    pub started_at: Timestamp,
    pub duration_ms: u64,
    pub narration: Vec<Said>,
    pub moments: Vec<Moment>,
    /// Screen changes seen but not listed.
    pub left_out: usize,
}

/// The person held the highlight shortcut while talking about something.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub from_ms: u64,
    pub to_ms: u64,
    /// Where the pointer went, in video pixels. Empty if the system does not say.
    pub path: Vec<(f32, f32)>,
}

/// Four letters and digits that look random but are the same each time for the same recording.
fn take_id(source: &Source) -> Result<String> {
    const START: usize = 1 << 20;
    let mut start = Vec::new();
    let size = match source {
        Source::File(path) => {
            let file = File::open(path)?;
            let size = file.metadata()?.len();
            file.take(START as u64).read_to_end(&mut start)?;
            size
        }
        Source::Memory(bytes) => {
            start.extend_from_slice(&bytes[..bytes.len().min(START)]);
            bytes.len() as u64
        }
    };
    let digest = Sha256::new().chain_update(size.to_le_bytes()).chain_update(&start).finalize();
    // Letters that are easily confused are left out.
    let alphabet = b"abcdefghjkmnpqrstuvwxyz23456789";
    Ok(digest
        .iter()
        .take(4)
        .map(|byte| alphabet[usize::from(*byte) % alphabet.len()] as char)
        .collect())
}

/// Turn a video into a take. Only text and pictures with secrets hidden come out.
pub fn make(
    video: &Video,
    narration: Vec<Said>,
    highlights: &[Highlight],
    reader: &dyn ReadText,
    say: &dyn Fn(&str),
) -> Result<Take> {
    say("Watching for changes");
    let mut watcher = Watcher::new(video.watch_factor());
    video.watch(|frame| watcher.push(frame))?;
    let changes = watcher.finish();

    say(&format!("Reading {} screens", changes.states.len()));
    let shots: Vec<usize> = changes.states.iter().map(|state| state.shot).collect();
    let mut scenes: Vec<Scene> = Vec::new();
    let mut secrets: HashMap<usize, Vec<Rect>> = HashMap::new();
    let mut previous = None;
    video.frames(&shots, |_, frame| {
        let state = &changes.states[scenes.len()];
        let (text, seen) = read_screen(reader, frame, previous.as_ref())?;
        previous = Some(seen);
        secrets.insert(state.shot, text.secrets);
        scenes.push(Scene {
            at_ms: video.samples_to_ms(state.at),
            shot: state.shot,
            lines: text.lines,
            regions: state.regions.clone(),
            share: state.share,
            same_as: state.same_as,
        });
        Ok(())
    })?;
    drop(previous);
    anyhow::ensure!(!scenes.is_empty(), "{} has no pictures", video.source.name());

    let pauses: Vec<Pause> = changes
        .rests
        .iter()
        .map(|rest| Pause {
            from_ms: video.samples_to_ms(rest.from),
            to_ms: video.samples_to_ms(rest.to),
            shot: (rest.from + SAMPLES_PER_SECOND / 2).min(rest.to - 1),
            at: rest.at,
        })
        .collect();
    let narration: Vec<Said> =
        narration.into_iter().map(|said| Said { text: redact::text(&said.text), ..said }).collect();
    let screen = (video.width as f32, video.height as f32);
    let scale = guess_scale(scenes.iter().flat_map(|scene| &scene.lines));
    let candidates = Recording {
        scenes: &scenes,
        pauses: &pauses,
        highlights,
        narration: &narration,
        duration_ms: video.duration_ms,
        width: screen.0,
        height: screen.1,
        scale,
    }
    .candidates();
    let choice = choose(candidates, &narration, video.duration_ms, scale, screen);
    say("Saving pictures");
    let id = take_id(&video.source)?;
    let left_out = choice.left_out;
    let moments = picture_moments(video, choice, &id, reader, &secrets)?;
    Ok(Take {
        id,
        device: video.device.clone(),
        started_at: video.started_at,
        duration_ms: video.duration_ms,
        narration,
        moments,
        left_out,
    })
}

/// Every picture is cut from a frame that was itself searched for secrets.
fn picture_moments(
    video: &Video,
    choice: Choice,
    id: &str,
    reader: &dyn ReadText,
    known_secrets: &HashMap<usize, Vec<Rect>>,
) -> Result<Vec<Moment>> {
    let mut wanted: HashMap<usize, Vec<Crop>> = HashMap::new();
    for chosen in &choice.moments {
        let crops = [&chosen.look, &chosen.screen].into_iter().flatten().cloned();
        wanted.entry(chosen.candidate.shot).or_default().extend(crops);
    }
    wanted.retain(|_, crops| !crops.is_empty());
    let shots: Vec<usize> = wanted.keys().copied().collect();
    let mut pictures: Vec<(usize, Crop, Picture)> = Vec::new();
    let mut previous = None;
    video.frames(&shots, |shot, mut frame| {
        let secrets = match known_secrets.get(&shot) {
            Some(known) => known.clone(),
            None => {
                let (text, seen) = read_screen(reader, frame.clone(), previous.as_ref())?;
                previous = Some(seen);
                text.secrets
            }
        };
        for secret in &secrets {
            cover(&mut frame, secret);
        }
        for crop in &wanted[&shot] {
            pictures.push((shot, crop.clone(), cut(&frame, crop)?));
        }
        Ok(())
    })?;
    let find = |shot: usize, crop: &Option<Crop>| {
        let crop = crop.as_ref()?;
        let found = pictures.iter().find(|(at, other, _)| *at == shot && other == crop)?;
        Some(found.2.clone())
    };
    Ok(choice
        .moments
        .iter()
        .enumerate()
        .map(|(index, chosen)| Moment {
            id: format!("{id}-{:02}", index + 1),
            at_ms: chosen.candidate.at_ms,
            line: chosen.candidate.line.clone(),
            look: find(chosen.candidate.shot, &chosen.look),
            screen: find(chosen.candidate.shot, &chosen.screen),
        })
        .collect())
}

fn cover(frame: &mut RgbImage, secret: &Rect) {
    let edge = |value: f32, limit: u32| (value.max(0.0) as u32).min(limit);
    for y in edge(secret.top, frame.height())..edge(secret.bottom.ceil(), frame.height()) {
        for x in edge(secret.left, frame.width())..edge(secret.right.ceil(), frame.width()) {
            frame.put_pixel(x, y, Rgb([90, 90, 90]));
        }
    }
}

fn cut(frame: &RgbImage, crop: &Crop) -> Result<Picture> {
    let area = &crop.area;
    let part = imageops::crop_imm(
        frame,
        area.left as u32,
        area.top as u32,
        area.width().round() as u32,
        area.height().round() as u32,
    )
    .to_image();
    let small = if part.dimensions() == (crop.width, crop.height) {
        part
    } else {
        imageops::resize(&part, crop.width, crop.height, FilterType::CatmullRom)
    };
    let mut png = Vec::new();
    small
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .context("could not save a picture")?;
    let area = [area.left, area.top, area.right, area.bottom].map(|edge| edge.round() as u32);
    Ok(Picture { png, width: crop.width, height: crop.height, area })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_text::TextLine;
    use crate::video;

    /// Sees one card number in the middle of every frame.
    struct CardReader;

    impl ReadText for CardReader {
        fn find(&self, _: &RgbImage) -> Result<Vec<Rect>> {
            Ok(vec![Rect::new(60.0, 80.0, 250.0, 104.0)])
        }

        fn read(&self, _: &RgbImage, places: &[Rect]) -> Result<Vec<Option<TextLine>>> {
            let text = "4242 4242 4242 4242".to_string();
            let letters = (0..=19).map(|i| 60.0 + i as f32 * 10.0).collect();
            Ok(places
                .iter()
                .map(|p| {
                    Some(TextLine { text: text.clone(), rect: *p, letters: Vec::clone(&letters) })
                })
                .collect())
        }
    }

    #[test]
    fn a_take_never_holds_a_secret_in_words_or_pictures() {
        let folder = tempfile::tempdir().unwrap();
        let video = video::open(&video::tests::uneven_video(folder.path())).unwrap();
        let said = Said { from_ms: 0, to_ms: 3000, text: "It is 4242 4242 4242 4242.".into() };
        let take = make(&video, vec![said], &[], &CardReader, &|_| ()).unwrap();
        assert!(
            !format!(
                "{:?}{:?}",
                take.narration,
                take.moments.iter().map(|m| &m.line).collect::<Vec<_>>()
            )
            .contains("4242")
        );
        assert_eq!(take.narration[0].text, "It is [card number hidden].");
        let screen = take.moments.iter().filter_map(|m| m.screen.as_ref()).next_back().unwrap();
        let picture = image::load_from_memory(&screen.png).unwrap().into_rgb8();
        assert_eq!(picture.dimensions(), (320, 200));
        assert_eq!(picture.get_pixel(160, 90)[0], 90);
        assert_ne!(picture.get_pixel(160, 180)[0], 90);
    }

    #[test]
    fn ids_repeat_for_the_same_file_only() {
        let folder = tempfile::tempdir().unwrap();
        let (a, b) = (folder.path().join("a"), folder.path().join("b"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        assert_eq!(
            take_id(&Source::File(a.clone())).unwrap(),
            take_id(&Source::File(a.clone())).unwrap()
        );
        assert_ne!(
            take_id(&Source::File(a.clone())).unwrap(),
            take_id(&Source::File(b.clone())).unwrap()
        );
        assert_eq!(take_id(&Source::File(a.clone())).unwrap().len(), 4);
    }
}
