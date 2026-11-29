//! From canonical JSON values to the typed record, checking rules 13 to 30.

mod reading;
mod source;
mod stats;

use crate::error::{Error, Rule};
use crate::json::Value;
use crate::model::{Extra, Properties, Record};
use crate::syntax::{Format, PointId, Timestamp, from_hex, is_set_value};
use crate::text::{Text, decode};

pub(crate) use reading::reading;

/// What the decoder needs to know about the record as a whole.
#[derive(Clone, Copy)]
pub(crate) struct Ctx {
    /// True when the record's minor version is later than this reader's,
    /// so unknown fields and open-set values are preserved.
    pub lenient: bool,
    /// The source kind, which sets some reading rules.
    pub kind: Kind,
    /// Whether the point's statistics must, may or must not have a
    /// histogram (section 9).
    pub histogram: Histogram,
    /// True for a Modbus point of more than one register whose map
    /// declares no word order, so the value cannot be decoded and there are
    /// no statistics (section 9). Always false for a data type of a later
    /// minor version, which this version does not check.
    pub modbus_undecodable: bool,
}

/// Whether statistics carry a histogram (section 9).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Histogram {
    /// A discrete point: required when there is a numeric sample and
    /// `distinct` is at most 256. A sample that is not a state number
    /// counts as non-numeric, so `min` and `max` must be state numbers.
    Required,
    /// Optional, and checked when present.
    Allowed,
    /// Never.
    Forbidden,
}

/// The source kinds that change how readings are checked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Bacnet,
    Modbus,
    Other,
}

/// Joins a field path and a key.
pub(crate) fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

/// The members of one object, taken one by one; what is left at the end is
/// unknown.
pub(crate) struct Obj {
    path: String,
    members: Vec<(String, Option<Value>)>,
}

impl Obj {
    pub(crate) fn new(value: Value, path: &str) -> Result<Obj, Error> {
        match value {
            Value::Object(members) => Ok(Obj::from_members(members, path)),
            other => Err(wrong_type(path, "an object", &other)),
        }
    }

    pub(crate) fn from_members(members: Vec<(String, Value)>, path: &str) -> Obj {
        Obj {
            path: path.to_owned(),
            members: members
                .into_iter()
                .map(|(key, value)| (key, Some(value)))
                .collect(),
        }
    }

    pub(crate) fn path(&self, key: &str) -> String {
        join(&self.path, key)
    }

    /// Rule 30: fails if the object has no members at all.
    pub(crate) fn not_empty(&self) -> Result<(), Error> {
        if self.members.is_empty() {
            return Err(Error::new(
                Rule::EmptyObject,
                &self.path,
                "an empty object; leave it out instead",
            ));
        }
        Ok(())
    }

    pub(crate) fn take(&mut self, key: &str) -> Option<Value> {
        self.members
            .iter_mut()
            .find(|(name, _)| name == key)
            .and_then(|(_, value)| value.take())
    }

    pub(crate) fn req(&mut self, key: &str) -> Result<Value, Error> {
        self.take(key).ok_or_else(|| {
            Error::new(
                Rule::MissingField,
                self.path(key),
                "a required field is missing",
            )
        })
    }

    /// Ends the object: unknown members are preserved when `lenient`, and
    /// are an error otherwise.
    pub(crate) fn finish(self, lenient: bool) -> Result<Extra, Error> {
        let mut extra = Extra::new();
        for (key, value) in self.members {
            let Some(value) = value else { continue };
            if !lenient {
                return Err(Error::new(
                    Rule::UnknownField,
                    join(&self.path, &key),
                    "this version defines no such field",
                ));
            }
            extra.push((key, value));
        }
        Ok(extra)
    }
}

pub(crate) fn wrong_type(path: &str, want: &str, got: &Value) -> Error {
    Error::new(
        Rule::WrongType,
        path,
        format!("expected {want}, found {}", got.type_name()),
    )
}

pub(crate) fn string(value: Value, path: &str) -> Result<String, Error> {
    match value {
        Value::String(text) => Ok(text),
        other => Err(wrong_type(path, "a string", &other)),
    }
}

pub(crate) fn boolean(value: Value, path: &str) -> Result<bool, Error> {
    match value {
        Value::Bool(flag) => Ok(flag),
        other => Err(wrong_type(path, "a boolean", &other)),
    }
}

pub(crate) fn real(value: Value, path: &str) -> Result<f64, Error> {
    match value {
        Value::Number(number) => Ok(number),
        other => Err(wrong_type(path, "a number", &other)),
    }
}

/// The largest count, 2^53 − 1.
pub(crate) const MAX_COUNT: u64 = 9_007_199_254_740_991;

/// Reads an integer field with the range `min..=max`.
pub(crate) fn int(value: Value, path: &str, min: u64, max: u64) -> Result<u64, Error> {
    let number = real(value, path)?;
    let in_range = number.fract() == 0.0 && number >= 0.0 && number <= MAX_COUNT as f64;
    // The cast is exact: `number` is a whole number from 0 to 2^53 − 1.
    let whole = number as u64;
    if !in_range || whole < min || whole > max {
        return Err(Error::new(
            Rule::OutOfRange,
            path,
            format!("expected a whole number from {min} to {max}"),
        ));
    }
    Ok(whole)
}

