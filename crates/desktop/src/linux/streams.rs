//! Pictures of the screen and sound from the microphone, both from PipeWire.

use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result};
use lookhere::video::AUDIO_RATE;
use pipewire as pw;
use pw::context::ContextRc;
use pw::keys;
use pw::main_loop::MainLoopRc;
use pw::properties::properties;
use pw::spa::buffer::meta::MetaCursor;
use pw::spa::param::audio::{AudioFormat, AudioInfoRaw};
use pw::spa::param::format::{FormatProperties, MediaSubtype, MediaType};
use pw::spa::param::video::{VideoFormat, VideoInfoRaw};
use pw::spa::param::{ParamType, format_utils};
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value};
use pw::spa::sys as spa_sys;
use pw::spa::utils::{
    Choice, ChoiceEnum, ChoiceFlags, Direction, Fraction, Id, Rectangle, SpaTypes,
};
use pw::stream::{Stream, StreamFlags, StreamListener, StreamRc, StreamState};

use crate::pointer::Shape;
use crate::recorder::Recorder;

/// Twice as often as the video keeps, so a kept picture is never much out of date.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Desktops that can will send no more than this many pictures a second.
const MOST_PICTURES: u32 = 10;
/// The size desktops may set aside for its picture. GNOME always asks for 384.
const LARGEST_POINTER: usize = 1024;

pub struct Streams {
    stop: pw::channel::Sender<()>,
    thread: JoinHandle<Result<()>>,
}

