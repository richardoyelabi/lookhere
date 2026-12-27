"""Keep the bundle schema and its worked example honest."""

import json
import re
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from tokens import image_tokens, text_tokens

SPEC = Path(__file__).parents[1]
EXAMPLE = SPEC / "examples" / "orders-walkthrough"
SCHEMA = json.loads((SPEC / "bundle-v1.schema.json").read_text(encoding="utf-8"))
VALIDATOR = Draft202012Validator(SCHEMA)


@pytest.fixture
def thread():
    return json.loads((EXAMPLE / "thread.json").read_text(encoding="utf-8"))


@pytest.fixture
def index():
    return (EXAMPLE / "index.md").read_text(encoding="utf-8")


def images(thread, kind):
    return [moment[kind] for moment in thread["moments"] if kind in moment]


def test_example_matches_the_schema(thread):
    Draft202012Validator.check_schema(SCHEMA)
    assert [error.message for error in VALIDATOR.iter_errors(thread)] == []


def test_unknown_fields_are_allowed(thread):
    thread["added_later"] = thread["moments"][0]["added_later"] = True
    assert VALIDATOR.is_valid(thread)


@pytest.mark.parametrize("path", ["/etc/passwd", "../secret.png", "look/../../x.png", "https://x.test/a.png"])
def test_image_paths_cannot_leave_the_bundle(thread, path):
    next(m for m in thread["moments"] if "look" in m)["look"]["path"] = path
    assert not VALIDATOR.is_valid(thread)


def test_images_on_disk_are_the_ones_listed(thread):
    listed = {image["path"] for kind in ("look", "screen") for image in images(thread, kind)}
    assert listed == {path.relative_to(EXAMPLE).as_posix() for path in EXAMPLE.rglob("*.png")}


def test_index_and_thread_agree(thread, index):
    assert re.findall(r"^- `([a-z0-9-]+)`", index, re.M) == [m["id"] for m in thread["moments"]]
    assert re.findall(r"\[look\]\(([^)]+)\)", index) == [image["path"] for image in images(thread, "look")]
    assert re.findall(r"\[whole screen\]\(([^)]+)\)", index) == [image["path"] for image in images(thread, "screen")]
    assert {m["take"] for m in thread["moments"]} <= {take["id"] for take in thread["takes"]}


def test_token_counts_are_measured(thread, index):
    look, screens = (sum(image_tokens(*i["size"]) for i in images(thread, kind)) for kind in ("look", "screen"))
    assert thread["tokens"] == {
        "index": text_tokens(index),
        "look": look,
        "everything": text_tokens(index) + look + screens,
    }
