//! Fixed text forms: the format version, point ids, timestamps, hex and
//! identifiers.

use std::fmt;

use crate::error::{Error, Rule};

/// The prefix of every `format` value.
const FORMAT_PREFIX: &str = "obm-evidence/";
/// The prefix of every point id.
const POINT_ID_PREFIX: &str = "pt_";
/// The Crockford base-32 alphabet, in lower case: no `i`, `l`, `o` or `u`.
const ULID_ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// The format version a record declares, `obm-evidence/MAJOR.MINOR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Format {
    /// The major version. A reader accepts only majors it implements.
    pub major: u16,
    /// The minor version.
    pub minor: u16,
}

impl Format {
    /// The version this crate implements, 1.0.
    pub const CURRENT: Format = Format { major: 1, minor: 0 };

    /// Reads a `format` value. Fails with rule 13 if it is malformed.
    pub fn parse(text: &str) -> Result<Format, Error> {
        let malformed = || {
            Error::new(
                Rule::Format,
                "format",
                "not of the form obm-evidence/MAJOR.MINOR",
            )
        };
        let version = text.strip_prefix(FORMAT_PREFIX).ok_or_else(malformed)?;
        let (major, minor) = version.split_once('.').ok_or_else(malformed)?;
        Ok(Format {
            major: version_number(major).ok_or_else(malformed)?,
            minor: version_number(minor).ok_or_else(malformed)?,
        })
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{FORMAT_PREFIX}{}.{}", self.major, self.minor)
    }
}

/// Reads `0` or a one to three digit decimal with no leading zero.
fn version_number(text: &str) -> Option<u16> {
    let bytes = text.as_bytes();
    let well_formed = !bytes.is_empty()
        && bytes.len() <= 3
        && bytes.iter().all(u8::is_ascii_digit)
        && (bytes[0] != b'0' || bytes.len() == 1);
    if well_formed { text.parse().ok() } else { None }
}

/// A point id: `pt_` and a ULID in lower-case Crockford base 32, 29
/// characters in all (specification section 3). It is compared as bytes
/// and never parsed: this crate only checks its form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PointId(String);

impl PointId {
    /// Checks `text` and wraps it. Fails with rule 19 unless it is `pt_`
    /// followed by 26 characters of lower-case Crockford base 32 (no `i`,
    /// `l`, `o` or `u`), the first of them `0` to `7`.
    ///
    /// ```
    /// use obm_evidence::PointId;
    ///
    /// assert!(PointId::new("pt_01jd3x4q8v2n6m5r7t9w0y1z2a").is_ok());
    /// assert!(PointId::new("pt_01JD3X4Q8V2N6M5R7T9W0Y1Z2A").is_err());
    /// assert!(PointId::new("01jd3x4q8v2n6m5r7t9w0y1z2a").is_err());
    /// ```
    pub fn new(text: &str) -> Result<PointId, Error> {
        let valid = text.strip_prefix(POINT_ID_PREFIX).is_some_and(|body| {
            let bytes = body.as_bytes();
            bytes.len() == 26
                && matches!(bytes[0], b'0'..=b'7')
                && bytes.iter().all(|byte| ULID_ALPHABET.contains(byte))
        });
        if valid {
            Ok(PointId(text.to_owned()))
        } else {
            Err(Error::new(
                Rule::PointId,
                "point_id",
                "not a point id: pt_ and 26 lower-case Crockford base-32 characters, first 0 to 7",
            ))
        }
    }

