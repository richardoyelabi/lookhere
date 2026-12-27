# Token benchmark

Measures what a recording costs an agent to read, and whether the moments that matter are still there.

## Baseline, measured 2026-12-27

One five-minute, 2560×1600 synthetic recording (`fixtures/harbor-5min`) with 11 expected key moments. Token totals are what an agent pays if it opens everything the report tells it to.

| | Images | Image tokens | Text tokens (estimated) | Total | Moments pictured |
|---|---:|---:|---:|---:|---:|
| Prototype, default settings | 30 at 1600×1000 | 62,640 | 1,368 | **64,008** | 10 of 11 |
| Clipy CLI 0.29.0 importer | 8 at 1600×1000 | 16,704 | 1,549 | **18,253** | 3 of 11 |
| Lookhere example, text and crops | 6 crops | 875 | 1,165 | **2,040** | 6 of 11, all 11 described |
| Lookhere example, everything | 6 crops, 3 screens | 4,877 | 1,165 | **6,042** | 9 of 11, all 11 described |

Totals use Claude's high-resolution tier (Claude 4.7 and later). On the standard tier each image is capped at 1,568 tokens, so the prototype costs 47,868 and Clipy 13,949.

**The Lookhere rows are not results.** A person chose its moments, crops and lines. They show the format can be this small and its crops stay readable. They do not show that software can find those moments.

The prototype missed the "Address saved" message. Its detector found it, but the 30-image cap dropped it; with the cap raised to 37 it finds all 11 for 78.6k tokens.

Limits of this measurement:

- It is one synthetic recording of a clean interface. Real screens have more motion and denser text.
- The narration is scripted and fed in as a transcript, because the speech model could not be downloaded here. Speech errors are therefore not measured.
- Clipy ran in import mode. One of its frames caught the logo partway through the drag, so it is not counted. Its live recordings collect clicks and pointer data, and would do better. An unpictured moment may still be clear from the narration.
- Text tokens are characters divided by three. There is no offline Claude tokenizer. An error here barely moves the prototype's total, but text is over half of Lookhere's.

## Run it

Needs Node with Playwright, `ffmpeg`, Python 3.11+ with `numpy` and `huggingface_hub`, and a checkout of [feedback-collector](https://github.com/richardoyelabi/feedback-collector) (measured at `2dd76d8`).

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
- `tokens.py`: the estimator. Its image formula is tested against the examples in [Claude's vision docs](https://platform.claude.com/docs/en/build-with-claude/vision).
- `baseline.py`: runs the prototype's own code on a recording and scores it.
