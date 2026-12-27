# 1. A Rust core with native capture

Status: accepted, 2026-12-27

## Decision

One Rust library turns a recording into a bundle: it picks moments, crops images, hides secrets and counts tokens. A command-line tool and a Tauri 2 desktop app use it.

- **Capture:** ScreenCaptureKit on macOS, Windows Graphics Capture, PipeWire on Linux.
- **Speech:** whisper.cpp, with a small model by default.
- **On-screen text:** PaddleOCR's small models, run in Rust by `rten`. See [record 6](0006-read-screens-with-paddleocr.md).
- **Video files:** a bundled LGPL build of ffmpeg, as a separate program. Until there are installers, the one already on the computer.

## Why

The same library can later run in the browser extension and inside native iPhone and Android apps, so the hard part is written once. The libraries exist under licenses that fit MIT. Python, which the prototype uses, would have to be replaced at the first phone app. Electron would be a larger download and would not help on phones.

## To check early

- Tauri's global hotkey does not support Wayland. Checked: we call the desktop portal directly ([5](0005-record-on-wayland-through-the-desktop-portal.md)).
- Click and accessibility data need an extra permission on macOS. The first version works without them, from pixels and speech.

Limits that matter for later apps: Android asks for consent before every recording, and iPhone recording extensions are reported to get about 50 MB of memory.

Sources: [Tauri and Wayland](https://github.com/tauri-apps/tauri/discussions/10017), [Android](https://developer.android.com/media/grow/media-projection), [Apple forum](https://developer.apple.com/forums/thread/651367).
