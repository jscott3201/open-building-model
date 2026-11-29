//! The validation rules of the specification, and the error a reader
//! reports when a record breaks one.

use std::fmt;

/// One numbered validation rule of the specification (section 12).
///
/// The number and the name are part of the contract: test vectors name the
/// rule they break by number, and validators report both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Rule {
    /// 1: the record is longer than the size limit.
    TooLarge,
    /// 2: the bytes are not UTF-8, or begin with a byte order mark.
    InvalidUtf8,
    /// 3: the bytes are not exactly one JSON object.
    Syntax,
    /// 4: whitespace outside a string.
    Whitespace,
    /// 5: an object has two members with the same key.
    DuplicateKey,
    /// 6: members of an object are not in ascending key order.
    KeyOrder,
    /// 7: a string uses an escape that is not canonical.
    Escape,
    /// 8: a finite number is not in the canonical number form.
    NumberForm,
    /// 9: a number is too large in magnitude for a finite binary64.
    NonFinite,
    /// 10: a string holds a forbidden character, or a control character
    /// written raw.
    ForbiddenCharacter,
    /// 11: a nesting, member, item or string length limit is exceeded.
    Limits,
    /// 12: a key does not match the key pattern.
    KeyName,
    /// 13: `format` is missing or malformed.
    Format,
    /// 14: the major version is not supported.
    UnsupportedVersion,
    /// 15: a required field is missing.
    MissingField,
    /// 16: a field holds the wrong JSON type.
    WrongType,
    /// 17: a field this version does not define.
    UnknownField,
    /// 18: a value outside its set.
    UnknownValue,
    /// 19: `point_id` is not `pt_` and a lower-case ULID.
    PointId,
    /// 20: a timestamp is malformed or names a time that does not exist.
    Timestamp,
    /// 21: an integer is not whole or out of its range.
    OutOfRange,
    /// 22: a text is over its bound.
    TextTooLong,
    /// 23: a raw-form text is malformed or not needed.
    RawText,
    /// 24: a hex or identifier field has the wrong characters or length.
    Identifier,
    /// 25: a reading's members do not match its status or reason.
    ReadingShape,
    /// 26: two times of one sampling window are out of order.
    TimeOrder,
    /// 27: a Modbus source breaks the layout rules.
    ModbusLayout,
    /// 28: a statistic is out of range or present against its condition.
    Stats,
    /// 29: a histogram breaks its rules.
    Histogram,
    /// 30: an object that must say something is empty.
    EmptyObject,
}

impl Rule {
    /// Every rule, in order of number.
    pub const ALL: &'static [Rule] = &[
        Rule::TooLarge,
        Rule::InvalidUtf8,
        Rule::Syntax,
        Rule::Whitespace,
        Rule::DuplicateKey,
        Rule::KeyOrder,
        Rule::Escape,
        Rule::NumberForm,
        Rule::NonFinite,
        Rule::ForbiddenCharacter,
        Rule::Limits,
        Rule::KeyName,
        Rule::Format,
        Rule::UnsupportedVersion,
        Rule::MissingField,
        Rule::WrongType,
        Rule::UnknownField,
        Rule::UnknownValue,
        Rule::PointId,
        Rule::Timestamp,
        Rule::OutOfRange,
        Rule::TextTooLong,
        Rule::RawText,
        Rule::Identifier,
        Rule::ReadingShape,
        Rule::TimeOrder,
        Rule::ModbusLayout,
        Rule::Stats,
        Rule::Histogram,
        Rule::EmptyObject,
    ];

    /// The rule's number in the specification.
    pub fn number(self) -> u8 {
        let index = Rule::ALL.iter().position(|rule| *rule == self).unwrap_or(0);
        u8::try_from(index + 1).unwrap_or(0)
    }

    /// The rule's name in the specification, such as `key_order`.
    pub fn name(self) -> &'static str {
        match self {
            Rule::TooLarge => "too_large",
            Rule::InvalidUtf8 => "invalid_utf8",
            Rule::Syntax => "syntax",
            Rule::Whitespace => "whitespace",
            Rule::DuplicateKey => "duplicate_key",
            Rule::KeyOrder => "key_order",
            Rule::Escape => "escape",
            Rule::NumberForm => "number_form",
            Rule::NonFinite => "non_finite",
            Rule::ForbiddenCharacter => "forbidden_character",
            Rule::Limits => "limits",
            Rule::KeyName => "key_name",
            Rule::Format => "format",
            Rule::UnsupportedVersion => "unsupported_version",
            Rule::MissingField => "missing_field",
            Rule::WrongType => "wrong_type",
            Rule::UnknownField => "unknown_field",
            Rule::UnknownValue => "unknown_value",
            Rule::PointId => "point_id",
            Rule::Timestamp => "timestamp",
            Rule::OutOfRange => "out_of_range",
            Rule::TextTooLong => "text_too_long",
            Rule::RawText => "raw_text",
            Rule::Identifier => "identifier",
            Rule::ReadingShape => "reading_shape",
            Rule::TimeOrder => "time_order",
            Rule::ModbusLayout => "modbus_layout",
            Rule::Stats => "stats",
            Rule::Histogram => "histogram",
            Rule::EmptyObject => "empty_object",
        }
    }

    /// The rule with this number, if there is one.
    pub fn from_number(number: u8) -> Option<Rule> {
        let index = usize::from(number).checked_sub(1)?;
        Rule::ALL.get(index).copied()
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rule {} ({})", self.number(), self.name())
    }
}

/// Why a record was rejected, or could not be written: the rule it breaks,
/// where, and a short explanation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    rule: Option<Rule>,
    location: String,
    detail: String,
}

impl Error {
    /// Creates an error for `rule` at `location`.
    pub(crate) fn new(rule: Rule, location: impl Into<String>, detail: impl Into<String>) -> Self {
        Error {
            rule: Some(rule),
            location: location.into(),
            detail: detail.into(),
        }
    }

    /// Creates an error that is not a broken rule: a refusal to write.
    pub(crate) fn refusal(location: impl Into<String>, detail: impl Into<String>) -> Self {
        Error {
            rule: None,
            location: location.into(),
            detail: detail.into(),
        }
    }

    /// True when the error is a refusal to write rather than a broken rule.
    pub fn is_refusal(&self) -> bool {
        self.rule.is_none()
    }

    /// The rule the record breaks. `None` when the error is not about the
    /// record's validity but a refusal to write it, as for a record of a
    /// later minor version that was changed after it was read.
    pub fn rule(&self) -> Option<Rule> {
        self.rule
    }

    /// Where: a byte offset for encoding rules, a field path such as
    /// `source.mac` for the others.
    pub fn location(&self) -> &str {
        &self.location
    }

    /// A short explanation. It never quotes text from the record.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.rule {
            Some(rule) => write!(f, "{rule} at {}: {}", self.location, self.detail),
            None => write!(f, "refused at {}: {}", self.location, self.detail),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::Rule;

    #[test]
    fn numbers_and_names_are_stable() {
        assert_eq!(Rule::TooLarge.number(), 1);
        assert_eq!(Rule::EmptyObject.number(), 30);
        for (index, rule) in Rule::ALL.iter().enumerate() {
            assert_eq!(usize::from(rule.number()), index + 1);
            assert_eq!(Rule::from_number(rule.number()), Some(*rule));
        }
        assert_eq!(Rule::from_number(0), None);
        assert_eq!(Rule::from_number(31), None);
        assert_eq!(Rule::KeyOrder.to_string(), "rule 6 (key_order)");
    }
}
