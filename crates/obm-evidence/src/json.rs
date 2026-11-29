//! The canonical JSON layer (specification sections 10.1 to 10.3): a strict
//! parser that accepts only canonical bytes, and the writer that produces
//! them.

use crate::error::{Error, Rule};
use crate::number;
use crate::text::is_forbidden;

/// The largest record, in bytes: 240 KiB (specification section 10.1).
///
/// The largest record of format 1.0 with a BACnet or Modbus source is
/// 184844 bytes, so the limit cuts off no such record. Only an extension source, or the
/// preserved fields of a later minor version, can reach it.
pub const MAX_RECORD_BYTES: usize = 245_760;
/// The deepest nesting of objects and arrays; the record object is level 1.
pub const MAX_DEPTH: usize = 8;
/// The most members an object may have.
pub const MAX_MEMBERS: usize = 64;
/// The most items an array may have.
pub const MAX_ITEMS: usize = 256;
/// The longest string value, in bytes of UTF-8.
pub const MAX_STRING_BYTES: usize = 8192;
/// The longest key, in bytes.
pub const MAX_KEY_BYTES: usize = 64;

/// A JSON value as it appears in a record. Objects keep their members in
/// the order they were read, which for a parsed record is sorted order.
///
/// Fields the reader does not know are kept as values of this type so that
/// they can be written back unchanged.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A finite number.
    Number(f64),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object, as its members.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// The JSON type of this value, for error messages.
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "a boolean",
            Value::Number(_) => "a number",
            Value::String(_) => "a string",
            Value::Array(_) => "an array",
            Value::Object(_) => "an object",
        }
    }
}

/// Returns true if `key` matches `[a-z][a-z0-9_]{0,63}`.
pub(crate) fn is_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= MAX_KEY_BYTES
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_')
}

