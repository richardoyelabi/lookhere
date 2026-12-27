# 2. Moment lines are facts, written without a language model

Status: proposed, 2026-12-27

## Decision

`index.md` is assembled from recorded facts: what was clicked, what text appeared or went away, which window took focus, what was said. No language model is involved by default, and the summary is a factual header rather than prose.

## Why

- Nothing leaves the device by default, and a local language model would be another large download before the first useful result.
- The reader is usually a capable model. It needs accurate evidence more than our interpretation, and a wrong summary is worse than none.
- Lines built from facts can be tested exactly, so CI can check them.

## Consequences

- An imported video has no clicks or accessibility tree. Its lines come from OCR differences and will be plainer, with more look images. The benchmark must cover both kinds.
- A user or a model can add a summary later. `summary.source` says who wrote it.
