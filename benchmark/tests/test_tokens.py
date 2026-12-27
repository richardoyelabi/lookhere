import pytest

from tokens import STANDARD, image_tokens, text_tokens


# Sizes and costs from the table in Claude's vision docs.
@pytest.mark.parametrize("width, height, standard, high", [
    (200, 200, 64, 64),
    (1000, 1000, 1296, 1296),
    (1092, 1092, 1521, 1521),
    (1920, 1080, 1560, 2691),
    (2000, 1500, 1564, 3888),
])
def test_image_tokens_match_the_documented_examples(width, height, standard, high):
    assert image_tokens(width, height, STANDARD) == standard
    assert image_tokens(width, height) == high


def test_prototype_frame():
    assert image_tokens(1600, 1000) == 2088


def test_text_tokens_round_up():
    assert text_tokens("") == 0
    assert text_tokens("four") == 2