/// Parses canonical bytes into the members of the top-level object.
pub(crate) fn parse(bytes: &[u8]) -> Result<Vec<(String, Value)>, Error> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(Error::new(
            Rule::TooLarge,
            "record",
            format!("{} bytes, the limit is {MAX_RECORD_BYTES}", bytes.len()),
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|error| {
        Error::new(
            Rule::InvalidUtf8,
            format!("byte {}", error.valid_up_to()),
            "not valid UTF-8",
        )
    })?;
    if text.starts_with('\u{feff}') {
        return Err(Error::new(
            Rule::InvalidUtf8,
            "byte 0",
            "begins with a byte order mark",
        ));
    }
    let mut parser = Parser {
        text,
        bytes: text.as_bytes(),
        pos: 0,
    };
    parser.no_whitespace()?;
    if parser.peek() != Some(b'{') {
        return Err(parser.error(Rule::Syntax, "a record is one JSON object"));
    }
    let Value::Object(members) = parser.value(1)? else {
        return Err(parser.error(Rule::Syntax, "a record is one JSON object"));
    };
    parser.no_whitespace()?;
    if parser.pos != parser.bytes.len() {
        return Err(parser.error(Rule::Syntax, "data after the record"));
    }
    Ok(members)
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn error(&self, rule: Rule, detail: &str) -> Error {
        Error::new(rule, format!("byte {}", self.pos), detail)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// Fails with rule 4 if whitespace stands at the current position.
    fn no_whitespace(&self) -> Result<(), Error> {
        if matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            return Err(self.error(Rule::Whitespace, "whitespace outside a string"));
        }
        Ok(())
    }

    fn expect(&mut self, byte: u8, detail: &str) -> Result<(), Error> {
        self.no_whitespace()?;
        if self.peek() != Some(byte) {
            return Err(self.error(Rule::Syntax, detail));
        }
        self.pos += 1;
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        self.no_whitespace()?;
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Value::String),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'n') => self.literal("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            None => Err(self.error(Rule::Syntax, "the record ends early")),
            Some(_) => Err(self.error(Rule::Syntax, "not a JSON value")),
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, Error> {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(self.error(Rule::Syntax, "not a JSON value"))
        }
    }

    fn enter(&self, depth: usize) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(self.error(Rule::Limits, "nested more than 8 levels"));
        }
        Ok(())
    }

    fn object(&mut self, depth: usize) -> Result<Value, Error> {
        self.enter(depth)?;
        self.pos += 1;
        let mut members: Vec<(String, Value)> = Vec::new();
        self.no_whitespace()?;
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.no_whitespace()?;
            if self.peek() != Some(b'"') {
                return Err(self.error(Rule::Syntax, "expected a key"));
            }
            // At one key, in the specification's order: the key's own
            // string, its name (12), a repeat (5), its order (6), then the
            // member limit (11).
            let start = self.pos;
            let key = self.string()?;
            if !is_key(&key) {
                return Err(Error::new(
                    Rule::KeyName,
                    format!("byte {start}"),
                    "a key must match [a-z][a-z0-9_]{0,63}",
                ));
            }
            if members.iter().any(|(seen, _)| *seen == key) {
                return Err(Error::new(
                    Rule::DuplicateKey,
                    format!("byte {start}"),
                    "a key appears twice in one object",
                ));
            }
            if let Some((previous, _)) = members.last()
                && previous.as_bytes() > key.as_bytes()
            {
                return Err(Error::new(
                    Rule::KeyOrder,
                    format!("byte {start}"),
                    "keys are not in ascending order",
                ));
            }
            if members.len() == MAX_MEMBERS {
                return Err(self.error(Rule::Limits, "an object has more than 64 members"));
            }
            self.expect(b':', "expected `:` after a key")?;
            let value = self.value(depth + 1)?;
            members.push((key, value));
            self.no_whitespace()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(members));
                }
                _ => return Err(self.error(Rule::Syntax, "expected `,` or `}`")),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, Error> {
        self.enter(depth)?;
        self.pos += 1;
        let mut items = Vec::new();
        self.no_whitespace()?;
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            if items.len() == MAX_ITEMS {
                return Err(self.error(Rule::Limits, "an array has more than 256 items"));
            }
            items.push(self.value(depth + 1)?);
            self.no_whitespace()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.error(Rule::Syntax, "expected `,` or `]`")),
            }
        }
    }

    fn string(&mut self) -> Result<String, Error> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.text[self.pos..].chars().next() else {
                return Err(self.error(Rule::Syntax, "unterminated string"));
            };
            match c {
                '"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                '\\' => out.push(self.escape()?),
                c if u32::from(c) < 0x20 || is_forbidden(c) => {
                    return Err(self.error(
                        Rule::ForbiddenCharacter,
                        "a string holds a forbidden or raw control character",
                    ));
                }
                c => {
                    out.push(c);
                    self.pos += c.len_utf8();
                }
            }
            if out.len() > MAX_STRING_BYTES {
                return Err(self.error(Rule::Limits, "a string is longer than 8192 bytes"));
            }
        }
    }

    fn escape(&mut self) -> Result<char, Error> {
        let at = self.pos;
        let escape_error = |rule, detail| Err(Error::new(rule, format!("byte {at}"), detail));
        let decoded = match self.bytes.get(at + 1) {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b't') => '\t',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b'/' | b'b' | b'f') => {
                return escape_error(Rule::Escape, "only \\\" \\\\ \\t \\n \\r are canonical");
            }
            Some(b'u') => {
                let hex = self.bytes.get(at + 2..at + 6).unwrap_or_default();
                if hex.len() == 4 && hex.iter().all(u8::is_ascii_hexdigit) {
                    return escape_error(Rule::Escape, "\\u escapes are not canonical");
                }
                return escape_error(Rule::Syntax, "a \\u escape needs four hex digits");
            }
            _ => return escape_error(Rule::Syntax, "not a JSON escape"),
        };
        self.pos += 2;
        Ok(decoded)
    }

    fn number(&mut self) -> Result<Value, Error> {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        ) {
            self.pos += 1;
        }
        let text = &self.text[start..self.pos];
        let error = |rule, detail| Err(Error::new(rule, format!("byte {start}"), detail));
        if !number::is_json_number(text.as_bytes()) {
            return error(Rule::Syntax, "not a JSON number");
        }
        let Ok(value) = text.parse::<f64>() else {
            return error(Rule::Syntax, "not a JSON number");
        };
        if !value.is_finite() {
            return error(Rule::NonFinite, "too large for a finite binary64");
        }
        if number::format(value).as_deref() != Some(text) {
            return error(Rule::NumberForm, "not in the canonical number form");
        }
        Ok(Value::Number(value))
    }
}

