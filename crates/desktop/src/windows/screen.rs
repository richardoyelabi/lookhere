//! Pictures of the screen from Windows Graphics Capture, and where the pointer is.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::{Interface, factory};

use crate::microphone;
use crate::recorder::Recorder;

/// Twice as often as the video keeps, so a kept picture is never much out of date.
const LOOK_EVERY: Duration = Duration::from_millis(100);
const LOOK_AT_POINTER_EVERY: Duration = Duration::from_millis(30);

/// Windows asks nothing. It draws a border around the screen while it is recorded.
pub struct Share {
    /// Only Linux needs one of these to share the same screen again.
    pub token: Option<String>,
}

impl Share {
    pub async fn ask(_: Option<&str>) -> Result<Option<Self>> {
        Ok(Some(Self { token: None }))
    }

    pub async fn record(&self, recorder: Recorder) -> Result<Streams> {
        Streams::start(recorder)
    }

    /// Windows has no button of its own to stop.
    pub async fn closed(&self) {
        std::future::pending().await
    }

    pub async fn close(&self) {}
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
    // SAFETY: this thread is ours, and nothing on it has chosen another way.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let monitor = Monitor::under(pointer())?;
    let mut screen = Screen::open(&monitor).context("Windows did not share the screen")?;

    // Recording goes on without a microphone. The review says that no speech was heard.
    let microphone = microphone::listen(recorder.clone());
    if let Err(error) = &microphone {
        eprintln!("No microphone: {error:#}");
    }

    let mut next = Instant::now();
    loop {
        if Instant::now() >= next {
            screen.look(recorder).context("Windows stopped sending the screen")?;
            next = Instant::now() + LOOK_EVERY;
        }
        let at = pointer().and_then(|at| monitor.place(at));
        recorder.point(|pointer| pointer.at = at);
        match stopped.recv_timeout(LOOK_AT_POINTER_EVERY) {
            Err(RecvTimeoutError::Timeout) => (),
            _ => return screen.close(),
        }
    }
}

/// In pixels, from the top left of the main screen.
fn pointer() -> Option<POINT> {
    let mut at = POINT::default();
    // SAFETY: it only writes the point. It fails while the screen is locked.
    unsafe { GetCursorPos(&mut at) }.ok().map(|()| at)
}

struct Monitor {
    handle: HMONITOR,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Monitor {
    /// The one with the pointer, or else the main one.
    fn under(pointer: Option<POINT>) -> Result<Self> {
        let mut info =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..MONITORINFO::default() };
        // SAFETY: `info` says how large it is.
        let handle = unsafe {
            let handle = MonitorFromPoint(pointer.unwrap_or_default(), MONITOR_DEFAULTTOPRIMARY);
            GetMonitorInfoW(handle, &mut info).ok().context("There is no screen.")?;
            handle
        };
        let area = info.rcMonitor;
        Ok(Self { handle, left: area.left, top: area.top, right: area.right, bottom: area.bottom })
    }

    /// Where a point is in the recording, if it is on this screen.
    fn place(&self, at: POINT) -> Option<(i32, i32)> {
        let inside =
            (self.left..self.right).contains(&at.x) && (self.top..self.bottom).contains(&at.y);
        inside.then_some((at.x - self.left, at.y - self.top))
    }
}

struct Screen {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shared: IDirect3DDevice,
    frames: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
    /// Where the processor can read a picture. Made for the first one, and again if the size changes.
    readable: Option<ID3D11Texture2D>,
}

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const FRAMES: i32 = 2;

impl Screen {
    fn open(monitor: &Monitor) -> Result<Self> {
        let (device, context) = graphics_device()?;
        // SAFETY: every handle comes from Windows just before it is used.
        let (shared, item): (IDirect3DDevice, GraphicsCaptureItem) = unsafe {
            let shared = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?;
            let items = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            (shared.cast()?, items.CreateForMonitor(monitor.handle)?)
        };
        let size = item.Size()?;
        let frames = Direct3D11CaptureFramePool::CreateFreeThreaded(&shared, FORMAT, FRAMES, size)?;
        let session = frames.CreateCaptureSession(&item)?;
        session.StartCapture()?;
        Ok(Self { device, context, shared, frames, session, size, readable: None })
    }

    /// Pass on the newest picture, if there is one. Windows only sends one when something changed.
    fn look(&mut self, recorder: &Recorder) -> Result<()> {
        let mut newest = None;
        while let Ok(frame) = self.frames.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return Ok(()) };
        let size = frame.ContentSize()?;
        if size != self.size {
            // The screen's resolution changed.
            self.frames.Recreate(&self.shared, FORMAT, FRAMES, size)?;
            (self.size, self.readable) = (size, None);
            return Ok(());
        }
        // SAFETY: the picture is only read while it is mapped, and rows are as long as Windows says.
        unsafe {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let picture: ID3D11Texture2D = access.GetInterface()?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            picture.GetDesc(&mut about);
            if self.readable.is_none() {
                let wanted = D3D11_TEXTURE2D_DESC {
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                    ..about
                };
                self.device.CreateTexture2D(&wanted, None, Some(&mut self.readable))?;
            }
            let readable = self.readable.as_ref().context("no room for the picture")?;
            self.context.CopyResource(readable, &picture);
            let mut mapped = Default::default();
            self.context.Map(readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let (width, height) = (about.Width as usize, about.Height as usize);
            let stride = mapped.RowPitch as usize;
            let pixels = std::slice::from_raw_parts(
                mapped.pData.cast::<u8>(),
                stride * (height - 1) + 4 * width,
            );
            recorder.show(width, height, stride, pixels, false);
            self.context.Unmap(readable, 0);
        }
        Ok(())
    }

    fn close(self) -> Result<()> {
        self.session.Close()?;
        Ok(self.frames.Close()?)
    }
}

/// The graphics card, or Windows' own stand-in where there is none.
fn graphics_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let open = |kind| {
        let (mut device, mut context) = (None, None);
        // SAFETY: it only writes the two results.
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }?;
        anyhow::Ok((device.context("no device")?, context.context("no context")?))
    };
    open(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| open(D3D_DRIVER_TYPE_WARP))
}