/// Reads an integer field into a narrower type.
pub(crate) fn int_as<T: TryFrom<u64>>(
    value: Value,
    path: &str,
    min: u64,
    max: u64,
) -> Result<T, Error> {
    let whole = int(value, path, min, max)?;
    T::try_from(whole).map_err(|_| Error::new(Rule::OutOfRange, path, "out of range"))
}

/// Reads a value of a set. `known` is the set; `open` builds the value for
/// a name of a later minor version, for an open set.
pub(crate) fn set_value<T: Clone>(
    value: Value,
    path: &str,
    ctx: Ctx,
    known: &[(&str, T)],
    open: Option<fn(String) -> T>,
) -> Result<T, Error> {
    let name = string(value, path)?;
    if let Some((_, item)) = known.iter().find(|(known, _)| *known == name) {
        return Ok(item.clone());
    }
    match open {
        Some(build) if ctx.lenient && is_set_value(&name) => Ok(build(name)),
        _ => Err(Error::new(
            Rule::UnknownValue,
            path,
            "not a value this version defines",
        )),
    }
}

/// Reads a Text with a bound in bytes.
pub(crate) fn text(value: Value, path: &str, ctx: Ctx, bound: usize) -> Result<Text, Error> {
    let too_long = || {
        Error::new(
            Rule::TextTooLong,
            path,
            format!("longer than its bound of {bound} bytes"),
        )
    };
    match value {
        Value::String(text) if text.len() > bound => Err(too_long()),
        Value::String(text) => Ok(Text::String(text)),
        Value::Object(members) => {
            // Members (charset, hex), then unknown members (17), then the
            // bound (22), measured as half the hex length rounded up, then
            // the raw-form rules (23): the hex, `charset` against the
            // source kind, and whether the string form could carry it.
            let mut raw = Obj::from_members(members, path);
            let charset = raw
                .take("charset")
                .map(|value| int_as::<u8>(value, &raw.path("charset"), 0, 255))
                .transpose()?;
            let hex_path = raw.path("hex");
            let hex = string(raw.req("hex")?, &hex_path)?;
            let extra = raw.finish(ctx.lenient)?;
            if hex.len().div_ceil(2) > bound {
                return Err(too_long());
            }
            let bytes = from_hex(&hex)
                .ok_or_else(|| Error::new(Rule::RawText, &hex_path, "not lower-case hex"))?;
            match (ctx.kind, charset) {
                (Kind::Bacnet, None) => {
                    return Err(Error::new(
                        Rule::RawText,
                        path,
                        "a BACnet raw-form text needs `charset`",
                    ));
                }
                (Kind::Modbus, Some(_)) => {
                    return Err(Error::new(
                        Rule::RawText,
                        path,
                        "a Modbus raw-form text has no `charset`",
                    ));
                }
                _ => {}
            }
            if decode(charset, &bytes).is_some() {
                return Err(Error::new(
                    Rule::RawText,
                    path,
                    "the raw form is used where the string form can carry the text",
                ));
            }
            Ok(Text::Raw {
                charset,
                bytes,
                extra,
            })
        }
        other => Err(wrong_type(path, "a string or a raw-form object", &other)),
    }
}

/// Reads an optional reading of a Text.
fn text_reading(
    obj: &mut Obj,
    key: &str,
    ctx: Ctx,
    bound: usize,
) -> Result<Option<crate::model::Reading<Text>>, Error> {
    let path = obj.path(key);
    obj.take(key)
        .map(|value| reading(value, &path, ctx, |value, at| text(value, at, ctx, bound)))
        .transpose()
}

/// Reads an optional reading of an integer.
fn int_reading<T: TryFrom<u64>>(
    obj: &mut Obj,
    key: &str,
    ctx: Ctx,
    max: u64,
) -> Result<Option<crate::model::Reading<T>>, Error> {
    let path = obj.path(key);
    obj.take(key)
        .map(|value| {
            reading(value, &path, ctx, |value, at| {
                int_as::<T>(value, at, 0, max)
            })
        })
        .transpose()
}

/// Reads an optional reading of a real.
fn real_reading(
    obj: &mut Obj,
    key: &str,
    ctx: Ctx,
) -> Result<Option<crate::model::Reading<f64>>, Error> {
    let path = obj.path(key);
    obj.take(key)
        .map(|value| reading(value, &path, ctx, real))
        .transpose()
}

/// Reads an optional reading of a boolean.
pub(crate) fn bool_reading(
    obj: &mut Obj,
    key: &str,
    ctx: Ctx,
) -> Result<Option<crate::model::Reading<bool>>, Error> {
    let path = obj.path(key);
    obj.take(key)
        .map(|value| reading(value, &path, ctx, boolean))
        .transpose()
}

/// The bounds of text fields (section 8).
pub(crate) const NAME_BOUND: usize = 1024;
pub(crate) const LONG_BOUND: usize = 4096;
pub(crate) const SHORT_BOUND: usize = 256;
const U32_MAX: u64 = 4_294_967_295;

