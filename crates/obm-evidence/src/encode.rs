//! From the typed record to JSON values. The writer in `json` sorts the
//! members, and [`crate::Record::to_canonical`] checks the result.

use crate::json::Value;
use crate::model::{
    BacnetDevice, BacnetSource, Basis, DataType, Extra, Failure, Flagged, HistogramEntry,
    ModbusDevice, ModbusSource, Order, Outcome, Properties, Reading, Reason, Record, RegisterKind,
    Source, Stats,
};
use crate::syntax::to_hex;
use crate::text::Text;

/// Members of one object being built.
struct Members(Vec<(String, Value)>);

impl Members {
    fn new() -> Self {
        Members(Vec::new())
    }

    fn put(&mut self, key: &str, value: Value) {
        self.0.push((key.to_owned(), value));
    }

    fn opt<T>(&mut self, key: &str, value: Option<T>, to: impl FnOnce(T) -> Value) {
        if let Some(value) = value {
            self.put(key, to(value));
        }
    }

    fn done(mut self, extra: &Extra) -> Value {
        self.0.extend(extra.iter().cloned());
        Value::Object(self.0)
    }
}

fn string(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn int(number: impl Into<f64>) -> Value {
    Value::Number(number.into())
}

/// A count as a number. Counts above 2^53 − 1 are rounded here and
/// rejected by the check that follows, as rule 21 says.
fn count(number: u64) -> Value {
    Value::Number(number as f64)
}

fn text(value: &Text) -> Value {
    match value {
        Text::String(text) => string(text),
        Text::Raw {
            charset,
            bytes,
            extra,
        } => {
            let mut m = Members::new();
            m.opt("charset", *charset, int);
            m.put("hex", Value::String(to_hex(bytes)));
            m.done(extra)
        }
    }
}

fn reading<T>(r: &Reading<T>, value_of: impl FnOnce(&T) -> Value) -> Value {
    let mut m = Members::new();
    match &r.outcome {
        Outcome::Offered(value) => {
            m.put("status", string("offered"));
            m.put("value", value_of(value));
        }
        Outcome::NotOffered(basis) => {
            m.put("status", string("not_offered"));
            m.put("basis", string(basis_name(basis)));
        }
        Outcome::Failed(failure) => {
            m.put("status", string("failed"));
            failure_members(&mut m, failure);
        }
        Outcome::Withheld => m.put("status", string("withheld")),
    }
    m.done(&r.extra)
}

fn basis_name(basis: &Basis) -> &str {
    match basis {
        Basis::UnknownProperty => "unknown_property",
        Basis::PropertyList => "property_list",
        Basis::RegisterMap => "register_map",
        Basis::DeviceIdentification => "device_identification",
        Basis::Source => "source",
        Basis::Unrecognized(name) => name,
    }
}

fn failure_members(m: &mut Members, failure: &Failure) {
    let reason = match &failure.reason {
        Reason::Timeout => "timeout",
        Reason::Error => "error",
        Reason::Reject => "reject",
        Reason::Abort => "abort",
        Reason::TooLong => "too_long",
        Reason::Undecodable => "undecodable",
        Reason::UnexpectedType => "unexpected_type",
        Reason::Other => "other",
        Reason::Unrecognized(name) => name,
    };
    m.put("reason", string(reason));
    m.opt("class", failure.class, int);
    m.opt("code", failure.code, int);
    m.opt("length", failure.length, count);
}

fn text_reading(m: &mut Members, key: &str, r: &Option<Reading<Text>>) {
    m.opt(key, r.as_ref(), |r| reading(r, text));
}

fn int_reading<T: Copy + Into<f64>>(m: &mut Members, key: &str, r: &Option<Reading<T>>) {
    m.opt(key, r.as_ref(), |r| reading(r, |value| int(*value)));
}

fn real_reading(m: &mut Members, key: &str, r: &Option<Reading<f64>>) {
    m.opt(key, r.as_ref(), |r| {
        reading(r, |value| Value::Number(*value))
    });
}

fn bool_reading(m: &mut Members, key: &str, r: &Option<Reading<bool>>) {
    m.opt(key, r.as_ref(), |r| reading(r, |value| Value::Bool(*value)));
}

/// The JSON value of a record.
pub(crate) fn record(r: &Record) -> Value {
    let mut m = Members::new();
    m.put("format", Value::String(r.format.to_string()));
    m.put("point_id", string(r.point_id.as_str()));
    m.put("source", source(&r.source));
    m.put("first_seen", string(r.first_seen.as_str()));
    m.put("last_seen", string(r.last_seen.as_str()));
    m.opt("properties", r.properties.as_ref(), properties);
    m.opt("stats", r.stats.as_ref(), stats);
    m.done(&r.extra)
}

fn source(s: &Source) -> Value {
    match s {
        Source::Bacnet(b) => bacnet(b),
        Source::Modbus(modbus_source) => modbus(modbus_source),
        Source::Other(other) => {
            let mut m = Members::new();
            m.put("kind", string(&other.kind));
            m.done(&other.members)
        }
    }
}

fn bacnet(b: &BacnetSource) -> Value {
    let mut m = Members::new();
    m.put("kind", string("bacnet"));
    m.put("device_instance", int(b.device_instance));
    m.opt("network", b.network, int);
    m.put("mac", Value::String(to_hex(&b.mac)));
    m.put("object_type", int(b.object_type));
    m.put("object_instance", int(b.object_instance));
    m.opt("device", b.device.as_ref(), bacnet_device);
    m.done(&b.extra)
}

fn bacnet_device(d: &BacnetDevice) -> Value {
    let mut m = Members::new();
    text_reading(&mut m, "object_name", &d.object_name);
    text_reading(&mut m, "description", &d.description);
    text_reading(&mut m, "location", &d.location);
    int_reading(&mut m, "vendor_identifier", &d.vendor_identifier);
    text_reading(&mut m, "vendor_name", &d.vendor_name);
    text_reading(&mut m, "model_name", &d.model_name);
    text_reading(&mut m, "firmware_revision", &d.firmware_revision);
    text_reading(
        &mut m,
        "application_software_version",
        &d.application_software_version,
    );
    int_reading(&mut m, "database_revision", &d.database_revision);
    m.done(&d.extra)
}

fn order(o: Order) -> Value {
    string(match o {
        Order::HighFirst => "high_first",
        Order::LowFirst => "low_first",
    })
}

fn modbus(s: &ModbusSource) -> Value {
    let mut m = Members::new();
    m.put("kind", string("modbus"));
    m.put("endpoint", string(&s.endpoint));
    m.put("unit_id", int(s.unit_id));
    let register_kind = match s.register_kind {
        RegisterKind::Coil => "coil",
        RegisterKind::DiscreteInput => "discrete_input",
        RegisterKind::InputRegister => "input_register",
        RegisterKind::HoldingRegister => "holding_register",
    };
    m.put("register_kind", string(register_kind));
    m.put("address", int(s.address));
    m.put("count", int(s.count));
    let data_type = match &s.data_type {
        DataType::Bool => "bool",
        DataType::Int16 => "int16",
        DataType::Uint16 => "uint16",
        DataType::Int32 => "int32",
        DataType::Uint32 => "uint32",
        DataType::Int64 => "int64",
        DataType::Uint64 => "uint64",
        DataType::Float32 => "float32",
        DataType::Float64 => "float64",
        DataType::Unrecognized(name) => name,
    };
    m.put("data_type", string(data_type));
    m.opt("word_order", s.word_order, order);
    m.opt("byte_order", s.byte_order, order);
    m.opt("scale", s.scale, Value::Number);
    m.opt("offset", s.offset, Value::Number);
    let mut map = Members::new();
    map.put("sha256", Value::String(to_hex(&s.map.sha256)));
    map.opt("id", s.map.id.as_deref(), string);
    map.opt("point", s.map.point.as_deref(), string);
    m.put("map", map.done(&s.map.extra));
    m.opt("device", s.device.as_ref(), modbus_device);
    m.done(&s.extra)
}

fn modbus_device(d: &ModbusDevice) -> Value {
    let mut m = Members::new();
    text_reading(&mut m, "vendor_name", &d.vendor_name);
    text_reading(&mut m, "product_code", &d.product_code);
    text_reading(&mut m, "revision", &d.revision);
    text_reading(&mut m, "product_name", &d.product_name);
    text_reading(&mut m, "model_name", &d.model_name);
    m.done(&d.extra)
}

fn properties(p: &Properties) -> Value {
    let mut m = Members::new();
    text_reading(&mut m, "object_name", &p.object_name);
    text_reading(&mut m, "description", &p.description);
    text_reading(&mut m, "device_type", &p.device_type);
    text_reading(&mut m, "profile_name", &p.profile_name);
    int_reading(&mut m, "units", &p.units);
    text_reading(&mut m, "units_text", &p.units_text);
    text_reading(&mut m, "inactive_text", &p.inactive_text);
    text_reading(&mut m, "active_text", &p.active_text);
    m.opt("state_text", p.state_text.as_ref(), |r| {
        reading(r, |items| Value::Array(items.iter().map(text).collect()))
    });
    int_reading(&mut m, "number_of_states", &p.number_of_states);
    real_reading(&mut m, "min_present_value", &p.min_present_value);
    real_reading(&mut m, "max_present_value", &p.max_present_value);
    real_reading(&mut m, "cov_increment", &p.cov_increment);
    real_reading(&mut m, "relinquish_default", &p.relinquish_default);
    bool_reading(&mut m, "out_of_service", &p.out_of_service);
    int_reading(&mut m, "priority_array", &p.priority_array);
    int_reading(&mut m, "reliability", &p.reliability);
    m.done(&p.extra)
}

fn stats(s: &Stats) -> Value {
    let mut m = Members::new();
    m.put("window_start", string(s.window_start.as_str()));
    m.put("window_end", string(s.window_end.as_str()));
    m.put("count", count(s.count));
    m.put("failed", count(s.failed));
    m.put("non_numeric", count(s.non_numeric));
    m.opt("first", s.first.as_ref(), |t| string(t.as_str()));
    m.opt("last", s.last.as_ref(), |t| string(t.as_str()));
    m.opt("changes", s.changes, count);
    m.opt("min", s.min, Value::Number);
    m.opt("max", s.max, Value::Number);
    m.opt("mean", s.mean, Value::Number);
    m.opt("distinct", s.distinct, count);
    m.opt("histogram", s.histogram.as_ref(), |entries| {
        Value::Array(entries.iter().map(histogram_entry).collect())
    });
    m.opt("flagged", s.flagged.as_ref(), flagged);
    m.done(&s.extra)
}

fn histogram_entry(e: &HistogramEntry) -> Value {
    let mut m = Members::new();
    m.put("count", count(e.count));
    m.put("state", int(e.state));
    m.done(&e.extra)
}

fn flagged(f: &Flagged) -> Value {
    let mut m = Members::new();
    m.put("in_alarm", count(f.in_alarm));
    m.put("fault", count(f.fault));
    m.put("overridden", count(f.overridden));
    m.put("out_of_service", count(f.out_of_service));
    m.done(&f.extra)
}
