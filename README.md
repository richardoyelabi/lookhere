# Lookhere

Lookhere turns a screen recording, with your voice, into a small bundle that any AI agent or person can read and act on. It is completely free, open source and local-first: nothing leaves your device unless you send it or connect your own Google Drive.

**Status: early.** You can [record on a Linux desktop](docs/desktop.md), or use the command below on video files. macOS and Windows come next. Joining recordings through Google Drive is built, but not yet tried with a real account. See the [plan](docs/plan/plan.md).

## Use it

You need [Rust](https://rustup.rs), CMake, a C compiler, Clang and `ffmpeg`. On Ubuntu: `sudo apt install cmake clang ffmpeg`.

```bash
cargo install --git https://github.com/richardoyelabi/lookhere lookhere
lookhere make laptop.mp4 phone.mp4 --title "Checkout problem"
```

This makes a `checkout-problem` folder with `index.md` and a few screenshots, and prints a line to paste to your agent. The recordings are put in the order they were made.

- `--zip` also writes a zip to attach to a chat.
- `--transcript talk.vtt` uses a transcript you already have instead of listening.
- `--keep-order` keeps the order you gave.
- A folder made earlier can be given in place of a video, to add more recordings to it: `lookhere make checkout-problem more.mp4`.

The first run downloads two models, about 84 MB together, for reading speech and screen text. After that it works offline. Set `LOOKHERE_MODELS` to choose where they are kept.

**Recordings from several devices** can join up through your own Google Drive. See [Join recordings through Google Drive](docs/google-drive.md).

**Working with [Clipy](https://github.com/clipy-recorder/clipy)?** [arec-join](packages/join/README.md) joins its recordings with videos from your phone.

**Check a bundle before you share it.** Card numbers, passwords, tokens and API keys that Lookhere recognizes are hidden in text and pictures, but it can miss some.

## How it works

- [Bundle format](docs/spec/bundle-v1.md), with an [example](docs/spec/examples/orders-walkthrough/index.md) made by the program
- [Token benchmark](benchmark/README.md): what bundles cost, and whether the moments that matter are there
- [Decision records](docs/adr)

## Development

```bash
cargo test
cargo clippy --all-targets
cargo fmt
```

The tests need `ffmpeg`. These leave out the desktop app, which needs [more libraries](docs/desktop.md#build-it). Add `-p lookhere-desktop` for it. The specification and benchmark scripts have Python tests:

```bash
python3 -m venv .venv
.venv/bin/pip install -r requirements-dev.txt
.venv/bin/pytest
```

## License

MIT. See [LICENSE](LICENSE). The models keep their own licenses: PaddleOCR's are Apache-2.0 and Whisper's is MIT.