impl Streams {
    /// `remote` and `node` come from the portal. The microphone is whichever the desktop uses.
    pub fn start(remote: OwnedFd, node: u32, recorder: Recorder) -> Result<Self> {
        let (stop, stopped) = pw::channel::channel();
        let thread = std::thread::Builder::new().name("capture".into()).spawn(move || {
            let result = run(remote, node, recorder.clone(), stopped);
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

fn run(
    remote: OwnedFd,
    node: u32,
    recorder: Recorder,
    stopped: pw::channel::Receiver<()>,
) -> Result<()> {
    pw::init();
    let main_loop = MainLoopRc::new(None)?;
    let context = ContextRc::new(&main_loop, None)?;
    let _stopped = stopped.attach(main_loop.loop_(), {
        let main_loop = main_loop.clone();
        move |()| main_loop.quit()
    });

    let screen_core = context.connect_fd_rc(remote, None).context("Could not reach the screen.")?;
    let screen = StreamRc::new(
        screen_core,
        "Lookhere screen",
        properties! { *keys::MEDIA_TYPE => "Video", *keys::MEDIA_CATEGORY => "Capture", *keys::MEDIA_ROLE => "Screen" },
    )?;
    let latest: Rc<Latest> = Rc::default();
    let problem: Rc<RefCell<Option<String>>> = Rc::default();
    let _screen_events = screen
        .add_local_listener_with_user_data(())
        .state_changed({
            let (main_loop, problem) = (main_loop.clone(), problem.clone());
            move |_, _, _, new| match new {
                StreamState::Error(error) => {
                    problem.replace(Some(error));
                    main_loop.quit();
                }
                // The desktop's own stop button ends the stream.
                StreamState::Unconnected => main_loop.quit(),
                _ => (),
            }
        })
        .param_changed({
            let latest = latest.clone();
            move |stream, (), id, param| {
                if let Some(param) = param.filter(|_| id == ParamType::Format.as_raw()) {
                    latest.set_format(stream, param);
                }
            }
        })
        .remove_buffer({
            let latest = latest.clone();
            move |_, (), buffer| latest.forget(buffer)
        })
        .process({
            let (latest, recorder) = (latest.clone(), recorder.clone());
            move |stream, ()| latest.take_from(stream, &recorder)
        })
        .register()?;
    let format = pod(screen_format())?;
    screen.connect(
        Direction::Input,
        Some(node),
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
        &mut [Pod::from_bytes(&format).context("invalid format")?],
    )?;
    let look = main_loop.loop_().add_timer({
        let (screen, recorder) = (screen.clone(), recorder.clone());
        move |_| latest.show(&screen, &recorder)
    });
    look.update_timer(Some(LOOK_EVERY), Some(LOOK_EVERY)).into_result()?;

    // Recording goes on without a microphone. The review says that no speech was heard.
    let microphone = connect_microphone(&context, recorder);
    if let Err(error) = &microphone {
        eprintln!("No microphone: {error:#}");
    }

    main_loop.run();
    match problem.take() {
        Some(problem) => anyhow::bail!("The desktop stopped sending the screen: {problem}"),
        None => Ok(()),
    }
}

/// It stays connected for as long as both parts are kept.
fn connect_microphone(
    context: &ContextRc,
    recorder: Recorder,
) -> Result<(StreamRc, StreamListener<()>)> {
    let stream = StreamRc::new(
        context.connect_rc(None)?,
        "Lookhere microphone",
        properties! { *keys::MEDIA_TYPE => "Audio", *keys::MEDIA_CATEGORY => "Capture", *keys::MEDIA_ROLE => "Production" },
    )?;
    let events = stream
        .add_local_listener_with_user_data(())
        .process(move |stream, ()| listen(stream, &recorder))
        .register()?;
    let format = pod(sound_format())?;
    stream.connect(
        Direction::Input,
        None,
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
        &mut [Pod::from_bytes(&format).context("invalid format")?],
    )?;
    Ok((stream, events))
}

/// The newest picture stays in the desktop's own buffer until it is wanted. Copying every one
/// would be a lot of work on a large screen.
#[derive(Default)]
struct Latest {
    buffer: Cell<Option<*mut pw::sys::pw_buffer>>,
    is_new: Cell<bool>,
    format: RefCell<VideoInfoRaw>,
}

impl Latest {
    fn set_format(&self, stream: &Stream, param: &Pod) {
        match format_utils::parse_format(param) {
            Ok((MediaType::Video, MediaSubtype::Raw)) => (),
            _ => return,
        }
        if self.format.borrow_mut().parse(param).is_err() {
            return;
        }
        let wanted = [buffers_wanted(), pointer_wanted()].map(pod);
        let [Ok(buffers), Ok(pointer)] = &wanted else { return };
        if let (Some(buffers), Some(pointer)) = (Pod::from_bytes(buffers), Pod::from_bytes(pointer))
        {
            let _ = stream.update_params(&mut [buffers, pointer]);
        }
    }

    fn forget(&self, buffer: *mut pw::sys::pw_buffer) {
        if self.buffer.get() == Some(buffer) {
            self.buffer.set(None);
        }
    }

    fn take_from(&self, stream: &Stream, recorder: &Recorder) {
        loop {
            // SAFETY: each buffer is given back exactly once, unless the stream takes it first,
            // which `forget` hears about.
            unsafe {
                let buffer = stream.dequeue_raw_buffer();
                if buffer.is_null() {
                    return;
                }
                read_pointer(&*buffer, recorder);
                let done = if picture(&*buffer).is_some() {
                    self.is_new.set(true);
                    self.buffer.replace(Some(buffer))
                } else {
                    // Only the pointer moved.
                    Some(buffer)
                };
                if let Some(done) = done {
                    stream.queue_raw_buffer(done);
                }
            }
        }
    }

    fn show(&self, stream: &Stream, recorder: &Recorder) {
        let Some(buffer) = self.buffer.get().filter(|_| self.is_new.replace(false)) else { return };
        let format = self.format.borrow();
        let size = format.size();
        let red_first = [VideoFormat::RGBx, VideoFormat::RGBA].contains(&format.format());
        // SAFETY: `buffer` is still ours, because `forget` removes any that is not.
        unsafe {
            if let Some((pixels, stride)) = picture(&*buffer) {
                let stride = if stride > 0 { stride } else { 4 * size.width as usize };
                recorder.show(size.width as usize, size.height as usize, stride, pixels, red_first);
            }
            // Keep it only while it is wanted, so the desktop never runs short of buffers.
            self.buffer.set(None);
            stream.queue_raw_buffer(buffer);
        }
    }
}

/// # Safety
/// The buffer must come from a stream that maps buffers, and not have been given back.
unsafe fn picture(buffer: &pw::sys::pw_buffer) -> Option<(&[u8], usize)> {
    unsafe {
        let buffer = buffer.buffer.as_ref()?;
        if buffer.n_datas == 0 {
            return None;
        }
        let data = buffer.datas.as_ref()?;
        let chunk = data.chunk.as_ref()?;
        let corrupted = chunk.flags as u32 & spa_sys::SPA_CHUNK_FLAG_CORRUPTED != 0;
        let (from, size) = (chunk.offset as usize, chunk.size as usize);
        if data.data.is_null() || corrupted || size == 0 || from + size > data.maxsize as usize {
            return None;
        }
        let pixels = std::slice::from_raw_parts(data.data.cast::<u8>().add(from), size);
        Some((pixels, chunk.stride.max(0) as usize))
    }
}

/// # Safety
/// The buffer must not have been given back.
unsafe fn read_pointer(buffer: &pw::sys::pw_buffer, recorder: &Recorder) {
    let cursor = unsafe {
        spa_sys::spa_buffer_find_meta_data(
            buffer.buffer,
            spa_sys::SPA_META_Cursor,
            size_of::<spa_sys::spa_meta_cursor>(),
        )
        .cast::<MetaCursor>()
        .as_ref()
    };
    let Some(cursor) = cursor else { return };
    let shape = cursor.bitmap().map(|bitmap| {
        let (width, height) = (bitmap.size().width as usize, bitmap.size().height as usize);
        let fits = width.max(height) <= LARGEST_POINTER && bitmap.stride() >= 4 * width as i32;
        let red_first = bitmap.format() == VideoFormat::RGBA;
        let known = red_first || bitmap.format() == VideoFormat::BGRA;
        let data = bitmap.bitmap_data().filter(|_| fits && known && width > 0);
        let Some(data) = data else { return Shape::default() };
        let mut pixels: Vec<u8> = data
            .chunks(bitmap.stride() as usize)
            .flat_map(|row| &row[..4 * width])
            .copied()
            .collect();
        if red_first {
            pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        }
        Shape { width, height, pixels, tip: (cursor.hotspot().x, cursor.hotspot().y) }
    });
    let at = cursor.is_valid().then(|| (cursor.position().x, cursor.position().y));
    recorder.point(|pointer| {
        pointer.at = at;
        if let Some(shape) = shape {
            pointer.shape = shape;
        }
    });
}

fn listen(stream: &Stream, recorder: &Recorder) {
    while let Some(mut buffer) = stream.dequeue_buffer() {
        let Some(data) = buffer.datas_mut().first_mut() else { continue };
        let (from, size) = (data.chunk().offset() as usize, data.chunk().size() as usize);
        let Some(bytes) = data.data().and_then(|bytes| bytes.get(from..from + size)) else {
            continue;
        };
        recorder.hear(bytes.as_chunks::<4>().0.iter().map(|sample| f32::from_le_bytes(*sample)));
    }
}

fn pod(object: Object) -> Result<Vec<u8>> {
    let bytes = PodSerializer::serialize(Cursor::new(Vec::new()), &Value::Object(object));
    Ok(bytes.map_err(|error| anyhow::anyhow!("{error:?}"))?.0.into_inner())
}

/// Not offering any modifiers means the desktop sends plain memory instead of graphics memory.
fn screen_format() -> Object {
    let size = |width, height| Rectangle { width, height };
    let rate = |num| Fraction { num, denom: 1 };
    pw::spa::pod::object!(
        SpaTypes::ObjectParamFormat,
        ParamType::EnumFormat,
        pw::spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        pw::spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        pw::spa::pod::property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            size(1920, 1080),
            size(1, 1),
            size(16384, 16384)
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            rate(0),
            rate(0),
            rate(MOST_PICTURES)
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoMaxFramerate,
            Choice,
            Range,
            Fraction,
            rate(MOST_PICTURES),
            rate(1),
            rate(MOST_PICTURES)
        ),
    )
}

fn sound_format() -> Object {
    let mut format = AudioInfoRaw::new();
    format.set_format(AudioFormat::F32LE);
    format.set_rate(AUDIO_RATE as u32);
    format.set_channels(1);
    Object {
        type_: SpaTypes::ObjectParamFormat.as_raw(),
        id: ParamType::EnumFormat.as_raw(),
        properties: format.into(),
    }
}

fn setting(key: u32, value: Value) -> Property {
    Property { key, flags: PropertyFlags::empty(), value }
}

fn range(default: i32, min: i32, max: i32) -> Value {
    Value::Choice(ChoiceValue::Int(Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Range { default, min, max },
    )))
}

fn buffers_wanted() -> Object {
    let memory = 1 << spa_sys::SPA_DATA_MemPtr | 1 << spa_sys::SPA_DATA_MemFd;
    let memory = ChoiceEnum::Flags { default: memory, flags: vec![memory] };
    Object {
        type_: SpaTypes::ObjectParamBuffers.as_raw(),
        id: ParamType::Buffers.as_raw(),
        properties: vec![
            setting(spa_sys::SPA_PARAM_BUFFERS_buffers, range(8, 3, 16)),
            setting(
                spa_sys::SPA_PARAM_BUFFERS_dataType,
                Value::Choice(ChoiceValue::Int(Choice(ChoiceFlags::empty(), memory))),
            ),
        ],
    }
}

fn pointer_wanted() -> Object {
    let bytes = |side: usize| {
        let headers = size_of::<spa_sys::spa_meta_cursor>() + size_of::<spa_sys::spa_meta_bitmap>();
        (headers + side * side * 4) as i32
    };
    Object {
        type_: SpaTypes::ObjectParamMeta.as_raw(),
        id: ParamType::Meta.as_raw(),
        properties: vec![
            setting(spa_sys::SPA_PARAM_META_type, Value::Id(Id(spa_sys::SPA_META_Cursor))),
            setting(
                spa_sys::SPA_PARAM_META_size,
                range(bytes(64), bytes(1), bytes(LARGEST_POINTER)),
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run by hand, because it needs a sound system. In a session where the default microphone
    /// plays a 440 Hz tone: `cargo test -p lookhere-desktop -- --ignored`
    #[test]
    #[ignore = "needs PipeWire, with a 440 Hz tone as the microphone"]
    fn the_microphone_is_heard_at_the_right_speed() {
        pw::init();
        let main_loop = MainLoopRc::new(None).unwrap();
        let context = ContextRc::new(&main_loop, None).unwrap();
        let (recorder, writer) = Recorder::start().unwrap();
        recorder.show(64, 64, 256, &[0; 64 * 64 * 4], false);
        let _microphone = connect_microphone(&context, recorder.clone()).unwrap();
        let stop = main_loop.loop_().add_timer({
            let main_loop = main_loop.clone();
            move |_| main_loop.quit()
        });
        stop.update_timer(Some(Duration::from_secs(3)), None).into_result().unwrap();
        main_loop.run();
        let sound = recorder.finish(writer, "laptop".into()).unwrap().sound;
        let second = &sound[AUDIO_RATE..2 * AUDIO_RATE];
        let rises = second.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
        assert!((435..=445).contains(&rises), "{rises} waves in a second");
        assert!((45_000..52_000).contains(&sound.len()), "{} samples in 3 seconds", sound.len());
    }
}
