//! Pictures of the screen from ScreenCaptureKit, and where the pointer is.

use std::ptr::NonNull;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use block2::RcBlock;
use dispatch2::{DispatchAutoReleaseFrequency, DispatchQueue, DispatchQueueAttr};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGEvent,
    CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{
    NSActivityOptions, NSArray, NSError, NSObjectProtocol, NSProcessInfo, NSString,
};
use objc2_screen_capture_kit::{
    SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamDelegate,
    SCStreamErrorCode, SCStreamOutput, SCStreamOutputType,
};

use crate::microphone;
use crate::recorder::Recorder;

/// Twice as often as the video keeps, so a kept picture is never much out of date.
const MOST_PICTURES: i32 = 10;
/// Text is still sharp at this size, and larger screens would take a lot of memory.
const LONGEST_SIDE: f64 = 2560.0;
const LOOK_AT_POINTER_EVERY: Duration = Duration::from_millis(30);
const PATIENCE: Duration = Duration::from_secs(10);

/// Permission to record the screen that the pointer is on.
pub struct Share {
    /// Only Linux needs one of these to share the same screen again.
    pub token: Option<String>,
}

impl Share {
    pub async fn ask(_: Option<&str>) -> Result<Option<Self>> {
        if !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
            bail!(
                "Lookhere needs your permission to record the screen. Turn it on in System \
                 Settings, under Privacy & Security, Screen & System Audio Recording. Then quit \
                 Lookhere and open it again."
            );
        }
        // Without this the recording goes on, and the review says that no speech was heard.
        let (sender, mut answer) = tauri::async_runtime::channel(1);
        ask_for_microphone(move || {
            let _ = sender.try_send(());
        });
        answer.recv().await;
        Ok(Some(Self { token: None }))
    }

    pub async fn record(&self, recorder: Recorder) -> Result<Streams> {
        Streams::start(recorder)
    }

    /// The recorder hears it when macOS stops the recording.
    pub async fn closed(&self) {
        std::future::pending().await
    }

    pub async fn close(&self) {}
}

/// This only shows a question the first time.
fn ask_for_microphone(answered: impl Fn() + 'static) {
    // SAFETY: the name of a kind of media is a constant, and any thread may call the block.
    unsafe {
        match AVMediaTypeAudio {
            Some(sound) => AVCaptureDevice::requestAccessForMediaType_completionHandler(
                sound,
                &RcBlock::new(move |_: Bool| answered()),
            ),
            None => answered(),
        }
    }
}

pub struct Streams {
    stop: mpsc::Sender<()>,
    thread: JoinHandle<Result<()>>,
}

impl Streams {
    fn start(recorder: Recorder) -> Result<Self> {
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::Builder::new().name("capture".into()).spawn(move || {
            let result = run(&recorder, &stopped);
            recorder.stop();
            result
        })?;
        Ok(Self { stop, thread })
    }

    pub fn stop(self) -> Result<()> {
        // It has already ended if nobody is listening.
        let _ = self.stop.send(());
        self.thread.join().expect("capturing does not panic")
    }
}

fn run(recorder: &Recorder, stopped: &mpsc::Receiver<()>) -> Result<()> {
    let _awake = Awake::start();
    let pointer = pointer();
    let display = Display::under(pointer)?;
    let problem: Problem = Arc::default();
    let output = Output::new(recorder.clone(), problem.clone());
    let stream = display.stream(&output)?;
    finished(|done| {
        // SAFETY: the block may be called from any thread.
        unsafe { stream.startCaptureWithCompletionHandler(Some(done)) }
    })
    .context("macOS did not share the screen")?;

    // Recording goes on without a microphone. The review says that no speech was heard.
    // TEMPORARY
    let microphone = if std::env::var_os("LOOKHERE_NOMIC").is_some() {
        Err(anyhow::anyhow!("none wanted"))
    } else {
        microphone::listen(recorder.clone())
    };
    if let Err(error) = &microphone {
        eprintln!("No microphone: {error:#}");
    }

    loop {
        let at = self::pointer().and_then(|at| display.place(at));
        recorder.point(|pointer| pointer.at = at);
        match stopped.recv_timeout(LOOK_AT_POINTER_EVERY) {
            Err(RecvTimeoutError::Timeout) => (),
            _ => break,
        }
    }

    let ended = finished(|done| {
        // SAFETY: the block may be called from any thread.
        unsafe { stream.stopCaptureWithCompletionHandler(Some(done)) }
    });
    if let Some(problem) = problem.lock().expect("no thread panics while holding this").take() {
        bail!("macOS stopped sending the screen: {problem}");
    }
    if let Err(error) = ended {
        // It was already stopped from the menu bar.
        eprintln!("{error:#}");
    }
    Ok(())
}

