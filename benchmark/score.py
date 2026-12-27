"""Make a bundle from a rendered fixture and check it against the agreed targets.

The scripted narration is passed in as a transcript, so the score covers everything except speech
recognition. Exits with an error if a bundle costs too much or misses an expected moment.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

TOKENS_PER_MINUTE = 6400 / 5
INDEX_TOKENS_PER_MINUTE = 2000 / 5
# An image counts as showing a moment if it holds at least this much of the expected region.
REGION_SHARE = 0.5


def timestamp(seconds):
    return f"{int(seconds // 3600):02}:{int(seconds // 60 % 60):02}:{seconds % 60:06.3f}"


def transcript(narration, seconds_per_word):
    lines = ["WEBVTT"]
    for said in narration:
        end = said["at"] + len(said["text"].split()) * seconds_per_word
        lines += ["", f"{timestamp(said['at'])} --> {timestamp(end)}", said["text"]]
    return "\n".join(lines) + "\n"


def share_shown(region, area):
    left, top, right, bottom = (
        pick(a, b) for pick, a, b in zip((max, max, min, min), region, area)
    )
    size = (region[2] - region[0]) * (region[3] - region[1])
    return max(0, right - left) * max(0, bottom - top) / size


def found_by(expected, moments):
    """How a bundle shows an expected moment: "line", "look", "screen" or None."""
    inside = [m for m in moments if expected["from"] * 1000 <= m["at_ms"] < expected["to"] * 1000]
    if any(expected["shows"].lower() in m["line"].lower() for m in inside):
        return "line"
    for kind in ("look", "screen"):
        areas = (m[kind].get("area") for m in inside if kind in m)
        if any(area and share_shown(expected["region"], area) >= REGION_SHARE for area in areas):
            return kind
    return None


def score(scenario, take_id, thread):
    moments = [m for m in thread["moments"] if m["take"] == take_id]
    scale = scenario["scale"]
    for moment in moments:
        for kind in ("look", "screen"):
            if kind in moment:
                moment[kind]["area"] = [edge / scale for edge in moment[kind]["area"]]
    return {expected["id"]: found_by(expected, moments) for expected in scenario["moments"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lookhere", type=Path, required=True, help="the lookhere program")
    parser.add_argument("--rendered", type=Path, required=True, help="folder render.mjs wrote to")
    parser.add_argument("--out", type=Path, required=True, help="a new folder for the bundle")
    parser.add_argument("fixtures", type=Path, nargs="+", help="one fixture per recording, in order")
    args = parser.parse_args()

    scenarios = [json.loads((f / "scenario.json").read_text(encoding="utf-8")) for f in args.fixtures]
    command = [args.lookhere, "make", "--out", args.out, "--zip"]
    for fixture, scenario in zip(args.fixtures, scenarios):
        folder = args.rendered / fixture.name
        vtt = folder / "transcript.vtt"
        vtt.write_text(transcript(scenario["narration"], scenario["seconds_per_word"]), encoding="utf-8")
        # The file name becomes the device name.
        video = folder / f"{scenario.get('device', 'laptop')}.mp4"
        video.unlink(missing_ok=True)
        video.hardlink_to(folder / "recording.mp4")
        command += ["--transcript", vtt, video]
    subprocess.run(command, check=True)

    thread = json.loads((args.out / "thread.json").read_text(encoding="utf-8"))
    found = {}
    for scenario, take in zip(scenarios, thread["takes"], strict=True):
        found |= score(scenario, take["id"], thread)
    minutes = sum(scenario["duration"] for scenario in scenarios) / 60
    limits = {"index": INDEX_TOKENS_PER_MINUTE * minutes, "everything": TOKENS_PER_MINUTE * minutes}
    missed = [name for name, how in found.items() if how is None]
    over = [name for name, limit in limits.items() if thread["tokens"][name] > limit]
    print(json.dumps({
        "fixtures": [scenario["name"] for scenario in scenarios],
        "moments_listed": len(thread["moments"]),
        "changes_left_out": thread["left_out"],
        "tokens": thread["tokens"],
        "limits": {name: round(limit) for name, limit in limits.items()},
        "found": found,
    }, indent=2))
    if missed or over:
        sys.exit(f"Failed. Missed: {missed or 'none'}. Over the limit: {over or 'none'}.")


if __name__ == "__main__":
    main()
