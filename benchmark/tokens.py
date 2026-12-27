"""Estimate what a Claude model is charged for images and text."""

import math
from dataclasses import dataclass

PATCH = 28
# No offline Claude tokenizer exists. Three characters per token is a deliberately high guess for
# English Markdown on current models; replace it once it is calibrated against count_tokens.
CHARS_PER_TOKEN = 3.0


@dataclass(frozen=True)
class Tier:
    max_edge: int
    max_tokens: int


# https://platform.claude.com/docs/en/build-with-claude/vision (read 2026-12-27)
HIGH_RESOLUTION = Tier(2576, 4784)
STANDARD = Tier(1568, 1568)


def patches(width: int, height: int) -> int:
    return math.ceil(width / PATCH) * math.ceil(height / PATCH)


def image_tokens(width: int, height: int, tier: Tier = HIGH_RESOLUTION) -> int:
    """Patches after the largest aspect-preserving downscale that fits both of the tier's limits."""
    def scaled(long_edge: int) -> tuple[int, int]:
        ratio = long_edge / max(width, height)
        return max(1, round(width * ratio)), max(1, round(height * ratio))

    low, high = 1, min(max(width, height), tier.max_edge)
    if patches(*scaled(high)) <= tier.max_tokens:
        return patches(*scaled(high))
    while low < high:
        middle = (low + high + 1) // 2
        if patches(*scaled(middle)) <= tier.max_tokens:
            low = middle
        else:
            high = middle - 1
    return patches(*scaled(low))


def text_tokens(text: str) -> int:
    return math.ceil(len(text) / CHARS_PER_TOKEN)