/// macOS slows down apps with no window in sight, and then holds back pictures of the screen.
struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    fn start() -> Self {
        let options = NSActivityOptions::UserInitiated
            | NSActivityOptions::LatencyCritical
            | NSActivityOptions::IdleDisplaySleepDisabled;
        let reason = NSString::from_str("Recording the screen");
        Self(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &reason))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: this is what `start` was given, and it ends once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

/// In points, from the top left of the main screen.
fn pointer() -> Option<CGPoint> {
    let now = CGEvent::new(None)?;
    Some(CGEvent::location(Some(&now)))
}

/// Start something and wait until macOS says how it went.
fn finished(start: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<()> {
    let (sender, receiver) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: macOS passes either nothing or an error that lasts for this call.
        let error = unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string());
        let _ = sender.send(error);
    });
    start(&done);
    match receiver.recv_timeout(PATIENCE).context("macOS did not answer")? {
        Some(error) => bail!(error),
        None => Ok(()),
    }
}

struct Display {
    filter: Retained<SCContentFilter>,
    id: CGDirectDisplayID,
    /// Of the recording, in pixels.
    size: (usize, usize),
}

/// Carries the answer from the thread macOS gives it on.
struct Handed(Retained<SCShareableContent>);
// SAFETY: it is a list that does not change, and only the receiving thread uses it.
unsafe impl Send for Handed {}

impl Display {
    /// The screen with the pointer, or else the first.
    fn under(pointer: Option<CGPoint>) -> Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let block = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: macOS passes one of them, and it lasts for this call.
            let answer = unsafe {
                Retained::retain(content).map(Handed).ok_or_else(|| {
                    error.as_ref().map(|error| error.localizedDescription().to_string())
                })
            };
            let _ = sender.send(answer);
        });
        // SAFETY: the block may be called from any thread.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&block) };
        let Handed(content) = receiver
            .recv_timeout(PATIENCE)
            .context("macOS did not say which screens there are")?
            .map_err(|error| anyhow::anyhow!(error.unwrap_or("macOS shared no screen".into())))?;
        // SAFETY: these only read and make plain objects.
        unsafe {
            let displays = content.displays();
            let with_pointer = displays.iter().find(|display| {
                pointer.is_some_and(|at| inside(CGDisplayBounds(display.displayID()), at))
            });
            let display =
                with_pointer.or_else(|| displays.firstObject()).context("There is no screen.")?;
            let id = display.displayID();
            let mode = CGDisplayCopyDisplayMode(id);
            let pixels = (
                CGDisplayMode::pixel_width(mode.as_deref()).max(display.width() as usize),
                CGDisplayMode::pixel_height(mode.as_deref()).max(display.height() as usize),
            );
            let filter = SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::new(),
            );
            Ok(Self { filter, id, size: fit(pixels) })
        }
    }

    fn stream(&self, output: &Retained<Output>) -> Result<Retained<SCStream>> {
        // SAFETY: `output` lives in the stream, and its queue runs one block at a time.
        unsafe {
            let config = SCStreamConfiguration::new();
            config.setWidth(self.size.0);
            config.setHeight(self.size.1);
            config.setPixelFormat(kCVPixelFormatType_32BGRA);
            let tried = |name: &str| std::env::var("LOOKHERE_TRY").is_ok_and(|tried| tried == name);
            let rate = if tried("fast") { 60 } else { MOST_PICTURES };
            config.setMinimumFrameInterval(CMTime::new(1, rate));
            config.setShowsCursor(!tried("nocursor"));
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &self.filter,
                &config,
                Some(ProtocolObject::from_ref(&**output)),
            );
            let often = DispatchQueueAttr::with_autorelease_frequency(
                DispatchQueueAttr::SERIAL,
                DispatchAutoReleaseFrequency::WORK_ITEM,
            );
            let queue = DispatchQueue::new("lookhere.screen", tried("pool").then_some(&*often));
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&**output),
                    SCStreamOutputType::Screen,
                    Some(&queue),
                )
                .map_err(|error| anyhow::anyhow!(error.localizedDescription().to_string()))?;
            Ok(stream)
        }
    }

    /// Where a point is in the recording, if it is on this screen.
    fn place(&self, at: CGPoint) -> Option<(i32, i32)> {
        let bounds = CGDisplayBounds(self.id);
        inside(bounds, at).then(|| {
            let across = (at.x - bounds.origin.x) / bounds.size.width;
            let down = (at.y - bounds.origin.y) / bounds.size.height;
            ((across * self.size.0 as f64) as i32, (down * self.size.1 as f64) as i32)
        })
    }
}