    /// The point id of a 128-bit ULID, for a writer that mints one: `pt_`
    /// and the value in lower-case Crockford base 32, most significant
    /// bits first.
    ///
    /// ```
    /// use obm_evidence::PointId;
    ///
    /// assert_eq!(PointId::from_ulid(0).as_str(), "pt_00000000000000000000000000");
    /// assert_eq!(PointId::from_ulid(u128::MAX).as_str(), "pt_7zzzzzzzzzzzzzzzzzzzzzzzzz");
    /// ```
    pub fn from_ulid(value: u128) -> PointId {
        let mut text = String::with_capacity(29);
        text.push_str(POINT_ID_PREFIX);
        for index in (0..26u32).rev() {
            let digit = (value >> (5 * index)) & 31;
            text.push(char::from(
                ULID_ALPHABET[usize::try_from(digit).unwrap_or(0)],
            ));
        }
        PointId(text)
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A UTC timestamp in the fixed form `YYYY-MM-DDTHH:MM:SS.sssZ`.
///
/// Timestamps order as their text does, which is the order of the clock
/// readings. A clock can be wrong, so it need not be the order in time.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(String);

impl Timestamp {
    /// Checks `text` and wraps it. Fails with rule 20 if the form is wrong
    /// or the date or time does not exist.
    ///
    /// ```
    /// use obm_evidence::Timestamp;
    ///
    /// assert!(Timestamp::new("2028-02-29T23:59:59.999Z").is_ok());
    /// assert!(Timestamp::new("2026-02-29T00:00:00.000Z").is_err());
    /// assert!(Timestamp::new("2026-11-02T09:15:00Z").is_err());
    /// ```
    pub fn new(text: &str) -> Result<Timestamp, Error> {
        Timestamp::at(text, "timestamp")
    }

    pub(crate) fn at(text: &str, path: &str) -> Result<Timestamp, Error> {
        if valid_timestamp(text.as_bytes()) {
            Ok(Timestamp(text.to_owned()))
        } else {
            Err(Error::new(
                Rule::Timestamp,
                path,
                "not a UTC time of the form YYYY-MM-DDTHH:MM:SS.sssZ that exists",
            ))
        }
    }

    /// The timestamp as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_timestamp(b: &[u8]) -> bool {
    const SHAPE: &[u8; 24] = b"dddd-dd-ddTdd:dd:dd.dddZ";
    if b.len() != SHAPE.len() {
        return false;
    }
    let shape_ok = SHAPE.iter().zip(b).all(|(want, got)| match want {
        b'd' => got.is_ascii_digit(),
        other => other == got,
    });
    if !shape_ok {
        return false;
    }
    let num = |from: usize, to: usize| {
        b[from..to]
            .iter()
            .fold(0u32, |acc, digit| acc * 10 + u32::from(digit - b'0'))
    };
    let (year, month, day) = (num(0, 4), num(5, 7), num(8, 10));
    let (hour, minute, second) = (num(11, 13), num(14, 16), num(17, 19));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1970..=9999).contains(&year)
        && (1..=days_in_month).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 59
}

/// Reads lower-case hex into bytes, or `None` if it is not an even number
/// of characters from `0-9a-f`.
pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    pairs
        .iter()
        .map(|[high, low]| Some(nibble(*high)? << 4 | nibble(*low)?))
        .collect()
}

/// Writes bytes as lower-case hex.
pub(crate) fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