/// Writes `value` in canonical form, sorting object members by key.
///
/// It writes what it is given: a value that breaks a rule, such as a
/// forbidden character or a duplicate key, is written as it is, and the
/// check that follows every write rejects it. Only a number that cannot be
/// written at all is an error here.
pub(crate) fn write(value: &Value, out: &mut Vec<u8>) -> Result<(), Error> {
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Number(number) => {
            let Some(text) = number::format(*number) else {
                return Err(Error::new(
                    Rule::NonFinite,
                    "value",
                    "a number is not finite",
                ));
            };
            out.extend_from_slice(text.as_bytes());
        }
        Value::String(text) => write_string(text, out),
        Value::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write(item, out)?;
            }
            out.push(b']');
        }
        Value::Object(members) => {
            let mut sorted: Vec<&(String, Value)> = members.iter().collect();
            sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push(b'{');
            for (index, (key, item)) in sorted.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_string(key, out);
                out.push(b':');
                write(item, out)?;
            }
            out.push(b'}');
        }
    }
    Ok(())
}

fn write_string(text: &str, out: &mut Vec<u8>) {
    out.push(b'"');
    for c in text.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\t' => out.extend_from_slice(b"\\t"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out.push(b'"');
}

#[cfg(test)]
mod tests {
    use super::{Value, parse, write};
    use crate::error::Rule;

    fn rule_of(text: &str) -> Option<Rule> {
        parse(text.as_bytes()).err().and_then(|error| error.rule())
    }

    #[test]
    fn canonical_text_round_trips() {
        let text = r#"{"a":[1,-2.5,"x\"\\\t\n\r",true,false,null,{}],"b":{"c":"é"}}"#;
        let members = parse(text.as_bytes()).expect("canonical");
        let mut out = Vec::new();
        write(&Value::Object(members), &mut out).expect("writes");
        assert_eq!(out, text.as_bytes());
    }

    #[test]
    fn each_departure_from_canonical_form_has_its_rule() {
        for (text, rule) in [
            ("", Rule::Syntax),
            ("[]", Rule::Syntax),
            ("{}x", Rule::Syntax),
            ("{} ", Rule::Whitespace),
            (r#"{"a": 1}"#, Rule::Whitespace),
            (r#"{"a":1,"a":2}"#, Rule::DuplicateKey),
            (r#"{"b":1,"a":2}"#, Rule::KeyOrder),
            (r#"{"a":"\/"}"#, Rule::Escape),
            (r#"{"a":"\u00"}"#, Rule::Syntax),
            (r#"{"a":1.0}"#, Rule::NumberForm),
            (r#"{"a":-0}"#, Rule::NumberForm),
            (r#"{"a":1e400}"#, Rule::NonFinite),
            (r#"{"a":01}"#, Rule::Syntax),
            (r#"{"a":NaN}"#, Rule::Syntax),
            ("{\"a\":\"\u{1b}\"}", Rule::ForbiddenCharacter),
            ("{\"a\":\"\t\"}", Rule::ForbiddenCharacter),
            ("{\"a\":\"\u{85}\"}", Rule::ForbiddenCharacter),
            (r#"{"A":1}"#, Rule::KeyName),
            // A key that breaks its name and its order: the name comes first.
            (r#"{"b":1,"A":2}"#, Rule::KeyName),
            // A repeated key that is also out of order: the repeat first.
            (r#"{"a":1,"b":2,"a":3}"#, Rule::DuplicateKey),
            (r#"{"a":[[[[[[[[1]]]]]]]]}"#, Rule::Limits),
        ] {
            assert_eq!(rule_of(text), Some(rule), "{text}");
        }
        // A well-formed \u escape, built at run time so that no tool turns
        // it into the character it names.
        let unicode_escape = ["{\"a\":\"", "\\", "u0041\"}"].concat();
        assert_eq!(rule_of(&unicode_escape), Some(Rule::Escape));
        assert_eq!(rule_of("\u{feff}{}"), Some(Rule::InvalidUtf8));
        assert_eq!(
            parse(b"{\"a\":\"\xff\"}").err().and_then(|e| e.rule()),
            Some(Rule::InvalidUtf8)
        );
    }
}
