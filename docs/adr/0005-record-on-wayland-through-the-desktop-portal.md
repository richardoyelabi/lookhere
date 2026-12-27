# 5. Record on Wayland through the desktop portal

Status: accepted, 2026-12-27

Wayland stops apps from watching the screen and keyboard freely. The desktop portal is the standard way to ask, and it is enough for the first version.

## Decision

| Need | What we do |
|---|---|
| Screen | The portal's ScreenCast, with the choice remembered. The desktop asks once, and later recordings start without a prompt |
| Microphone | Record from PipeWire directly. There is no prompt |
| Start and stop | One portal shortcut, Ctrl+Alt+R by default. The desktop asks once, and the user can change the keys |
| Start and stop without a shortcut | Opening Lookhere again stops, or shows its window if it is not recording. `lookhere-desktop toggle` starts and stops, and people can bind it to any key in their desktop's settings. A tray button is added where the desktop shows one |
| Highlight | A second shortcut, held while talking, Ctrl+Alt+H by default. Plain Control does not work (below) |
| Pointer | Position and shape, sent beside the video by ScreenCast. We draw it ourselves, so crops can centre on it |
| Clicks, typed keys, focused window | Not collected in the first version |

Libraries: [`ashpd`](https://crates.io/crates/ashpd) for the portal and [`pipewire`](https://crates.io/crates/pipewire) for the streams. Both are MIT and actively maintained. No code is copied from another recorder.

## Clicks and the focused window

There is no portal for either. These are the ways round it, and why we leave them out:

- **Reading input devices directly** needs the user in the `input` group. That exposes every key typed in every app, passwords included. We will not ask for it.
- **The accessibility bus** needs no permission. In a GTK app it named the window and the button pressed. Chromium said nothing until accessibility was switched on for the whole desktop, and then gave only window titles.
- **KDE** lets an app ask KWin for the active window with no prompt. **GNOME** refuses, and would need a Shell extension.

A moment is found instead from what changed on screen, where the pointer was and what was said. For web pages, the browser extension will supply real clicks. If tests show the focused app's name is missed, add it for KDE first, then as an optional GNOME extension.

## What each desktop gives

| | Screen, remembered | Shortcuts | Tray |
|---|---|---|---|
| GNOME 48 and later | Yes | Yes | Only with an extension, which Ubuntu includes |
| GNOME before 48 | Yes | No, use `lookhere-desktop toggle` | As above |
| KDE Plasma 6 | Yes | Yes | Yes |
| Hyprland | Yes | Yes | Depends on the user's bar |
| Sway and other wlroots desktops | Yes | No, use `lookhere-desktop toggle` | Depends on the user's bar |

GNOME also shows its own stop button in the top bar while anything records the screen. Pressing it closes our session, which we treat as a normal stop.

Capture, shortcuts and pointer sit behind one small interface, so macOS, Windows and X11 can each supply their own.

## What the recorder has to handle

- Shortcuts need an app ID. An app outside Flatpak must install a `.desktop` file, then call the portal's `Registry.Register` before any other portal call. Older portals lack that call; there the ID comes from how the app was launched.
- GNOME repeats `Activated` about 30 times a second while a shortcut is held. Ignore repeats until `Deactivated`.
- Plain Control as a shortcut is accepted by GNOME but never fires, and KDE leaves it unset.
- On KDE, a shortcut can come back with no key set, for example after its prompt was left unanswered. Check for this and point to `lookhere-desktop toggle`.
- Save the new restore token after every recording. If it is refused, the desktop simply asks again.
- GNOME sends a frame only when something changes, so take times from the clock and do not count frames.
- The recording can stay in memory, as [decision 3](0003-keep-the-recording-in-memory.md) asks. `lookhere make` read a video from a `memfd` through `/proc/<pid>/fd/<n>` without changes. The path has no useful file name, so pass a title and device name.

## How this was checked

In virtual desktops without a graphics card, with simulated keys and pointer:

- **GNOME 50.1:** everything in the first table except the tray button. It recorded screen and sound together, and the second recording started in 0.02 seconds with no prompt.
- **KDE Plasma 6.6.7:** both prompts, both shortcuts including holding, and the active window. The video stream would not start there, probably for lack of a graphics card, so recording on KDE is untested.
- **Hyprland and Sway:** only what their portal packages say they support.

Still to test on real machines: recording on KDE, several monitors, scaled screens, a real microphone, and the load on a laptop during a long recording.

Sources: [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.impl.portal.ScreenCast.html), [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html), [GNOME 48 for developers](https://release.gnome.org/48/developers/), [app IDs outside Flatpak](https://blogs.gnome.org/ignapk/?term_id=8), [Tauri's open Wayland shortcut change](https://github.com/tauri-apps/global-hotkey/pull/162).
