//! Bound the optional diagnostic suffix without changing PTY consumption.

const LABEL: &str = "; pending output: ";
const MARKER: &str = "...";
const LIMIT: usize = 1024;

/// Render a prefix of the captured bytes for either expectation failure.
pub(super) fn preview(bytes: &[u8]) -> String { bounded_preview(bytes, LIMIT) }

fn lossy_chars(bytes: &[u8]) -> impl Iterator<Item = char> {
    bytes.utf8_chunks().flat_map(|chunk| {
        let replacement = (!chunk.invalid().is_empty()).then_some(char::REPLACEMENT_CHARACTER);
        chunk.valid().chars().chain(replacement)
    })
}

fn bounded_preview(bytes: &[u8], limit: usize) -> String {
    if limit <= LABEL.len() || lossy_chars(bytes).all(char::is_whitespace) {
        return String::new();
    }
    let mut suffix = String::from(LABEL);
    let mut marked_end = LABEL.len();
    for scalar in lossy_chars(bytes) {
        let escaped = scalar.escape_default();
        if escaped.len() > limit - suffix.len() {
            if limit < LABEL.len() + MARKER.len() {
                return String::new();
            }
            suffix.truncate(marked_end);
            suffix.push_str(MARKER);
            break;
        }
        suffix.extend(escaped);
        if limit - suffix.len() >= MARKER.len() {
            marked_end = suffix.len();
        }
    }
    suffix
}

#[cfg(test)]
mod tests {
    //! Compare streaming admission with complete rendering on small inputs.

    use rstest::rstest;

    use super::*;

    fn reference(input: &[u8], limit: usize) -> String {
        let text = String::from_utf8_lossy(input);
        if text.trim().is_empty() {
            return String::new();
        }
        let full = format!("{LABEL}{}", text.escape_default());
        if full.len() <= limit {
            return full;
        }
        if limit < LABEL.len() + MARKER.len() {
            return String::new();
        }
        let mut prefix = text.into_owned();
        loop {
            let candidate = format!("{LABEL}{}{MARKER}", prefix.escape_default());
            if candidate.len() <= limit {
                return candidate;
            }
            if prefix.pop().is_none() {
                break String::new();
            }
        }
    }

    #[rstest]
    #[case(b"\n\t ")]
    #[case(b"a")]
    #[case(b"abc")]
    #[case(b"\x00\r\n\\\"'")]
    #[case("a🦊é".as_bytes())]
    #[case(b"a\xf0\x80\xffb")]
    fn whole_escapes_only(#[case] input: &[u8]) { check_limits(input); }

    fn check_limits(input: &[u8]) {
        for limit in 0..=64 {
            assert_eq!(
                bounded_preview(input, limit),
                reference(input, limit),
                "preview mismatch for {input:?} at {limit}"
            );
        }
    }

    #[test]
    fn short_generated_inputs_match_full_rendering() {
        for first in 0..=u8::MAX {
            for second in [b'a', b'\n', 0x80, 0xff] {
                check_limits(&[first, second]);
            }
        }
    }

    #[test]
    fn large_capture_is_truncated() {
        let suffix = preview(&vec![0xff; 1_000_000]);
        assert!(
            suffix.len() <= LIMIT && suffix.ends_with(MARKER),
            "expected a bounded marked suffix"
        );
    }
}
