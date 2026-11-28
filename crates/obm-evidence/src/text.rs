//! Text from the field (specification section 6.3): the forbidden
//! characters, the two forms, and the check that the raw form is only used
//! when the string form cannot carry the text.

/// Returns true for the characters no string in a record may hold:
/// U+0000 to U+0008, U+000B, U+000C, U+000E to U+001F, U+007F, U+0080 to
/// U+009F, and the Unicode noncharacters (U+FDD0 to U+FDEF, and the last
/// two code points of every plane), which I-JSON and so RFC 8785 exclude.
pub(crate) fn is_forbidden(c: char) -> bool {
    let code = u32::from(c);
    (code < 0x20 && !matches!(code, 0x09 | 0x0A | 0x0D))
        || (0x7F..=0x9F).contains(&code)
        || (0xFDD0..=0xFDEF).contains(&code)
        || code & 0xFFFE == 0xFFFE
}

/// Text as a source offered it.
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    /// The string form: Unicode text with no forbidden character.
    String(String),
    /// The raw form: the bytes exactly as offered, used only when the
    /// string form cannot carry them.
    Raw {
        /// The BACnet character set number, or `None` for a source with no
        /// character sets, whose bytes were meant as UTF-8.
        charset: Option<u8>,
        /// The bytes as offered.
        bytes: Vec<u8>,
        /// Preserved fields of a later minor version.
        extra: crate::model::Extra,
    },
}

impl Text {
    /// The length the bound applies to: bytes of UTF-8 for the string form,
    /// offered bytes for the raw form.
    pub fn len(&self) -> usize {
        match self {
            Text::String(text) => text.len(),
            Text::Raw { bytes, .. } => bytes.len(),
        }
    }

    /// True if the text is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Builds the text a writer must record for `bytes` offered in
    /// character set `charset`: the string form when it can carry them
    /// exactly, the raw form otherwise.
    ///
    /// ```
    /// use obm_evidence::Text;
    ///
    /// assert_eq!(Text::from_offered(Some(0), b"AHU-1"), Text::String("AHU-1".into()));
    /// assert!(matches!(Text::from_offered(Some(0), b"AHU\x1b[2J"), Text::Raw { .. }));
    /// ```
    pub fn from_offered(charset: Option<u8>, bytes: &[u8]) -> Text {
        match decode(charset, bytes) {
            Some(text) => Text::String(text),
            None => Text::Raw {
                charset,
                bytes: bytes.to_vec(),
                extra: Vec::new(),
            },
        }
    }
}

/// Decodes `bytes` under `charset` if the result is Unicode text with no
/// forbidden character, which is when the string form must be used.
pub(crate) fn decode(charset: Option<u8>, bytes: &[u8]) -> Option<String> {
    let text = match charset {
        None | Some(0) => std::str::from_utf8(bytes).ok()?.to_owned(),
        Some(3) => {
            let (units, rest) = bytes.as_chunks::<4>();
            if !rest.is_empty() {
                return None;
            }
            units
                .iter()
                .map(|unit| char::from_u32(u32::from_be_bytes(*unit)))
                .collect::<Option<String>>()?
        }
        Some(4) => {
            let (units, rest) = bytes.as_chunks::<2>();
            if !rest.is_empty() {
                return None;
            }
            units
                .iter()
                .map(|unit| char::from_u32(u32::from(u16::from_be_bytes(*unit))))
                .collect::<Option<String>>()?
        }
        Some(5) => bytes.iter().map(|byte| char::from(*byte)).collect(),
        Some(_) => return None,
    };
    if text.chars().any(is_forbidden) {
        return None;
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::{Text, decode, is_forbidden};

    #[test]
    fn the_forbidden_set_is_exact() {
        let forbidden: Vec<u32> = (0..0x110000u32)
            .filter_map(char::from_u32)
            .filter(|c| is_forbidden(*c))
            .map(u32::from)
            .collect();
        let mut expected: Vec<u32> = (0x00..=0x08).collect();
        expected.extend([0x0B, 0x0C]);
        expected.extend(0x0E..=0x1F);
        expected.extend(0x7F..=0x9F);
        expected.extend(0xFDD0..=0xFDEF);
        for plane in 0..=0x10u32 {
            expected.extend([plane << 16 | 0xFFFE, plane << 16 | 0xFFFF]);
        }
        expected.sort_unstable();
        assert_eq!(forbidden, expected);
    }

    #[test]
    fn decoding_follows_the_character_set() {
        assert_eq!(
            decode(Some(0), "Zone é".as_bytes()).as_deref(),
            Some("Zone é")
        );
        assert_eq!(decode(None, b"\xff"), None);
        assert_eq!(decode(Some(4), b"\x00A\x00\xe9").as_deref(), Some("Aé"));
        assert_eq!(decode(Some(4), b"\xd8\x00"), None);
        assert_eq!(
            decode(Some(3), b"\x00\x01\xf3\x00").as_deref(),
            Some("\u{1f300}")
        );
        assert_eq!(decode(Some(3), b"\x00\x11\x00\x00"), None);
        assert_eq!(decode(Some(5), b"Caf\xe9").as_deref(), Some("Café"));
        assert_eq!(decode(Some(5), b"\x85"), None);
        assert_eq!(decode(Some(1), b"A"), None);
        assert_eq!(
            decode(Some(0), b"a\tb\nc\rd").as_deref(),
            Some("a\tb\nc\rd")
        );
        assert_eq!(decode(Some(0), b"a\x00"), None);
    }

    #[test]
    fn length_is_counted_in_bytes() {
        assert_eq!(Text::String("é".into()).len(), 2);
        let raw = Text::Raw {
            charset: Some(1),
            bytes: vec![1, 2, 3],
            extra: Vec::new(),
        };
        assert_eq!(raw.len(), 3);
        assert!(!raw.is_empty());
    }
}
