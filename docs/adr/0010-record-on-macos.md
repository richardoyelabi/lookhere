# 10. Record on macOS

Status: accepted, 2026-12-27. [Decision 9](0009-how-the-desktop-recorder-works.md) covers what is shared with Linux.

## Decision

- **ScreenCaptureKit records the screen**, called directly through the `objc2` bindings. It is the only way Apple still supports, and it scales pictures for us.
- **The screen with the pointer is recorded, without asking which.** Apple's own picker would avoid the screen permission, but it would ask before every recording.
- **The microphone comes through `cpal`**, which also works on Windows. macOS 15 can send it along with the screen, but older versions cannot.
- **Shortcuts are registered with macOS**, which needs no permission. Watching the keyboard would need one that lets an app read everything you type.
- **ffmpeg goes inside the app.** Macs have no package manager to bring it. We build it from source with only LGPL and BSD parts, as separate programs, so the MIT license of our code is not affected. See [third-party.md](../third-party.md).
- **CI records with the finished app** on Apple and Intel Macs, because nobody on the project has tried one by hand yet.

## Consequences

- The app is not signed with an Apple membership. People have to choose **Open Anyway**, and macOS forgets the permissions with each new version. A paid membership fixes both.
- The shortcuts use the same keys as VoiceOver commands, so people who use VoiceOver may need others. There is no way to change them yet.
