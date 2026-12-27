# Plan

Status: agreed, 27 December 2026.

## The first version

1. Press record, talk, stop.
2. Get one small text file with key screenshots. Give an agent the folder, or attach it to a chat.
3. If Google Drive is connected, it is saved there too, and recordings from your other devices join it.

It is free, with no Lookhere account and no server. What it offers that Clipy's free version does not is step 3.

## Steps

Each step ends with something Richard can use.

| Step | What works at the end | Includes |
|---|---|---|
| **1. Files in, bundle out** | `lookhere make laptop.mp4 phone.mp4` writes one bundle covering both | Speech, moment picking, cropping, hiding secrets, the benchmark in CI |
| **2. Record on the desktop** | Press a hotkey or tray button, talk, stop, hand it over | One system first, Linux on Wayland ([how](../adr/0005-record-on-wayland-through-the-desktop-portal.md)); then macOS and Windows. A look at the bundle before sharing, where any moment can be deleted |
| **3. Google Drive** | A phone video shared to Drive joins a laptop recording | Connect Drive, save takes, Add from Drive. A take joins the last thread if it starts within 30 minutes, and can be moved |

**The first release is all three steps**, so Drive is there from the start. Steps 2 and 3 can be built at the same time once step 1 works.

## Later, in rough order

Browser extension with dev mode for web pages, then phone apps, then dev mode for desktop and phone apps, then store listings. Each gets its own short plan when we reach it.

Not planned until someone needs them: share links, same-Wi-Fi transfer, other clouds, an MCP server, and fetching detail by command. An agent can open the files itself.

## Token target

On a scripted five-minute recording, the prototype costs an agent **64,008 tokens** and shows 10 of 11 key moments. See [the benchmark](../../benchmark/README.md).

**Target: at most 6,400 tokens for five minutes, with every key moment found.** That is the 10× cut in the brief, and about a third of what Clipy's importer costs on the same recording. It counts opening every image as well as the text. A moment is found if its line or an image shows it.

The hand-made example costs about 6,000 if everything is opened, and about 2,000 for the text and small images. It shows that the size is possible. Step 1 has to show that software can choose the moments.

CI fails if a recording goes over the target or loses a moment. We start with the current test recording and add two in step 1: a dense desktop app with small text, and a laptop recording followed by a phone recording.

## Decided by Richard, 27 December 2026

- **The token target** is at most 6,400 for a five-minute recording, with every key moment found.
- **Files in Drive are plain**, without encryption of our own ([4](../adr/0004-join-devices-through-google-drive.md)).

Still to come: Richard's test of the sample attachment in chat assistants. It may change how a bundle is attached, and does not hold up step 1.

## What Richard will need to set up

| When | What |
|---|---|
| Step 3 | A free Google Cloud project |
| Before a public release | A domain, the `lookhere` names on PyPI and npm, and Apple's $99-a-year membership for a Mac app that opens without warnings |

## Settled without asking

- Rust core and Tauri desktop app ([1](../adr/0001-rust-core-native-capture.md)).
- No language model writes the text ([2](../adr/0002-describe-moments-without-a-model.md)).
- The raw recording stays in memory, so nothing unredacted is written to disk ([3](../adr/0003-keep-the-recording-in-memory.md)).
- Threads across devices come first instead of in the brief's fourth milestone, because they are the main reason to build this.
- No Anthropic API key for now. Image costs follow a published formula, and text estimates are good enough to compare versions.
