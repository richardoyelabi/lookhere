//! Find card numbers, tokens and API keys. Patterns can miss some, so people still review.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static SECRETS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        (r"-----BEGIN [A-Z ]*PRIVATE KEY-----.*", "private key"),
        (r"\beyJ[\w-]{8,}\.[\w-]{8,}(?:\.[\w-]*)?", "token"),
        (r"\b(?:sk|pk|rk)[-_][\w-]{16,}", "API key"),
        (r"\b(?:gh[pousr]_|github_pat_|glpat-|xox[abeprs]-|npm_|hf_)[\w-]{10,}", "token"),
        (r"\b(?:AKIA|ASIA)[A-Z0-9]{12,}", "API key"),
        (r"\bAIza[\w-]{20,}", "API key"),
        (r"(?i)\bbearer\s+([\w.~+/=-]{12,})", "token"),
        (
            r#"(?i)(?:password|passwd|pwd)["']?\s*[:=]\s*["']?([^\s"',;]{6,})"#,
            "password",
        ),
        (
            // A digit tells a key from a word, as in "API key: missing".
            r#"(?i)(?:api[ _-]?key|secret|token)["']?\s*[:=]\s*["']?([^\s"',;\d]*\d[^\s"',;]{5,}|[^\s"',;\d]{5,}\d[^\s"',;]*)"#,
            "secret",
        ),
    ]
    .map(|(pattern, label)| (Regex::new(pattern).expect("valid pattern"), label))
    .into()
});

// Issuer prefixes and 4-digit grouping are accepted without a valid check digit, because one
// misread digit would otherwise leave a real card number showing.
static CARD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d(?:[ -]?\d){12,18}\b").expect("valid pattern"));
static GROUPED_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[2-6]\d{3}([ -])\d{4}[ -]\d{4}[ -]\d{4}|3\d{3}[ -]\d{6}[ -]\d{5})$")
        .expect("valid pattern")
});

#[derive(Clone, Debug, PartialEq)]
pub struct Secret {
    pub range: Range<usize>,
    pub label: &'static str,
}

fn passes_luhn(digits: &str) -> bool {
    let sum: u32 = digits
        .bytes()
        .filter(u8::is_ascii_digit)
        .rev()
        .enumerate()
        .map(|(index, byte)| {
            let digit = u32::from(byte - b'0') * if index % 2 == 1 { 2 } else { 1 };
            if digit > 9 { digit - 9 } else { digit }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Byte ranges to hide, in order and not overlapping.
pub fn find(text: &str) -> Vec<Secret> {
    let mut found: Vec<Secret> = SECRETS
        .iter()
        .flat_map(|(pattern, label)| {
            pattern.captures_iter(text).map(|captures| {
                let hit = captures.get(1).or(captures.get(0)).expect("group 0 always exists");
                Secret { range: hit.range(), label }
            })
        })
        .collect();
    found.extend(
        CARD.find_iter(text)
            .filter(|hit| passes_luhn(hit.as_str()) || GROUPED_CARD.is_match(hit.as_str()))
            .map(|hit| Secret { range: hit.range(), label: "card number" }),
    );
    found.sort_by_key(|secret| (secret.range.start, usize::MAX - secret.range.end));
    let mut end = 0;
    found.retain_mut(|secret| {
        if secret.range.end <= end {
            return false;
        }
        secret.range.start = secret.range.start.max(end);
        end = secret.range.end;
        true
    });
    found
}

pub fn text(text: &str) -> String {
    let mut out = String::new();
    let mut from = 0;
    for secret in find(text) {
        out.push_str(&text[from..secret.range.start]);
        out.push_str(&format!("[{} hidden]", secret.label));
        from = secret.range.end;
    }
    out + &text[from..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_common_secrets() {
        // Joined at run time so secret scanners do not flag this file.
        let cases = [
            (["key sk-", "ant-api03-abcdefghijklmnop end"].concat(), "key [API key hidden] end"),
            (["ghp_", "abcdefghijklmnopqrstuvwxyz0123456789"].concat(), "[token hidden]"),
            (["AKIA", "IOSFODNN7EXAMPLE"].concat(), "[API key hidden]"),
            (["eyJhbGciOiJI", ".eyJzdWIiOiIx", ".abc"].concat(), "[token hidden]"),
            (
                "Authorization: Bearer abcdef0123456789".into(),
                "Authorization: Bearer [token hidden]",
            ),
            ("password = hunter2222".into(), "password = [password hidden]"),
            ("client_secret=abcdefgh12".into(), "client_secret=[secret hidden]"),
            ("Card 4242 4242 4242 4242 ok".into(), "Card [card number hidden] ok"),
            ("4242 4242 4242 4243".into(), "[card number hidden]"),
            ("4012888888881881".into(), "[card number hidden]"),
        ];
        for (input, expected) in cases {
            assert_eq!(text(&input), expected);
        }
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        for ordinary in [
            "Order #4821, total $426.50",
            "Call +44 20 7946 0958 on 27 Nov 2026",
            "Reset your password: use the link",
            "Tracking 1234567890123",
            "API key: missing, token: expired",
            "task-force and sk-ating",
        ] {
            assert_eq!(text(ordinary), ordinary);
        }
    }
}