/// Reads `properties`, member by member in the order of the table in
/// section 8.
fn properties(value: Value, ctx: Ctx) -> Result<Properties, Error> {
    let mut o = Obj::new(value, "properties")?;
    o.not_empty()?;
    let object_name = text_reading(&mut o, "object_name", ctx, NAME_BOUND)?;
    let description = text_reading(&mut o, "description", ctx, LONG_BOUND)?;
    let device_type = text_reading(&mut o, "device_type", ctx, SHORT_BOUND)?;
    let profile_name = text_reading(&mut o, "profile_name", ctx, SHORT_BOUND)?;
    let units = int_reading(&mut o, "units", ctx, U32_MAX)?;
    let units_text = text_reading(&mut o, "units_text", ctx, SHORT_BOUND)?;
    let inactive_text = text_reading(&mut o, "inactive_text", ctx, SHORT_BOUND)?;
    let active_text = text_reading(&mut o, "active_text", ctx, SHORT_BOUND)?;
    let state_path = o.path("state_text");
    let state_text = o
        .take("state_text")
        .map(|value| {
            reading(value, &state_path, ctx, |value, at| match value {
                Value::Array(items) => items
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| {
                        text(item, &join(at, &index.to_string()), ctx, SHORT_BOUND)
                    })
                    .collect(),
                other => Err(wrong_type(at, "an array", &other)),
            })
        })
        .transpose()?;
    let number_of_states = int_reading(&mut o, "number_of_states", ctx, U32_MAX)?;
    let min_present_value = real_reading(&mut o, "min_present_value", ctx)?;
    let max_present_value = real_reading(&mut o, "max_present_value", ctx)?;
    let cov_increment = real_reading(&mut o, "cov_increment", ctx)?;
    let relinquish_default = real_reading(&mut o, "relinquish_default", ctx)?;
    let priority_array = int_reading(&mut o, "priority_array", ctx, U32_MAX)?;
    let out_of_service = bool_reading(&mut o, "out_of_service", ctx)?;
    let reliability = int_reading(&mut o, "reliability", ctx, U32_MAX)?;
    let extra = o.finish(ctx.lenient)?;
    if ctx.kind == Kind::Modbus && priority_array.is_some() {
        return Err(Error::new(
            Rule::ReadingShape,
            "properties.priority_array",
            "a Modbus point has no priority array",
        ));
    }
    Ok(Properties {
        object_name,
        description,
        device_type,
        profile_name,
        units,
        units_text,
        inactive_text,
        active_text,
        state_text,
        number_of_states,
        min_present_value,
        max_present_value,
        cov_increment,
        relinquish_default,
        priority_array,
        out_of_service,
        reliability,
        extra,
    })
}

/// Reads a timestamp field.
pub(crate) fn timestamp(value: Value, path: &str) -> Result<Timestamp, Error> {
    Timestamp::at(&string(value, path)?, path)
}

/// Decodes the members of a parsed record.
pub(crate) fn record(members: Vec<(String, Value)>, reader_minor: u16) -> Result<Record, Error> {
    let mut root = Obj::from_members(members, "");
    let format = match root.take("format") {
        Some(Value::String(text)) => Format::parse(&text)?,
        _ => {
            return Err(Error::new(
                Rule::Format,
                "format",
                "missing, or not a string",
            ));
        }
    };
    if format.major != Format::CURRENT.major {
        return Err(Error::new(
            Rule::UnsupportedVersion,
            "format",
            "this reader implements major version 1 only",
        ));
    }
    let mut ctx = Ctx {
        lenient: format.minor > reader_minor,
        kind: Kind::Other,
        histogram: Histogram::Allowed,
        modbus_undecodable: false,
    };
    let point_id = PointId::new(&string(root.req("point_id")?, "point_id")?)?;
    let (source, kind) = source::source(root.req("source")?, ctx)?;
    ctx.kind = kind;
    ctx.histogram = source::histogram(&source);
    ctx.modbus_undecodable = source::word_order_missing(&source);
    let first_seen = timestamp(root.req("first_seen")?, "first_seen")?;
    let last_seen = timestamp(root.req("last_seen")?, "last_seen")?;
    let properties = root
        .take("properties")
        .map(|value| properties(value, ctx))
        .transpose()?;
    let stats = root
        .take("stats")
        .map(|value| stats::stats(value, ctx))
        .transpose()?;
    let extra = root.finish(ctx.lenient)?;
    if first_seen > last_seen {
        return Err(Error::new(
            Rule::TimeOrder,
            "last_seen",
            "last_seen is before first_seen",
        ));
    }
    if let Some(stats) = &stats {
        stats::check_against_record(stats, &first_seen, &last_seen)?;
        if ctx.modbus_undecodable {
            return Err(Error::new(
                Rule::Stats,
                "stats",
                "a value of more than one register whose map declares no word order has no statistics",
            ));
        }
    }
    Ok(Record {
        format,
        point_id,
        source,
        first_seen,
        last_seen,
        properties,
        stats,
        extra,
        received: crate::model::Received::default(),
    })
}
