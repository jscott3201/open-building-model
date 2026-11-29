//! Showing text from the repository in the gate's messages.

/// `text` with every character that could change how a message reads
/// escaped: a backslash, control characters such as a newline, and the
/// invisible formatting characters that reorder or hide text (bidirectional
/// controls, zero-width characters). A file name with a newline in it then
/// shows as `\n` and cannot pass for a line of the gate's own output.
pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || is_invisible(c) => {
                out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out
}

/// Whether `c` is an invisible formatting character.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn ordinary_text_is_unchanged() {
        assert_eq!(
            shown("spec/evidence/vectors/a b.json"),
            "spec/evidence/vectors/a b.json"
        );
        assert_eq!(shown("café `x` \"y\""), "café `x` \"y\"");
    }

    #[test]
    fn line_breaks_controls_and_invisible_characters_are_escaped() {
        assert_eq!(
            shown("a.json\ngate: all 12 step(s) passed"),
            "a.json\\ngate: all 12 step(s) passed"
        );
        assert_eq!(shown("a\rb\tc\\d"), "a\\rb\\tc\\\\d");
        assert_eq!(shown("x\u{1b}[31my"), "x\\u{1b}[31my");
        assert_eq!(shown("evil\u{202e}nosj.exe"), "evil\\u{202e}nosj.exe");
        assert_eq!(shown("a\u{200b}b"), "a\\u{200b}b");
    }
}
