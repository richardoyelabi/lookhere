//! Collects pictures and sound from any system into a recording that stays in memory.

use std::io::{ErrorKind, Read, Write};
use std::process::{Child, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use lookhere::changes::SAMPLES_PER_SECOND;
use lookhere::take::Highlight;
use lookhere::video::{self, AUDIO_RATE, Source, Video};

use crate::pointer::{Highlighter, Pointer};

/// Five minutes take roughly 20 to 75 MB, so this is hours. See docs/adr/0003.
const MOST_BYTES: u64 = 1 << 30;
/// Sound this far behind the clock means some went missing, such as an unplugged microphone.
const SOUND_GAP: usize = AUDIO_RATE / 3;
const FRAME: Duration = Duration::from_millis(1000 / SAMPLES_PER_SECOND as u64);

/// Shared by whatever captures and whoever controls it. Clones are the same recording.
#[derive(Clone)]
pub struct Recorder {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// Set when the first picture arrives, which is where the recording begins.
    started: Option<(Instant, Timestamp)>,
    ended: Option<Instant>,
    picture: Picture,
    pointer: Pointer,
    highlighter: Highlighter,
    sound: Vec<i16>,
    video_bytes: u64,
}

/// Four bytes a pixel: blue, green, red and one unused. Its size never changes, because a video's
/// cannot.
#[derive(Default)]
struct Picture {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

pub struct Recording {
    pub video: Video,
    /// At `AUDIO_RATE`, starting with the video.
    pub sound: Vec<f32>,
    pub highlights: Vec<Highlight>,
}

impl State {
    fn at_ms(&self) -> Option<u64> {
        let (started, _) = self.started?;
        Some(self.ended.unwrap_or_else(Instant::now).duration_since(started).as_millis() as u64)
    }

    fn bytes(&self) -> u64 {
        self.video_bytes + 2 * self.sound.len() as u64
    }
}

/// Writes frames until the recording ends, and returns the finished video.
pub struct Writer(JoinHandle<Result<Encoded>>);

#[derive(Default)]
struct Encoded {
    file: Vec<u8>,
    width: u32,
    height: u32,
    duration_ms: u64,
}

impl Recorder {
    pub fn start() -> Result<(Self, Writer)> {
        let recorder = Self { shared: Arc::default() };
        let writer = recorder.clone();
        let thread = std::thread::Builder::new().name("video-writer".into()).spawn(move || {
            let result = writer.write_video();
            // Whoever is recording needs to know that nothing more is being kept.
            writer.stop();
            result
        })?;
        Ok((recorder, Writer(thread)))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.shared.state.lock().expect("no thread panics while holding this")
    }

    /// Take in a picture of four bytes a pixel. `red_first` is for red, green, blue order.
    pub fn show(&self, width: usize, height: usize, stride: usize, pixels: &[u8], red_first: bool) {
        if width == 0
            || height == 0
            || stride < 4 * width
            || pixels.len() < stride * (height - 1) + 4 * width
        {
            return;
        }
        let mut state = self.lock();
        if state.started.is_none() {
            state.picture = Picture { width, height, pixels: vec![0; 4 * width * height] };
            state.started = Some((Instant::now(), Timestamp::now()));
            self.shared.changed.notify_all();
        }
        let picture = &mut state.picture;
        let kept = 4 * width.min(picture.width);
        for (to, from) in
            picture.pixels.chunks_exact_mut(4 * picture.width).zip(pixels.chunks(stride))
        {
            to[..kept].copy_from_slice(&from[..kept]);
            to[kept..].fill(0);
            if red_first {
                to[..kept].as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
            }
        }
    }

    pub fn point(&self, change: impl FnOnce(&mut Pointer)) {
        let mut state = self.lock();
        change(&mut state.pointer);
        let at = state.pointer.at;
        state.highlighter.follow(at);
    }

    pub fn highlight(&self, held: bool) {
        let mut state = self.lock();
        let Some(at_ms) = state.at_ms() else { return };
        if held {
            state.highlighter.press(at_ms);
            let at = state.pointer.at;
            state.highlighter.follow(at);
        } else {
            state.highlighter.release(at_ms);
        }
    }

    /// Take in sound at `AUDIO_RATE`, keeping it level with the clock.
    pub fn hear(&self, samples: impl ExactSizeIterator<Item = f32>) {
        let mut state = self.lock();
        let Some(at_ms) = state.at_ms().filter(|_| state.ended.is_none()) else { return };
        let due = at_ms as usize * AUDIO_RATE / 1000;
        let have = state.sound.len() + samples.len();
        if due > have + SOUND_GAP {
            let silence = state.sound.len() + due - have;
            state.sound.resize(silence, 0);
        }
        state.sound.extend(samples.map(|sample| (sample.clamp(-1.0, 1.0) * 32767.0) as i16));
    }

    pub fn stop(&self) {
        self.lock().ended.get_or_insert_with(Instant::now);
        self.shared.changed.notify_all();
    }

    pub fn has_started(&self) -> bool {
        self.lock().started.is_some()
    }

    /// Wait until something stopped it.
    pub fn wait(&self) {
        let state = self.lock();
        drop(self.shared.changed.wait_while(state, |state| state.ended.is_none()));
    }

    fn write_video(&self) -> Result<Encoded> {
        let mut state = self.lock();
        while state.started.is_none() && state.ended.is_none() {
            state = self.shared.changed.wait(state).expect("no thread panics while holding this");
        }
        let Some((started, _)) = state.started else { return Ok(Encoded::default()) };
        let (width, height) = (state.picture.width, state.picture.height);
        drop(state);

        let mut encoder = encode(width, height)?;
        let output = encoder.stdout.take().expect("stdout is piped");
        let file = std::thread::spawn({
            let recorder = self.clone();
            move || recorder.keep(output)
        });
        let mut frames = encoder.stdin.take().expect("stdin is piped");
        let mut pixels = Vec::new();
        let mut written = 0;
        let sent = loop {
            let next = started + FRAME * written;
            let mut state = self.lock();
            while state.ended.is_none() && Instant::now() < next {
                let wait = next.saturating_duration_since(Instant::now());
                state = self.shared.changed.wait_timeout(state, wait).expect("as above").0;
            }
            let until = state.ended.unwrap_or_else(Instant::now);
            pixels.clone_from(&state.picture.pixels);
            state.pointer.draw(&mut pixels, width, height);
            let ended = state.ended.is_some();
            if state.bytes() >= MOST_BYTES && !ended {
                state.ended = Some(until);
                self.shared.changed.notify_all();
            }
            drop(state);
            // If the encoder fell behind, repeat this frame so the video keeps time.
            let due = (until.duration_since(started).as_millis() / FRAME.as_millis()) as u32 + 1;
            let sent = (written..due).try_for_each(|_| frames.write_all(&pixels));
            written = written.max(due);
            if ended || sent.is_err() {
                break sent;
            }
        };
        drop(frames);
        finish(encoder)?;
        let file = file.join().expect("keeping the video does not panic")?;
        match sent {
            Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.into()),
            _ => Ok(Encoded {
                file,
                width: width as u32,
                height: height as u32,
                duration_ms: u64::from(written) * FRAME.as_millis() as u64,
            }),
        }
    }

    /// Hold the compressed video as it comes, and keep count of its size.
    fn keep(&self, mut output: impl Read) -> std::io::Result<Vec<u8>> {
        let mut file = Vec::new();
        while output.by_ref().take(1 << 16).read_to_end(&mut file)? > 0 {
            self.lock().video_bytes = file.len() as u64;
        }
        Ok(file)
    }

    /// `device` is what this computer is called.
    pub fn finish(self, writer: Writer, device: String) -> Result<Recording> {
        self.stop();
        let video = writer.0.join().expect("the video writer does not panic")?;
        let mut state = self.lock();
        let end = state.at_ms();
        let (Some(end), Some((_, started_at))) = (end, state.started) else {
            anyhow::bail!("The desktop did not send any pictures of the screen.");
        };
        Ok(Recording {
            video: Video {
                source: Source::Memory(video.file.into()),
                duration_ms: video.duration_ms,
                width: video.width,
                height: video.height,
                started_at,
                device,
                has_sound: false,
            },
            sound: state.sound.iter().map(|sample| f32::from(*sample) / 32767.0).collect(),
            highlights: std::mem::take(&mut state.highlighter).finish(end),
        })
    }
}

fn encode(width: usize, height: usize) -> Result<Child> {
    video::tool("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr0"])
        .args(["-video_size", &format!("{width}x{height}")])
        .args(["-framerate", &SAMPLES_PER_SECOND.to_string(), "-i", "pipe:0"])
        // Sharp enough to read small text from, and light enough to run beside other work.
        .args(["-c:v", "libvpx", "-deadline", "realtime", "-cpu-used", "8", "-threads", "4"])
        .args(["-crf", "8", "-b:v", "8M", "-qmax", "24", "-g", "150", "-pix_fmt", "yuv420p"])
        .args(["-f", "matroska", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Could not run ffmpeg. Install the ffmpeg package.")
}

fn finish(mut encoder: Child) -> Result<()> {
    let mut errors = String::new();
    encoder.stderr.take().expect("stderr is piped").read_to_string(&mut errors)?;
    ensure!(encoder.wait()?.success(), "ffmpeg could not save the recording: {}", errors.trim());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pointer::Shape;

    fn plain(color: [u8; 4], width: usize, height: usize) -> Vec<u8> {
        color.repeat(width * height)
    }

    #[test]
    fn a_recording_keeps_time_without_new_pictures_or_sound() {
        let (recorder, writer) = Recorder::start().unwrap();
        recorder.hear([0.5; 1600].into_iter());
        let started = Instant::now();
        recorder.show(320, 200, 1280, &plain([255, 0, 0, 0], 320, 200), true);
        let shape = Shape { width: 8, height: 8, pixels: vec![255; 256], tip: (0, 0) };
        recorder.point(|pointer| *pointer = Pointer { at: Some((100, 100)), shape });
        std::thread::sleep(Duration::from_millis(700));
        recorder.highlight(true);
        recorder.point(|pointer| pointer.at = Some((160, 100)));
        recorder.hear([0.5; 1600].into_iter());
        let heard = started.elapsed().as_millis() as usize * AUDIO_RATE / 1000;
        std::thread::sleep(Duration::from_millis(700));
        recorder.highlight(false);
        // Busy computers sleep for longer than asked.
        let lasted = started.elapsed().as_millis() as u64;
        let recording = recorder.finish(writer, "laptop".into()).unwrap();

        // What came before the first picture is dropped, and the gap before the second is silence.
        let length = recording.sound.len();
        assert!(length.abs_diff(heard) < 1_800, "{length} samples, not {heard}");
        assert_eq!(recording.sound[0], 0.0);
        assert!((recording.sound.last().unwrap() - 0.5).abs() < 0.01);
        assert_eq!(recording.highlights.len(), 1);
        assert_eq!(recording.highlights[0].path, [(100.0, 100.0), (160.0, 100.0)]);

        let video = &recording.video;
        assert_eq!((video.width, video.height), (320, 200));
        assert!(
            video.duration_ms.abs_diff(lasted) <= 400,
            "{} ms, not {lasted}",
            video.duration_ms
        );
        let mut frames = Vec::new();
        video
            .frames(&[2, 6], |_, frame| {
                frames.push(frame);
                Ok(())
            })
            .unwrap();
        let red = frames[0].get_pixel(20, 20);
        assert!(red[0] > 200 && red[2] < 60, "{red:?}");
        assert!(frames[0].get_pixel(104, 104)[2] > 180);
        assert!(frames[1].get_pixel(104, 104)[2] < 90);
        assert!(frames[1].get_pixel(164, 104)[2] > 180);
    }

    #[test]
    fn a_screen_that_changes_size_still_fits_the_video() {
        let (recorder, writer) = Recorder::start().unwrap();
        recorder.show(64, 64, 256, &plain([0; 4], 64, 64), false);
        recorder.show(100, 32, 400, &plain([9; 4], 100, 32), false);
        recorder.show(32, 100, 128, &plain([9; 4], 32, 100), false);
        // A buffer shorter than it claims is ignored.
        recorder.show(64, 64, 256, &[0; 10], false);
        let recording = recorder.finish(writer, "laptop".into()).unwrap();
        assert_eq!(recording.video.width, 64);
    }

    #[test]
    fn stopping_before_any_picture_is_an_error_not_a_hang() {
        let (recorder, writer) = Recorder::start().unwrap();
        assert!(recorder.finish(writer, "laptop".into()).is_err());
    }
}
