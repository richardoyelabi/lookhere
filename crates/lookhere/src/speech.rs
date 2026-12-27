//! What was said and when: from Whisper on this device, or from a transcript file.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Said {
    pub from_ms: u64,
    pub to_ms: u64,
    pub text: String,
}

/// Quieter than this all the way through means the microphone was off.
const SILENCE: f32 = 0.003;

pub fn is_silent(sound: &[f32]) -> bool {
    sound.iter().all(|sample| sample.abs() < SILENCE)
}

/// Whisper describes sounds in brackets, such as "[BLANK_AUDIO]" or "(music)".
fn is_speech(text: &str) -> bool {
    let bracketed = [('[', ']'), ('(', ')'), ('*', '*'), ('♪', '♪')]
        .iter()
        .any(|(open, close)| text.starts_with(*open) && text.ends_with(*close));
    !bracketed && text.chars().any(char::is_alphanumeric)
}

pub fn transcribe(model: &Path, sound: &[f32]) -> Result<Vec<Said>> {
    whisper_rs::install_logging_hooks();
    let context = WhisperContext::new_with_params(model, WhisperContextParameters::default())
        .context("could not load the speech model")?;
    let mut state = context.create_state()?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("auto"));
    params.set_n_threads(std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_print_special(false);
    // Carrying text forward makes one misheard phrase repeat through a long recording.
    params.set_no_context(true);
    state.full(params, sound).context("speech recognition failed")?;
    let ms = |hundredths: i64| hundredths.max(0) as u64 * 10;
    Ok(state
        .as_iter()
        .filter(|segment| segment.no_speech_probability() < 0.6)
        .filter_map(|segment| {
            let text = segment.to_str_lossy().ok()?.trim().to_string();
            is_speech(&text).then(|| Said {
                from_ms: ms(segment.start_timestamp()),
                to_ms: ms(segment.end_timestamp()),
                text,
            })
        })
        .collect())
}

/// Read a WebVTT or SRT file.
pub fn parse_transcript(text: &str) -> Result<Vec<Said>> {
    let mut said: Vec<Said> = Vec::new();
    let mut open = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some((from, to)) = line.split_once("-->") {
            let to = to.split_whitespace().next().unwrap_or_default();
            let (from_ms, to_ms) = (parse_time(from)?, parse_time(to)?);
            said.push(Said { from_ms, to_ms, text: String::new() });
            open = true;
        } else if line.is_empty() {
            open = false;
        } else if let Some(last) = said.last_mut().filter(|_| open) {
            if !last.text.is_empty() {
                last.text.push(' ');
            }
            last.text.push_str(line);
        }
    }
    ensure!(!said.is_empty(), "the transcript has no timed lines");
    Ok(said)
}

fn parse_time(text: &str) -> Result<u64> {
    let seconds = text
        .trim()
        .replace(',', ".")
        .split(':')
        .try_fold(0.0, |total, part| part.parse::<f64>().map(|part| total * 60.0 + part));
    Ok((seconds.with_context(|| format!("\"{text}\" is not a time"))? * 1000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vtt_and_srt() {
        let vtt =
            "WEBVTT\n\nNOTE made by hand\n\n00:01.500 --> 00:03.000 align:start\nHello\nthere\n";
        let srt = "1\n00:00:01,500 --> 00:00:03,000\nHello there\n\n2\n01:00:00,000 --> 01:00:01,000\nBye\n";
        let hello = Said { from_ms: 1500, to_ms: 3000, text: "Hello there".into() };
        assert_eq!(parse_transcript(vtt).unwrap(), std::slice::from_ref(&hello));
        let srt = parse_transcript(srt).unwrap();
        assert_eq!(srt[0], hello);
        assert_eq!((srt[1].from_ms, srt[1].text.as_str()), (3_600_000, "Bye"));
    }

    #[test]
    fn an_empty_or_broken_transcript_is_an_error() {
        assert!(parse_transcript("WEBVTT\n").is_err());
        assert!(parse_transcript("a --> b\nHello").is_err());
    }

    #[test]
    fn sound_descriptions_are_not_speech() {
        for noise in ["[BLANK_AUDIO]", "(soft music)", "...", "♪ la la ♪"] {
            assert!(!is_speech(noise), "{noise}");
        }
        assert!(is_speech("Click (this) button."));
    }

    #[test]
    fn a_muted_microphone_is_silent() {
        assert!(is_silent(&[0.0, 0.001, -0.001]));
        assert!(!is_silent(&[0.0, 0.2]));
    }
}
