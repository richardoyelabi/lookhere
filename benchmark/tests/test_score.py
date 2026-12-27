from score import found_by, share_shown, transcript

EXPECTED = {"from": 10, "to": 20, "shows": "Export failed", "region": [100, 100, 200, 200]}


def moment(at_ms, line="nothing", **images):
    return {"at_ms": at_ms, "line": line, **{kind: {"area": area} for kind, area in images.items()}}


def test_a_line_counts_only_inside_the_window_and_if_it_has_the_words():
    assert found_by(EXPECTED, [moment(12_000, "\"EXPORT FAILED\" appeared")]) == "line"
    assert found_by(EXPECTED, [moment(20_000, "\"Export failed\" appeared")]) is None
    assert found_by(EXPECTED, [moment(12_000)]) is None


def test_an_image_counts_if_it_holds_half_the_region():
    assert found_by(EXPECTED, [moment(12_000, look=[0, 0, 150, 200])]) == "look"
    assert found_by(EXPECTED, [moment(12_000, look=[0, 0, 140, 200])]) is None
    assert found_by(EXPECTED, [moment(12_000, screen=[0, 0, 500, 500])]) == "screen"


def test_regions_that_do_not_meet_share_nothing():
    assert share_shown([0, 0, 10, 10], [20, 20, 30, 30]) == 0


def test_transcript_times_follow_the_word_count():
    assert transcript([{"at": 61.5, "text": "one two"}], 0.5) == (
        "WEBVTT\n\n00:01:01.500 --> 00:01:02.500\none two\n"
    )
