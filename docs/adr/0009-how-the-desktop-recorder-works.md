# 9. How the desktop recorder works

Status: accepted, 2026-12-27. [Decision 5](0005-record-on-wayland-through-the-desktop-portal.md) covers what we ask the desktop for.

## Decision

```
portal ─► PipeWire ─► Recorder (memory) ─► core ─► bundle in the Lookhere folder ─► review ─► hand over
```

- **The recorder knows nothing about Linux.** `recorder.rs` takes pictures, pointer moves and sound from anywhere. Everything that talks to the system is in `linux/`, `macos/` or `windows/`, and the rest of the app sees one of them as `platform`. What macOS and Windows do the same way is in `native.rs`.
- **Five pictures a second.** The core looks at five, so more would be thrown away. The desktop is asked for ten at most, and each is copied only when it is due. This keeps the load low on large screens.
- **ffmpeg compresses the video as VP8 into memory.** Every distribution's ffmpeg can do that, including those that leave out H.264.
- **Sound stays apart from the video**, as plain samples. It goes straight to speech recognition, so there is nothing to compress or line up later. Gaps are filled with silence to keep time.
- **The bundle is saved before the review**, not after. Closing the window then loses nothing. Deleting something in the review rewrites the bundle, so it leaves no trace there.
- **A recording that could not be made into a bundle stays in memory** to try again, for example when the speech model could not be downloaded.
- **"Send to Claude Code" uses its [link](https://code.claude.com/docs/en/deep-links)**, which opens a terminal with the prompt typed in. The person presses Enter, so nothing is sent without them, and we do not have to know about terminals.
- **Highlights outrank everything else** when moments are chosen, because the person asked for them.
- **Linux packages are made with `cargo-deb` and `cargo-generate-rpm`.** Tauri's own packages name the app entry after the product, and the portal needs it named after the app ID.

## Consequences

- Nothing on screen shows what is being highlighted. Wayland does not let an app draw over others, except through ways GNOME does not support.
- Lookhere has to be running for its shortcut to work, so it starts at login. The window has a switch for it.
- Speech recognition in packages needs a processor with AVX2, from about 2013.
