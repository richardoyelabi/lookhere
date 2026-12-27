//! Make takes from video files, fetching and keeping the models they need.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::models;
use crate::screen_text::PaddleText;
use crate::speech::{self, Said};
use crate::take::{self, Highlight, Take};
use crate::video::{self, Video};

/// Reuse one of these for several videos, so the text models load once.
pub struct Maker<'a> {
    say: &'a dyn Fn(&str),
    reader: Option<PaddleText>,
}

impl<'a> Maker<'a> {
    /// `say` hears about each step, for showing progress.
    pub fn new(say: &'a dyn Fn(&str)) -> Self {
        Self { say, reader: None }
    }

    /// Listens to the video unless given a WebVTT or SRT `transcript`.
    pub fn take(&mut self, path: &Path, transcript: Option<&Path>) -> Result<Take> {
        (self.say)(&format!("{}:", path.display()));
        let video = video::open(path)?;
        let narration = match transcript {
            Some(path) => fs::read_to_string(path)
                .map_err(anyhow::Error::from)
                .and_then(|text| speech::parse_transcript(&text))
                .with_context(|| format!("could not use {}", path.display()))?,
            None => self.listen(&video)?,
        };
        self.finish(&video, narration, &[])
    }

    /// For a live recording, whose sound was kept apart from its video.
    pub fn recorded(
        &mut self,
        video: &Video,
        sound: &[f32],
        highlights: &[Highlight],
    ) -> Result<Take> {
        let narration = self.hear(sound)?;
        self.finish(video, narration, highlights)
    }

    fn finish(
        &mut self,
        video: &Video,
        narration: Vec<Said>,
        highlights: &[Highlight],
    ) -> Result<Take> {
        let reader = match self.reader.take() {
            Some(reader) => reader,
            None => {
                let models = models::get(&models::TEXT, &models::folder()?, self.say)?;
                PaddleText::load(&models[0], &models[1])?
            }
        };
        take::make(video, narration, highlights, self.reader.insert(reader), self.say)
    }

    fn listen(&self, video: &Video) -> Result<Vec<Said>> {
        if video.has_sound { self.hear(&video.sound()?) } else { Ok(Vec::new()) }
    }

    fn hear(&self, sound: &[f32]) -> Result<Vec<Said>> {
        if speech::is_silent(sound) {
            return Ok(Vec::new());
        }
        let model = models::get(&models::SPEECH, &models::folder()?, self.say)?;
        (self.say)("Listening");
        speech::transcribe(&model[0], sound)
    }
}