/// Returns true if `text` is an identifier: 1 to `max` ASCII characters
/// from `!` to `~`.
pub(crate) fn is_identifier(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

/// Returns true if `text` may be a value of an open set added in a later
/// minor version: `[a-z][a-z0-9_]{0,31}`.
pub(crate) fn is_set_value(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_')
}

/// Returns true if `kind` is an extension source kind: `x-` followed by 1
/// to 30 characters from `a-z0-9_-`, the first a letter or digit.
pub(crate) fn is_extension_kind(kind: &str) -> bool {
    let Some(rest) = kind.strip_prefix("x-") else {
        return false;
    };
    let bytes = rest.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 30
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::{Format, PointId, Timestamp, from_hex, is_extension_kind, to_hex};

    #[test]
    fn format_versions_are_strict() {
        assert_eq!(
            Format::parse("obm-evidence/1.0").ok(),
            Some(Format::CURRENT)
        );
        assert_eq!(
            Format::parse("obm-evidence/12.345").ok(),
            Some(Format {
                major: 12,
                minor: 345
            })
        );
        for bad in [
            "obm-evidence/1",
            "obm-evidence/01.0",
            "obm-evidence/1.00",
            "obm-evidence/1.0.0",
            "obm-evidence/1000.0",
            "OBM-evidence/1.0",
            "obm-evidence/1.-1",
            "obm-evidence/ 1.0",
        ] {
            assert!(Format::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(Format::CURRENT.to_string(), "obm-evidence/1.0");
    }

    #[test]
    fn point_ids_are_prefixed_lower_case_ulids() {
        assert!(PointId::new("pt_7zzzzzzzzzzzzzzzzzzzzzzzzz").is_ok());
        for bad in [
            "pt_8zzzzzzzzzzzzzzzzzzzzzzzzz",
            "pt_01jd3x4q8v2n6m5r7t9w0y1z2",
            "pt_01jd3x4q8v2n6m5r7t9w0y1z2ab",
            "pt_01jd3x4q8v2n6m5r7t9w0y1z2i",
            "pt_01jd3x4q8v2n6m5r7t9w0y1z2l",
            "pt_01jd3x4q8v2n6m5r7t9w0y1z2o",
            "pt_01jd3x4q8v2n6m5r7t9w0y1z2u",
            "pt_01JD3X4Q8V2N6M5R7T9W0Y1Z2A",
            "PT_01jd3x4q8v2n6m5r7t9w0y1z2a",
            "pi_01jd3x4q8v2n6m5r7t9w0y1z2a",
            "01jd3x4q8v2n6m5r7t9w0y1z2a",
            "01JD3X4Q8V2N6M5R7T9W0Y1Z2A",
            "pt_",
            "",
        ] {
            assert!(PointId::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_minted_point_id_reads_back() {
        for value in [
            0u128,
            1,
            31,
            32,
            1 << 125,
            u128::MAX,
            0x0191_2345_6789_abcd_ef01_2345_6789_abcd,
        ] {
            let id = PointId::from_ulid(value);
            assert_eq!(id.as_str().len(), 29);
            assert_eq!(PointId::new(id.as_str()).ok(), Some(id.clone()));
        }
        assert_eq!(
            PointId::from_ulid(1 << 127).as_str(),
            "pt_40000000000000000000000000"
        );
        assert_eq!(
            PointId::from_ulid(32).as_str(),
            "pt_00000000000000000000000010"
        );
    }

    #[test]
    fn timestamps_must_exist() {
        for good in [
            "1970-01-01T00:00:00.000Z",
            "2000-02-29T12:00:00.000Z",
            "9999-12-31T23:59:59.999Z",
        ] {
            assert!(Timestamp::new(good).is_ok(), "{good}");
        }
        for bad in [
            "1969-12-31T23:59:59.999Z",
            "1900-02-29T00:00:00.000Z",
            "2026-04-31T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "2026-11-02T24:00:00.000Z",
            "2026-11-02T23:60:00.000Z",
            "2026-11-02T23:59:60.000Z",
            "2026-11-02t09:15:00.000Z",
            "2026-11-02T09:15:00.000+00:00",
            "2026-11-02T09:15:00.00Z",
        ] {
            assert!(Timestamp::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hex_and_kinds() {
        assert_eq!(from_hex("00ff7a"), Some(vec![0, 255, 0x7a]));
        assert_eq!(from_hex("0F"), None);
        assert_eq!(from_hex("0"), None);
        assert_eq!(to_hex(&[0, 255, 0x7a]), "00ff7a");
        assert!(is_extension_kind("x-cloud-feed"));
        assert!(!is_extension_kind("x-"));
        assert!(!is_extension_kind("x--a"));
        assert!(!is_extension_kind("x-Feed"));
    }
}
