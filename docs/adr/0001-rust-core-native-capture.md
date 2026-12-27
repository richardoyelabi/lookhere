# 1. A Rust core with native capture on each platform

Status: proposed, 2026-12-27

## Decision

**Core.** One Rust workspace holds moment detection, frame selection, redaction, bundle writing and token estimation. The core does no capture and no network access; sync and links live in a separate `transfer` crate. It takes a stream of timed events (frames, words, inputs, screen text, logs) and returns a bundle. Every surface, and every test, feeds it the same way.

| Surface | Shell | How it uses the core |
|---|---|---|
| CLI and MCP server | Rust | directly |
| Desktop | Tauri 2 | directly |
| Browser extension | TypeScript | WebAssembly |
| iOS | Swift | UniFFI bindings |
| Android | Kotlin | UniFFI bindings |
| Cloud service and link viewer | TypeScript | WebAssembly, for the viewer only |

**Capture** uses each system's own API: ScreenCaptureKit, Windows Graphics Capture, PipeWire through the desktop portal, ReplayKit and MediaProjection.

**Speech** is whisper.cpp. **On-screen text** comes from the page's DOM or the accessibility tree when available, then the system's own OCR, then the `ocrs` crate where there is none.

**Video import** uses an LGPL build of ffmpeg as a separate bundled program, so users install nothing and Lookhere stays MIT.

## Why

- Frames must be compared, cropped and redacted quickly on phones, and the same code must run in a browser. Rust does both. Python, which the prototype uses, does neither well.
- The needed libraries exist under compatible licenses: `screencapturekit`, `windows-capture`, `ashpd`, `whisper-rs`, `image_hasher`, `uniffi` (MPL-2.0, fine as an unmodified dependency) and the MCP SDK `rmcp`.
- Tauri 2 is the current stable release (2.13). Version 3 is in alpha, so we start on 2.

## Alternatives

- **Electron and TypeScript.** Simpler for desktop and extension, but a much larger download, and mobile would need a second core.
- **Kotlin Multiplatform.** Good on mobile, weaker for desktop capture and whisper.cpp.
- **Tauri for mobile too.** The hard part on phones is the capture service, which must be native anyway.
- **Porting the prototype's Python.** Quickest to parity, then rewritten at M2.

## Known risks

Each gets a small spike before the milestone that depends on it.

| Risk | Needed by |
|---|---|
| Tauri's global hotkey did not support Wayland when last checked. We would call the desktop portal's shortcut API ourselves. | M2 |
| macOS needs the accessibility permission for on-screen text and clicks. Without it we fall back to OCR and record a gap, rather than block the first recording. | M2 |
| Speech in the extension means running whisper.cpp in WebAssembly, whose speed we have not measured. The fallback is passing audio to the desktop app. | M3 |
| Chrome can record a tab from one click through an offscreen document. Firefox lacks the same route and probably needs its own recorder page and a picker. | M3 |
| iOS broadcast extensions are reported to be limited to about 50 MB of memory. The extension can only encode to disk; the app does the rest afterwards. | M5 |
| Android asks for consent before every recording, and iOS shows its own start sheet. "One gesture" on phones means one gesture plus the system's prompt. | M5 |

Sources: [Chrome screen capture](https://developer.chrome.com/docs/extensions/how-to/web-platform/screen-capture), [Android media projection](https://developer.android.com/media/grow/media-projection), [Apple forum on the memory limit](https://developer.apple.com/forums/thread/651367), [Tauri and Wayland](https://github.com/tauri-apps/tauri/discussions/10017). The Firefox and macOS rows are from general knowledge and still need checking.
