# arec-join

Joins screen recordings of one task, made on any devices, into one file that any AI assistant can read.

Put a laptop recording and a phone's own screen recording in a folder, such as one your Google Drive keeps in sync, and run:

```bash
arec-join "Checkout problem"
```

This makes a `Checkout problem-joined` folder. Give your assistant `recording.arec`, or `recording.md` if it only takes files it knows, together with the pictures in `recordings/`. Both files are the same [AREC 1.4](https://arecformat.org/spec) document.

It is a separate program that works with [Clipy](https://github.com/clipy-recorder/clipy). It is not made by Clipy.

## What it does

- **Takes videos and Clipy recordings together.** Videos from any phone or recorder work. Folders with a `recording.arec` keep their clicks, pictures and own document.
- **Puts them in the order they were made**, using the time in the file name, in the video or from the recorder. The document says which was used. `--keep-order` uses your order instead.
- **Chooses pictures of what changed on screen**, down to a short message in a corner, when a recording has only evenly spaced ones.
- **Says what is missing.** A file that is still syncing or cannot be read is named in the document, and the rest is joined.
- **Never changes your recordings.** It only reads them, and refuses to write a result where they are. A recording that a crash cut off is joined as far as it can be read.
- **Leaves out copies**, such as `clip (1).mp4`.

Videos recorded at the same time are shown one after the other, not lined up to the second.

## What it needs

- Node.js 20.19 or newer, and `ffmpeg`.
- Clipy's command line for speech: `npm install -g @clipy/cli`, then `clipy speech install` and `clipy models download english-fast`. Not needed for videos without sound.
- Captions beside a video (`phone.vtt` or `phone.srt`) are used instead of listening.

To build it: `pnpm install && pnpm build`, then `node dist/cli.js <folder>`.

## Where your data goes

`arec-join` sends nothing anywhere. Speech is read by Clipy with the settings you chose there: on your computer by default, or by a provider if you set one up. Finished transcripts are kept in your user cache folder (`AREC_JOIN_CACHE` changes where), so adding a recording later is quick.

Pictures and words are not searched for passwords or keys. Look the result over before you share it.

## Development

```bash
pnpm typecheck
pnpm test
```

Tests that make videos are skipped without `ffmpeg`. [Why it is built this way](../../docs/adr/0010-join-recordings-beside-clipy.md).
