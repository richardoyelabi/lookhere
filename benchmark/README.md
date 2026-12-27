# Token benchmark

Measures what a recording costs an agent to read, and whether the moments that matter are still there.

## Results, 27 December 2026

The target is at most 6,400 tokens for five minutes, with every expected moment found. Totals are what an agent pays if it opens everything.

| Recording | Length | Text | Crops | Whole screens | Total | Moments found |
|---|---:|---:|---:|---:|---:|---:|
| `harbor-5min`: a web back office, then a desktop app | 5:00 | 1,646 | 1,942 (16) | 2,520 (2) | **6,108** | 11 of 11 |
| `ledger-dense-5min`: a crowded desktop app, small text | 5:00 | 1,508 | 1,323 (17) | 2,392 (2) | **5,223** | 9 of 9 |
| `handoff-laptop` and `handoff-phone`: a website, then its phone app | 5:00 | 1,150 | 1,142 (10) | 2,036 (2) | **4,328** | 9 of 9 |

An agent that reads the text and crops, and skips the whole screens, pays 2,300 to 3,600.

A moment is found if, in its time window, a line has the expected words or a picture holds at least half of the expected part of the screen. CI makes these bundles again on every change and fails if one goes over the target or misses a moment.

What these results do not show:

- The recordings are synthetic, and the rules were tuned on them. Real screens move more, and people wander more.
- The narration is scripted and given as a transcript, so mistakes in speech recognition are not counted. `speech.py` checks separately that a computer voice is heard.
- Text tokens are characters divided by three. There is no offline Claude tokenizer.

## Compared with the prototype and Clipy

Measured on `harbor-5min`:

| | Images | Image tokens | Text tokens (estimated) | Total | Moments pictured |
|---|---:|---:|---:|---:|---:|
| Prototype, default settings | 30 at 1600×1000 | 62,640 | 1,368 | **64,008** | 10 of 11 |
| Clipy CLI 0.29.0 importer | 8 at 1600×1000 | 16,704 | 1,549 | **18,253** | 3 of 11 |
| Lookhere | 16 crops, 2 screens | 4,462 | 1,646 | **6,108** | 9 of 11, all 11 found |

Prototype and Clipy moments are counted only if pictured, because neither describes the screen in words. An unpictured moment may still be clear from the narration.

Totals use Claude's high-resolution tier (Claude 4.7 and later). On the standard tier each image is capped at 1,568 tokens, so the prototype costs 47,868 and Clipy 13,949.

The prototype missed the "Address saved" message. Its detector found it, but the 30-image cap dropped it; with the cap raised to 37 it finds all 11 for 78.6k tokens.

Clipy ran in import mode. One of its frames caught the logo partway through the drag, so it is not counted. Its live recordings collect clicks and pointer data, and would do better.

## Run it

Needs Node with Playwright, `ffmpeg` and Python 3.11+.

```bash
node benchmark/render.mjs benchmark/fixtures/harbor-5min /tmp/rendered/harbor-5min
cargo build --release
python benchmark/score.py --lookhere target/release/lookhere \
  --rendered /tmp/rendered --out /tmp/harbor-bundle benchmark/fixtures/harbor-5min
```

Give several fixtures to join them as one bundle.

### The prototype's baseline

Also needs `numpy`, `huggingface_hub` and a checkout of [feedback-collector](https://github.com/richardoyelabi/feedback-collector) (measured at `2dd76d8`).

```bash
node benchmark/render.mjs benchmark/fixtures/harbor-5min /tmp/bench
python benchmark/baseline.py --prototype ../feedback-collector \
  --fixture benchmark/fixtures/harbor-5min \
  --recording /tmp/bench/recording.mp4 --out /tmp/bench/prototype
```

The recorded output is in [baseline-result.json](baseline-result.json). For the Clipy row, run `clipy context import /tmp/bench/recording.mp4 --transcript /tmp/bench/prototype/transcript.vtt`.

## Files

- `fixtures/<name>/scenario.json`: the script. What is on screen when, what is said, and each expected moment with the time window and screen region that shows it.
- `render.mjs`: turns a fixture into a video.
- `score.py`: makes a bundle from rendered fixtures and checks it against the target.
- `speech.py`: checks speech recognition with a computer voice.
- `tokens.py`: the estimator. Its image formula is tested against the examples in [Claude's vision docs](https://platform.claude.com/docs/en/build-with-claude/vision).
- `baseline.py`: runs the prototype's own code on a recording and scores it.
