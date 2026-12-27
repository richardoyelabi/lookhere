//! Estimate what Claude's high-resolution tier charges. Mirrors `benchmark/tokens.py`.

const PATCH: u32 = 28;
const MAX_EDGE: u32 = 2576;
const MAX_TOKENS: u32 = 4784;
const CHARS_PER_TOKEN: usize = 3;

fn patches(width: u32, height: u32) -> u32 {
    width.div_ceil(PATCH) * height.div_ceil(PATCH)
}

/// Lookhere never writes images large enough to be shrunk, so the limits are only a cap.
pub fn image(width: u32, height: u32) -> u32 {
    debug_assert!(width.max(height) <= MAX_EDGE);
    patches(width, height).min(MAX_TOKENS)
}

pub fn text(text: &str) -> u32 {
    text.chars().count().div_ceil(CHARS_PER_TOKEN) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_examples_in_the_vision_docs() {
        assert_eq!(image(200, 200), 64);
        assert_eq!(image(1000, 1000), 1296);
        assert_eq!(image(1920, 1080), 2691);
    }

    #[test]
    fn text_rounds_up_and_counts_characters_not_bytes() {
        assert_eq!(text(""), 0);
        assert_eq!(text("four"), 2);
        assert_eq!(text("€€€"), 1);
    }
}
