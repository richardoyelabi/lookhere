# Record on your desktop

Press a shortcut, talk while you show something, and press it again. Lookhere makes a small bundle you can look over and hand to any agent.

It runs on Linux with Wayland, on [macOS](#on-a-mac), and on [Windows](#on-windows).

## Install

Download the package from the latest [build](https://github.com/richardoyelabi/lookhere/actions/workflows/ci.yml?query=branch%3Amain), under Artifacts.

| | |
|---|---|
| Ubuntu 24.04, Debian 13 or later | `sudo apt install ./lookhere-desktop_*_amd64.deb` |
| Fedora 40 or later | `sudo dnf install ./lookhere-desktop-*.x86_64.rpm` |

It needs a processor from about 2013 or later. To build it yourself, see [below](#build-it).

## Use it

1. Open **Lookhere**. The first time, your desktop asks to add two shortcuts. Press **Add**.
2. Press **Ctrl+Alt+R**. The first time, your desktop asks which screen to share. It remembers the answer.
3. Talk while you show what you mean. **Hold Ctrl+Alt+H** while you point at something, or draw around it, to highlight it.
4. Press **Ctrl+Alt+R** again. The button your desktop shows while recording, the tray button and opening Lookhere again all stop it too.
5. Look over the result. Delete any sentence or moment you don't want to share, and rename it if you like.
6. Hand it over:
   - **Copy prompt** gives you a line to paste to any agent on this computer.
   - **Save zip for a chat** makes one file to attach to a chat assistant.

### Send to one agent

If you always use the same agent, choose it under **Settings, Send recordings to**. The list shows the ones on this computer that Lookhere can open: Claude Code, Codex and Grok Build (formerly Cursor). You then also get:

- **Send to** your agent, beside **Copy prompt**. It opens with the line typed in, and you send it yourself. Claude Code and Codex can start in a project you choose.
- **Stop and send** to your agent, in the tray menu and while recording. It does steps 4 and 6 at once, so you don't look the result over first.

Bundles are kept in `Lookhere` in your Documents folder. The first recording waits for two models to download, about 84 MB together. After that everything works offline.

## What it records

The screen you chose, your default microphone and where the pointer is. It does **not** record clicks, typed keys or which app is in front, because Linux desktops would only allow that along with access to everything you type.

- **The video and sound stay in memory.** They are gone once the bundle is made, and are never written to disk by Lookhere.
- **Card numbers and secret keys are hidden** in text and pictures where Lookhere recognizes them. It can miss some, so look before you share.
- **Nothing is sent anywhere** until you hand it over. If you [connect Google Drive](google-drive.md), a recording is also saved there once you have looked it over.
- Lookhere starts when you log in, so the shortcut works. It records nothing until you press it. There is a switch for this under Settings.

## Desktops

| | Shortcuts | While recording |
|---|---|---|
| GNOME 48 and later | Yes | A button in the top bar |
| KDE Plasma 6 | Yes | The tray button |
| Hyprland | Yes | The tray button, or Lookhere's window if there is no tray |
| GNOME before 48, Sway and others | Set your own, below | As above |

Where apps cannot have shortcuts, add one in your desktop's keyboard settings that runs `lookhere-desktop toggle`. `lookhere-desktop send` stops and opens the agent you chose under Settings. Highlighting is not available there.

It was tested in a virtual GNOME 50 desktop, with simulated keys and pointer and a tone as the microphone. **Not tried yet:** a real computer, KDE, Hyprland and Sway, several monitors, scaled screens, and recordings longer than a few minutes.

## On a Mac

You need macOS 13 or later. Download `lookhere-macos-15` for a Mac with an Apple processor, or `lookhere-macos-15-intel` for an older one, from the same [build](https://github.com/richardoyelabi/lookhere/actions/workflows/ci.yml?query=branch%3Amain). Unpack it and drag **Lookhere** to Applications before you open it.

The app is not signed with an Apple membership yet, so macOS stops it the first time. Go to **System Settings, Privacy & Security**, and press **Open Anyway**.

It works as above, with these differences:

- **Shortcuts are ⌃⌥R to record and ⌃⌥H to highlight.** They need no permission.
- **It records the screen the pointer is on** when you start. Large screens are saved at up to 2560 pixels across.
- **The first recording asks for the screen and the microphone.** After allowing the screen, quit Lookhere and open it again. macOS may check now and then that you still want this. Until the app is signed, each new version has to be allowed again.
- **Stop** with the shortcut, the button in the menu bar, or by opening Lookhere again.

`ffmpeg` is [inside the app](third-party.md), so there is nothing else to install.

It was tested on GitHub's Macs, with simulated keys and pointer and a computer voice as the microphone. **Not tried yet:** a Mac someone uses, the permission questions, several monitors, and long recordings.

## On Windows

You need Windows 10 (version 1903) or later. Download `lookhere-windows` from the same [build](https://github.com/richardoyelabi/lookhere/actions/workflows/ci.yml?query=branch%3Amain) and run the installer. It needs no administrator.

The app is not signed yet, so Windows may say it protected your PC. Press **More info**, then **Run anyway**.

It works as at the top of this page, with these differences:

- **It records the screen the pointer is on** when you start, and Windows draws a colored border around it. Nothing asks for permission.
- **Stop** with the shortcut, the button near the clock, or by opening Lookhere again.
- `ffmpeg` is [inside the app](third-party.md), so there is nothing else to install.

It was tested on GitHub's Windows machines, with simulated keys and pointer. **Not tried yet:** a real computer, a microphone, several or scaled monitors, and long recordings.

## If something goes wrong

- **"No speech was heard":** check that the right microphone is chosen in your sound settings.
- **The speech model could not be downloaded:** the recording is kept. Try again, or make the bundle without speech.
- **The shortcut does nothing:** check that Lookhere is running, and look at its page in your desktop's app settings. Another app may have the same keys.
- **To record another screen:** press **Choose another screen** under Settings, and your desktop asks again next time.

## Build it

```bash
sudo apt install cmake clang ffmpeg libwebkit2gtk-4.1-dev libpipewire-0.3-dev libayatana-appindicator3-dev
cargo run -p lookhere-desktop
```

On a Mac, `brew install cmake ffmpeg`, then the same `cargo run`. To make the app, follow the `mac` job in [`ci.yml`](../.github/workflows/ci.yml). The `windows` job there shows both for Windows, which also needs CMake and LLVM.

For a Linux package: `cargo install cargo-deb`, then `cargo deb -p lookhere-desktop`.
