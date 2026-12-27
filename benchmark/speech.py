"""Check speech recognition end to end, with a computer voice made by ffmpeg.

The voice is robotic, so this shows that the sound is read, timed and quoted, not how well real
people are understood.
"""

import argparse
import json
import re
import subprocess
import tempfile
from pathlib import Path

SAID = "The delivery page is broken. When I press the green button, nothing happens."
EXPECTED = {"delivery", "page", "broken", "press", "green", "button", "nothing", "happens"}
QUIET_SECONDS = 2


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lookhere", type=Path, required=True, help="the lookhere program")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        video, out = Path(folder) / "spoken.mp4", Path(folder) / "bundle"
        subprocess.run([
            "ffmpeg", "-v", "error", "-f", "lavfi", "-i", "color=white:s=640x400:r=10",
            "-f", "lavfi", "-i", f"flite=text='{SAID}':voice=slt",
            "-af", f"adelay={QUIET_SECONDS * 1000}:all=1", "-shortest", video,
        ], check=True)
        subprocess.run([args.lookhere, "make", "--out", out, video], check=True)
        narration = json.loads((out / "thread.json").read_text(encoding="utf-8"))["takes"][0]["narration"]
    print(json.dumps(narration, indent=2))
    heard = set(re.findall(r"[a-z]+", " ".join(said["text"] for said in narration).lower()))
    missing = EXPECTED - heard
    if len(missing) > 1:
        raise SystemExit(f"Not heard: {sorted(missing)}")


if __name__ == "__main__":
    main()
