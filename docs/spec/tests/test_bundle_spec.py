"""Keep the bundle schema and its worked example honest."""

import copy
import json
import re
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from tokens import image_tokens, text_tokens

SPEC = Path(__file__).parents[1]
EXAMPLE = SPEC / "examples" / "thread-q7m2x4kd"
SCHEMA = json.loads((SPEC / "bundle-v1.schema.json").read_text(encoding="utf-8"))
VALIDATOR = Draft202012Validator(SCHEMA)


@pytest.fixture
def thread():
    return json.loads((EXAMPLE / "thread.json").read_text(encoding="utf-8"))


def test_schema_is_valid():
    Draft202012Validator.check_schema(SCHEMA)


def test_example_matches_the_schema(thread):
    assert [error.message for error in VALIDATOR.iter_errors(thread)] == []


def test_unknown_fields_are_allowed(thread):
    thread["added_in_1_1"] = thread["moments"][0]["added_in_1_1"] = True
    assert VALIDATOR.is_valid(thread)


@pytest.mark.parametrize("path", ["/etc/passwd", "../secret.webp", "moments/../../x.webp", "C:\\x.webp", "https://x.test/a.webp"])
def test_paths_cannot_leave_the_bundle(thread, path):
    thread["moments"][0]["crop"]["path"] = path
    assert not VALIDATOR.is_valid(thread)


def test_look_needs_a_crop(thread):
    moment = copy.deepcopy(next(m for m in thread["moments"] if m.get("look")))
    del moment["crop"]
    thread["moments"] = [moment]
    assert not VALIDATOR.is_valid(thread)


def test_every_referenced_file_exists(thread):
    paths = [m[kind]["path"] for m in thread["moments"] for kind in ("crop", "frame") if kind in m]
    paths += [take["transcript"] for take in thread["takes"]]
    assert [path for path in paths if not (EXAMPLE / path).is_file()] == []


def test_ids_resolve(thread):
    takes = {take["id"] for take in thread["takes"]}
    moments = {moment["id"] for moment in thread["moments"]}
    assert {m["take"] for m in thread["moments"]} <= takes
    assert {m for section in thread["sections"] for m in section["moments"]} == moments


def test_index_lists_every_moment_and_links_the_look_images(thread):
    index = (EXAMPLE / "index.md").read_text(encoding="utf-8")
    assert re.findall(r"^- `([a-z0-9-]+)`", index, re.M) == [m["id"] for m in thread["moments"]]
    assert re.findall(r"\[look\]\(([^)]+)\)", index) == [m["crop"]["path"] for m in thread["moments"] if m.get("look")]


def test_reported_cost_is_the_measured_cost(thread):
    cost = thread["cost"]
    look = sum(image_tokens(*m["crop"]["size"]) for m in thread["moments"] if m.get("look"))
    assert cost["index"] == text_tokens((EXAMPLE / "index.md").read_text(encoding="utf-8"))
    assert cost["look"] == look
    assert cost["handoff"] == cost["index"] + look
    assert len(cost["sections"]) == len(thread["sections"])
