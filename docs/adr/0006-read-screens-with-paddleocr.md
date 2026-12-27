# 6. Read screen text with PaddleOCR's small models

Status: accepted, 2026-12-27

## Decision

PaddleOCR's PP-OCRv6 small models find and read text on every system. `rten`, a Rust library, runs them. Whisper's multilingual base model, compressed to 57 MB, handles speech.

Both are downloaded on first use, checked against a fixed checksum, and kept.

## Why

Moment lines are mostly screen text, and hiding secrets depends on reading them. On the same frames:

| | `ocrs`, the earlier choice | PP-OCRv6 small |
|---|---|---|
| "Unpaid" | often "npai" or "nnai" | right |
| "€411.75" | "E411.75", as it has no € | right |
| Languages | Latin letters only | about 50 |
| Download | 12 MB | 27 MB |
| One 2560×1600 screen | about 1 s | about 2 s |

Using one reader everywhere also means the benchmark in CI tests what people get. A system's own reader can be added later if it is better or faster.

The models come from RapidAI's package on PyPI, because PaddleOCR publishes them in another format and files on PyPI cannot change. Only lines whose pixels changed are read again.

## Limits

- Text at an angle or running vertically is not read.
- A five-minute recording takes about 50 seconds to process on four processor cores. Most of that is reading text.
