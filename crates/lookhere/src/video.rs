//! Read a video through ffmpeg, as a separate program.

use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use image::RgbImage;
use jiff::Timestamp;
use serde::Deserialize;

use crate::changes::{Gray, SAMPLES_PER_SECOND, WATCH_EDGE};

pub const AUDIO_RATE: usize = 16_000;

/// `ffmpeg` or `ffprobe`. Apps bring their own beside the program, where there is no package manager
/// to install it.
pub fn tool(name: &str) -> Command {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let ours = std::env::current_exe().ok().map(|program| program.with_file_name(&file));
    #[allow(unused_mut)]
    let mut command =
        Command::new(ours.filter(|path| path.is_file()).unwrap_or_else(|| file.into()));
    // Otherwise Windows opens a terminal for it.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command
}

#[derive(Clone, Debug)]
pub enum Source {
    File(PathBuf),
    /// A whole video file that was never on disk, such as a live recording.
    Memory(Arc<Vec<u8>>),
}

impl Source {
    /// How messages refer to it.
    pub fn name(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Memory(_) => "the recording".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Video {
    pub source: Source,
    pub duration_ms: u64,
    /// As shown, after any rotation.
    pub width: u32,
    pub height: u32,
    pub started_at: Timestamp,
    pub device: String,
    pub has_sound: bool,
}

#[derive(Deserialize)]
struct Probe {
    format: Format,
    streams: Vec<Stream>,
}

#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
    #[serde(default)]
    tags: Tags,
}

#[derive(Default, Deserialize)]
struct Tags {
    creation_time: Option<String>,
    #[serde(rename = "com.apple.quicktime.creationdate")]
    apple_created: Option<String>,
    #[serde(rename = "com.apple.quicktime.model")]
    apple_model: Option<String>,
    #[serde(rename = "com.android.model")]
    android_model: Option<String>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: String,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

#[derive(Deserialize)]
struct SideData {
    rotation: Option<f64>,
}

fn started_at(tags: &Tags) -> Option<Timestamp> {
    // Some recorders write 1904 or 1970 when they do not know the time.
    let earliest: Timestamp = "2000-01-01T00:00:00Z".parse().expect("valid time");
    [&tags.apple_created, &tags.creation_time]
        .into_iter()
        .flatten()
        .filter_map(|text| {
            text.parse().ok().or_else(|| Timestamp::strptime("%Y-%m-%dT%H:%M:%S%z", text).ok())
        })
        .find(|time| *time > earliest)
}

fn describe(path: &Path, json: &str, modified: Timestamp) -> Result<Video> {
    let probe: Probe = serde_json::from_str(json)?;
    let picture = probe
        .streams
        .iter()
        .find(|stream| stream.codec_type == "video")
        .with_context(|| format!("{} has no picture", path.display()))?;
    let (mut width, mut height) =
        picture.width.zip(picture.height).context("the video does not say its size")?;
    let turn = picture.side_data_list.iter().find_map(|data| data.rotation).unwrap_or(0.0);
    if (turn.abs() as u32 / 90) % 2 == 1 {
        std::mem::swap(&mut width, &mut height);
    }
    let seconds: f64 = probe
        .format
        .duration
        .as_deref()
        .and_then(|text| text.parse().ok())
        .with_context(|| format!("{} does not say how long it is", path.display()))?;
    let duration = Duration::try_from_secs_f64(seconds)?;
    let tags = &probe.format.tags;
    let stem = path.file_stem().map_or("Recording".into(), |stem| stem.to_string_lossy());
    Ok(Video {
        source: Source::File(path.into()),
        duration_ms: duration.as_millis() as u64,
        width,
        height,
        // A file is last modified when recording stops.
        started_at: started_at(tags).unwrap_or(modified - duration),
        device: tags.apple_model.clone().or(tags.android_model.clone()).unwrap_or(stem.into()),
        has_sound: probe.streams.iter().any(|stream| stream.codec_type == "audio"),
    })
}

pub fn open(path: &Path) -> Result<Video> {
    let modified = std::fs::metadata(path)
        .and_then(|data| data.modified())
        .with_context(|| format!("could not open {}", path.display()))?;
    let output = tool("ffprobe")
        .args(["-v", "error", "-of", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output()
        .context("could not run ffprobe. Install ffmpeg first")?;
    ensure!(
        output.status.success(),
        "{} is not a video ffmpeg can read: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    describe(path, &String::from_utf8(output.stdout)?, modified.try_into()?)
}

impl Video {
    pub fn samples_to_ms(&self, samples: usize) -> u64 {
        ((samples * 1000 / SAMPLES_PER_SECOND) as u64).min(self.duration_ms)
    }

    fn watch_size(&self) -> (u32, u32) {
        let shrink = f64::from(WATCH_EDGE) / f64::from(self.width.max(self.height));
        let fit = |side: u32| ((f64::from(side) * shrink.min(1.0)).round() as u32).max(16);
        (fit(self.width), fit(self.height))
    }

    /// Video pixels per pixel of the small gray copies.
    pub fn watch_factor(&self) -> f32 {
        self.width as f32 / self.watch_size().0 as f32
    }

    pub fn watch(&self, mut each: impl FnMut(Gray)) -> Result<()> {
        let (width, height) = self.watch_size();
        let filter = format!("fps={SAMPLES_PER_SECOND},scale={width}:{height}:flags=area");
        self.read_frames(&filter, "gray", (width * height) as usize, |pixels| {
            each(Gray { width: width as usize, height: height as usize, pixels });
            Ok(())
        })
    }

    /// Hand over full-size frames in time order. `wanted` counts samples, as `watch` does, so both
    /// see exactly the same picture even in videos with an uneven frame rate.
    pub fn frames(
        &self,
        wanted: &[usize],
        mut each: impl FnMut(usize, RgbImage) -> Result<()>,
    ) -> Result<()> {
        let mut wanted = wanted.to_vec();
        wanted.sort_unstable();
        wanted.dedup();
        // A chunk at a time, because ffmpeg limits how long an expression can be.
        for chunk in wanted.chunks(50) {
            let picks: Vec<String> = chunk.iter().map(|sample| format!("eq(n,{sample})")).collect();
            let filter = format!("fps={SAMPLES_PER_SECOND},select='{}'", picks.join("+"));
            let mut next = chunk.iter();
            self.read_frames(
                &filter,
                "rgb24",
                (self.width * self.height * 3) as usize,
                |pixels| {
                    let sample = *next.next().context("ffmpeg returned an extra frame")?;
                    let frame = RgbImage::from_raw(self.width, self.height, pixels);
                    each(sample, frame.context("ffmpeg returned a partial frame")?)
                },
            )?;
            ensure!(next.next().is_none(), "ffmpeg did not return every frame asked for");
        }
        Ok(())
    }

    fn read_frames(
        &self,
        filter: &str,
        format: &str,
        size: usize,
        mut each: impl FnMut(Vec<u8>) -> Result<()>,
    ) -> Result<()> {
        let options = ["-an", "-vf", filter, "-fps_mode", "passthrough", "-pix_fmt", format];
        self.decode(&[&options[..], &["-f", "rawvideo"]].concat(), |output| {
            let mut output = BufReader::with_capacity(1 << 20, output);
            loop {
                let mut pixels = Vec::with_capacity(size);
                output.by_ref().take(size as u64).read_to_end(&mut pixels)?;
                if pixels.len() < size {
                    return Ok(());
                }
                each(pixels)?;
            }
        })
    }

    pub fn sound(&self) -> Result<Vec<f32>> {
        let mut bytes = Vec::new();
        let rate = AUDIO_RATE.to_string();
        self.decode(&["-vn", "-ac", "1", "-ar", &rate, "-f", "f32le"], |mut output| {
            output.read_to_end(&mut bytes)?;
            Ok(())
        })?;
        Ok(bytes.as_chunks().0.iter().map(|sample| f32::from_le_bytes(*sample)).collect())
    }

    fn decode(
        &self,
        options: &[&str],
        read: impl FnOnce(std::process::ChildStdout) -> Result<()>,
    ) -> Result<()> {
        let mut command = tool("ffmpeg");
        command.args(["-nostdin", "-v", "error", "-i"]);
        match &self.source {
            Source::File(path) => command.arg(path),
            Source::Memory(_) => command.arg("pipe:0").stdin(Stdio::piped()),
        };
        let mut child = command
            .args(options)
            .arg("-")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("could not run ffmpeg. Install ffmpeg first")?;
        if let (Some(mut input), Source::Memory(bytes)) = (child.stdin.take(), &self.source) {
            let bytes = bytes.clone();
            // This stops early if ffmpeg does, which its own exit status explains.
            std::thread::spawn(move || input.write_all(&bytes));
        }
        let output = child.stdout.take().expect("stdout is piped");
        let mut errors = child.stderr.take().expect("stderr is piped");
        // A damaged file can print a lot, which would block ffmpeg if nobody read it.
        let errors = std::thread::spawn(move || {
            let mut text = Vec::new();
            errors.read_to_end(&mut text).map(|_| text)
        });
        let read = read(output);
        if read.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        let errors = errors.join().expect("reading errors does not panic")?;
        read?;
        if !status.success() {
            bail!(
                "ffmpeg could not read {}: {}",
                self.source.name(),
                String::from_utf8_lossy(&errors).trim()
            );
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn describe_json(tags: &str, stream: &str) -> Video {
        let json = format!(
            r#"{{"format": {{"duration": "60.5", "tags": {{{tags}}}}},
                "streams": [{{"codec_type": "video", "width": 1920, "height": 1080 {stream}}}]}}"#
        );
        describe(Path::new("clips/my phone.mp4"), &json, at("2026-01-02T00:01:00.5Z")).unwrap()
    }

    #[test]
    fn phone_details_come_from_the_file() {
        let video = describe_json(
            r#""com.apple.quicktime.model": "iPhone 15",
               "com.apple.quicktime.creationdate": "2026-12-27T10:00:00+0100",
               "creation_time": "2026-12-27T09:05:00.000000Z""#,
            r#", "side_data_list": [{"rotation": -90}]"#,
        );
        assert_eq!(video.device, "iPhone 15");
        assert_eq!(video.started_at, at("2026-12-27T09:00:00Z"));
        assert_eq!((video.width, video.height), (1080, 1920));
        assert!(!video.has_sound);
    }

    #[test]
    fn without_details_the_file_itself_answers() {
        let video = describe_json(r#""creation_time": "1970-01-01T00:00:00.000000Z""#, "");
        assert_eq!(video.device, "my phone");
        assert_eq!(video.started_at, at("2026-01-02T00:00:00Z"));
        assert_eq!(video.duration_ms, 60_500);
    }

    /// Two seconds of black, then two of white, with one frame for each.
    pub fn uneven_video(folder: &Path) -> PathBuf {
        let path = folder.join("uneven.mkv");
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "color=black:s=320x200:r=1/2:d=2"])
            .args(["-f", "lavfi", "-i", "color=white:s=320x200:r=1/2:d=2"])
            .args(["-filter_complex", "[0][1]concat", "-c:v", "ffv1", "-t", "4"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        path
    }

    #[test]
    fn a_video_in_memory_reads_like_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = open(&uneven_video(folder.path())).unwrap();
        let bytes = std::fs::read(folder.path().join("uneven.mkv")).unwrap();
        let memory = Video { source: Source::Memory(bytes.into()), ..file.clone() };
        let watch = |video: &Video| {
            let mut frames = Vec::new();
            video.watch(|gray| frames.push(gray.pixels)).unwrap();
            frames
        };
        assert_eq!(watch(&file), watch(&memory));
        let damaged = Video { source: Source::Memory(vec![1; 1 << 20].into()), ..file };
        let error = damaged.watch(|_| ()).unwrap_err().to_string();
        assert!(error.contains("could not read the recording"), "{error}");
    }

    #[test]
    fn both_ways_of_reading_agree_on_uneven_frame_rates() {
        let folder = tempfile::tempdir().unwrap();
        let video = open(&uneven_video(folder.path())).unwrap();
        let mut watched = Vec::new();
        video.watch(|gray| watched.push(gray.pixels[0])).unwrap();
        let wanted: Vec<usize> = (0..watched.len()).collect();
        let mut full = Vec::new();
        video
            .frames(&wanted, |_, frame| {
                full.push(frame.get_pixel(0, 0)[1]);
                Ok(())
            })
            .unwrap();
        assert!(watched.len() >= 11, "{watched:?}");
        assert!(watched[0] < 10 && *watched.last().unwrap() > 245);
        for (a, b) in watched.iter().zip(&full) {
            assert!(a.abs_diff(*b) < 20, "{watched:?} {full:?}");
        }
    }

    #[test]
    fn a_file_that_is_not_a_video_gets_a_clear_error() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notes.mp4");
        std::fs::write(&path, "hello").unwrap();
        assert!(open(&path).unwrap_err().to_string().contains("not a video"));
    }
}