fn inside(bounds: objc2_core_foundation::CGRect, at: CGPoint) -> bool {
    (0.0..bounds.size.width).contains(&(at.x - bounds.origin.x))
        && (0.0..bounds.size.height).contains(&(at.y - bounds.origin.y))
}

/// Shrink to `LONGEST_SIDE`, in even numbers because the video needs them.
fn fit((width, height): (usize, usize)) -> (usize, usize) {
    let scale = (LONGEST_SIDE / width.max(height) as f64).min(1.0);
    let side = |side: usize| ((side as f64 * scale).round() as usize).max(2) & !1;
    (side(width), side(height))
}

type Problem = Arc<Mutex<Option<String>>>;

struct Receiver {
    recorder: Recorder,
    problem: Problem,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one does not implement Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Receiver]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn picture(&self, _: &SCStream, sample: &CMSampleBuffer, _: SCStreamOutputType) {
            show(sample, &self.ivars().recorder);
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            let Receiver { recorder, problem } = self.ivars();
            // The button in the menu bar is a normal way to stop.
            if error.code() != SCStreamErrorCode::UserStopped.0 {
                let text = error.localizedDescription().to_string();
                *problem.lock().expect("no thread panics while holding this") = Some(text);
            }
            recorder.stop();
        }
    }
);

impl Output {
    fn new(recorder: Recorder, problem: Problem) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Receiver { recorder, problem });
        // SAFETY: this is how NSObject is made.
        unsafe { msg_send![super(this), init] }
    }
}

/// Nothing is attached when the screen has not changed.
fn show(sample: &CMSampleBuffer, recorder: &Recorder) {
    // SAFETY: the picture is only read between locking and unlocking it.
    unsafe {
        let Some(picture) = sample.image_buffer() else {
            eprintln!("TEMPORARY {} nothing", jiff::Timestamp::now());
            return;
        };
        if CVPixelBufferLockBaseAddress(&picture, CVPixelBufferLockFlags::ReadOnly) != 0 {
            return;
        }
        if let Some(start) = NonNull::new(CVPixelBufferGetBaseAddress(&picture)) {
            let (width, height) =
                (CVPixelBufferGetWidth(&picture), CVPixelBufferGetHeight(&picture));
            let stride = CVPixelBufferGetBytesPerRow(&picture);
            let pixels = std::slice::from_raw_parts(start.as_ptr().cast::<u8>(), stride * height);
            let sum: u64 = pixels.iter().step_by(97).map(|byte| u64::from(*byte)).sum();
            eprintln!("TEMPORARY {} {sum}", jiff::Timestamp::now());
            recorder.show(width, height, stride, pixels, false);
        }
        CVPixelBufferUnlockBaseAddress(&picture, CVPixelBufferLockFlags::ReadOnly);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_screens_are_made_smaller_in_even_numbers() {
        assert_eq!(fit((1920, 1080)), (1920, 1080));
        assert_eq!(fit((5120, 2880)), (2560, 1440));
        assert_eq!(fit((3024, 1964)), (2560, 1662));
        assert_eq!(fit((1080, 5121)), (540, 2560));
    }
}
