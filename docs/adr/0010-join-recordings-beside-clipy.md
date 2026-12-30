# 10. Join recordings beside Clipy, not inside it

Status: accepted, 2026-12-30.

## Decision

Joining recordings from several devices is a TypeScript package, `packages/join`, that reads and writes Clipy's open format (AREC 1.4). It is laid out like Clipy's own packages, so it can move there if they want it, and works as an add-on if they do not.

- **It meets Clipy only at its command line and its files.** It runs `clipy context import --local` for speech and imports none of Clipy's code. No Clipy code is copied.
- **It has no runtime dependencies.** Clipy asks for a reason for each one.
- **The result is one ordinary AREC.** Time runs on across the recordings, so tools that know nothing about joining still read it. Each moment also has `recording` and `recording_t_ms`, which readers ignore if they do not know them.
- **It finds screen changes itself.** Clipy 0.30.0's local import keeps three evenly spaced pictures of a video that has no clicks. The rules are a simpler version of those in [ADR 7](0007-find-moments-from-pixels.md), without reading text.
- **It reads a synced folder and does not talk to Google Drive.** So it needs no Google project or sign-in.

## Checked on 30 December 2026

With Clipy 0.30.0 and the four [benchmark](../../benchmark/README.md) recordings, which are synthetic:

| | Text | Close-ups | Whole screens | Total tokens |
|---|---:|---:|---:|---:|
| laptop and phone, joined | 2,096 | 1,771 (6) | 5,468 (7) | **9,335** |
| `harbor-5min` | 2,843 | 1,955 (7) | 10,672 (8) | **15,470** |
| `ledger-dense-5min` | 2,787 | 1,946 (12) | 5,980 (5) | **10,713** |

Totals leave out the whole screens behind close-ups, which are there to open if needed. They are over the 6,400 agreed for Lookhere's own bundles, because nothing here reads the screen's text to choose smaller pictures.

25 of the 29 expected moments have a picture taken when they happened. In the other four nothing changed on screen, and the picture taken before shows them (checked by eye).

Not checked: a recording made by a person, a real phone's file, and Clipy on Windows or macOS.
