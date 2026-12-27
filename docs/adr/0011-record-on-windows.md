# 11. Record on Windows

Status: accepted, 2026-12-27. [Decision 9](0009-how-the-desktop-recorder-works.md) covers what is shared with the other systems, and [decision 10](0010-record-on-macos.md) the microphone, shortcuts and `ffmpeg`, which work as on macOS.

## Decision

- **Windows Graphics Capture records the screen**, called directly through Microsoft's `windows` bindings. It needs no permission and shows its own border while recording. The older Desktop Duplication shows nothing and leaves out the pointer.
- **We look for a new picture ten times a second** instead of being told about each one. That limits the work on fast screens, and keeps everything on one thread.
- **The installer is for one person**, so it needs no administrator.
- **CI records with the installed app.** GitHub's Windows machines have no sound device, so speech is not covered there.

## Consequences

- The installer is not signed, so Windows warns about it. That needs a certificate.
- There is one build, for x64. Windows on ARM can run it, more slowly.
