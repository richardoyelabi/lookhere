"""Measure the feedback-collector prototype on a fixture recording.

The speech model is replaced by the fixture's scripted narration, so the result does not depend on
a model download. Everything else is the prototype's own code with its default settings.
"""

import argparse
import json
import sys
from pathlib import Path

from tokens import HIGH_RESOLUTION, STANDARD, image_tokens, text_tokens


def scripted_transcript(scenario):
    from feedback_collector.models import Segment, Transcript, Word

    pace = scenario["seconds_per_word"]
    segments = []
    for line in scenario["narration"]:
        words = tuple(
            Word(line["at"] + index * pace, line["at"] + (index + 1) * pace, text)
            for index, text in enumerate(line["text"].split())
        )
        segments.append(Segment(words[0].start, words[-1].end, line["text"], words))
    return Transcript(tuple(segments), "en", "scripted", "none")


def missed_moments(moments, frame_times):
    return [m["id"] for m in moments if not any(m["from"] <= time < m["to"] for time in frame_times)]


def measure(fixture: Path, recording: Path, out_dir: Path) -> dict:
    from feedback_collector.media import scaled_size
    from feedback_collector.pipeline import Options, process

    scenario = json.loads((fixture / "scenario.json").read_text(encoding="utf-8"))

    class Scripted:
        def transcribe(self, video, offset=0.0):
            return scripted_transcript(scenario)

    options = Options(out_dir=out_dir, force=True)
    report = process(recording, options, Scripted())
    size = scaled_size(report.width, report.height, options.frame_width)
    text = text_tokens((out_dir / "report.md").read_text(encoding="utf-8"))
    count = len(report.frames)
    high, standard = (count * image_tokens(*size, tier) for tier in (HIGH_RESOLUTION, STANDARD))
    return {
        "fixture": scenario["name"],
        "frames": count,
        "candidates": report.candidate_count,
        "frame_size": list(size),
        "image_bytes": sum(path.stat().st_size for path in (out_dir / "frames").iterdir()),
        "text_tokens_estimated": text,
        "image_tokens": {"high_resolution": high, "standard": standard},
        "total_tokens": {"high_resolution": high + text, "standard": standard + text},
        "expected_moments": len(scenario["moments"]),
        "missed_moments": missed_moments(scenario["moments"], [frame.time for frame in report.frames]),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prototype", type=Path, required=True, help="feedback-collector checkout")
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--recording", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    sys.path.insert(0, str(args.prototype.resolve() / "src"))
    print(json.dumps(measure(args.fixture, args.recording, args.out), indent=2))


if __name__ == "__main__":
    main()
