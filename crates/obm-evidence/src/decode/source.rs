//! Sources (specification section 7).

use super::{
    Ctx, Histogram, Kind, LONG_BOUND, NAME_BOUND, Obj, SHORT_BOUND, int_as, int_reading, real,
    set_value, string, text_reading,
};
use crate::error::{Error, Rule};
use crate::json::Value;
use crate::model::{
    BacnetDevice, BacnetSource, DataType, ModbusDevice, ModbusSource, Order, OtherSource,
    RegisterKind, RegisterMap, Source,
};
use crate::syntax::{from_hex, is_extension_kind, is_identifier, is_set_value};

/// The largest BACnet object or device instance; 4194303 is the wildcard.
const MAX_INSTANCE: u64 = 4_194_302;

fn identifier_error(path: &str, detail: &str) -> Error {
    Error::new(Rule::Identifier, path, detail.to_owned())
}

/// Reads hex of `min..=max` bytes.
fn hex(value: Value, path: &str, min: usize, max: usize) -> Result<Vec<u8>, Error> {
    let text = string(value, path)?;
    match from_hex(&text) {
        Some(bytes) if (min..=max).contains(&bytes.len()) => Ok(bytes),
        _ => Err(identifier_error(
            path,
            &format!("expected lower-case hex of {min} to {max} bytes"),
        )),
    }
}

/// Reads an identifier of 1 to `max` characters.
fn identifier(value: Value, path: &str, max: usize) -> Result<String, Error> {
    let text = string(value, path)?;
    if is_identifier(&text, max) {
        Ok(text)
    } else {
        Err(identifier_error(
            path,
            &format!("expected 1 to {max} ASCII characters from ! to ~"),
        ))
    }
}

/// Reads `source`, and says which kind it is.
pub(crate) fn source(value: Value, ctx: Ctx) -> Result<(Source, Kind), Error> {
    let mut o = Obj::new(value, "source")?;
    let kind_path = o.path("kind");
    let kind = string(o.req("kind")?, &kind_path)?;
    match kind.as_str() {
        "bacnet" => Ok((Source::Bacnet(bacnet(o, ctx)?), Kind::Bacnet)),
        "modbus" => Ok((Source::Modbus(modbus(o, ctx)?), Kind::Modbus)),
        other if is_extension_kind(other) || (ctx.lenient && is_set_value(other)) => {
            let members = o.finish(true)?;
            Ok((Source::Other(OtherSource { kind, members }), Kind::Other))
        }
        _ => Err(Error::new(
            Rule::UnknownValue,
            kind_path,
            "not a source kind this version defines",
        )),
    }
}

fn bacnet(mut o: Obj, ctx: Ctx) -> Result<BacnetSource, Error> {
    let ctx = Ctx {
        kind: Kind::Bacnet,
        ..ctx
    };
    let device_instance = int_as(
        o.req("device_instance")?,
        &o.path("device_instance"),
        0,
        MAX_INSTANCE,
    )?;
    let network = o
        .take("network")
        .map(|value| int_as(value, &o.path("network"), 1, 65534))
        .transpose()?;
    let mac = hex(o.req("mac")?, &o.path("mac"), 1, 18)?;
    let object_type = int_as(o.req("object_type")?, &o.path("object_type"), 0, 1023)?;
    let object_instance = int_as(
        o.req("object_instance")?,
        &o.path("object_instance"),
        0,
        MAX_INSTANCE,
    )?;
    let device = match o.take("device") {
        None => None,
        Some(value) => {
            let mut d = Obj::new(value, &o.path("device"))?;
            d.not_empty()?;
            // Struct fields are evaluated in the order written: the order
            // of the table in section 7.1.
            let device = BacnetDevice {
                object_name: text_reading(&mut d, "object_name", ctx, NAME_BOUND)?,
                description: text_reading(&mut d, "description", ctx, LONG_BOUND)?,
                location: text_reading(&mut d, "location", ctx, LONG_BOUND)?,
                vendor_identifier: int_reading(&mut d, "vendor_identifier", ctx, 65535)?,
                vendor_name: text_reading(&mut d, "vendor_name", ctx, SHORT_BOUND)?,
                model_name: text_reading(&mut d, "model_name", ctx, SHORT_BOUND)?,
                firmware_revision: text_reading(&mut d, "firmware_revision", ctx, SHORT_BOUND)?,
                application_software_version: text_reading(
                    &mut d,
                    "application_software_version",
                    ctx,
                    SHORT_BOUND,
                )?,
                database_revision: int_reading(&mut d, "database_revision", ctx, 4_294_967_295)?,
                extra: Vec::new(),
            };
            Some(BacnetDevice {
                extra: d.finish(ctx.lenient)?,
                ..device
            })
        }
    };
    Ok(BacnetSource {
        device_instance,
        network,
        mac,
        object_type,
        object_instance,
        device,
        extra: o.finish(ctx.lenient)?,
    })
}

fn order(value: Value, path: &str, ctx: Ctx) -> Result<Order, Error> {
    set_value(
        value,
        path,
        ctx,
        &[
            ("high_first", Order::HighFirst),
            ("low_first", Order::LowFirst),
        ],
        None,
    )
}

fn modbus(mut o: Obj, ctx: Ctx) -> Result<ModbusSource, Error> {
    let ctx = Ctx {
        kind: Kind::Modbus,
        ..ctx
    };
    let endpoint = identifier(o.req("endpoint")?, &o.path("endpoint"), 255)?;
    let unit_id = int_as(o.req("unit_id")?, &o.path("unit_id"), 0, 255)?;
    let register_kind = set_value(
        o.req("register_kind")?,
        &o.path("register_kind"),
        ctx,
        &[
            ("coil", RegisterKind::Coil),
            ("discrete_input", RegisterKind::DiscreteInput),
            ("holding_register", RegisterKind::HoldingRegister),
            ("input_register", RegisterKind::InputRegister),
        ],
        None,
    )?;
    let address = int_as(o.req("address")?, &o.path("address"), 0, 65535)?;
    let count = int_as(o.req("count")?, &o.path("count"), 1, 125)?;
    let data_type = set_value(
        o.req("data_type")?,
        &o.path("data_type"),
        ctx,
        &[
            ("bool", DataType::Bool),
            ("float32", DataType::Float32),
            ("float64", DataType::Float64),
            ("int16", DataType::Int16),
            ("int32", DataType::Int32),
            ("int64", DataType::Int64),
            ("uint16", DataType::Uint16),
            ("uint32", DataType::Uint32),
            ("uint64", DataType::Uint64),
        ],
        Some(DataType::Unrecognized),
    )?;
    let word_order = o
        .take("word_order")
        .map(|value| order(value, &o.path("word_order"), ctx))
        .transpose()?;
    let byte_order = o
        .take("byte_order")
        .map(|value| order(value, &o.path("byte_order"), ctx))
        .transpose()?;
    let scale = o
        .take("scale")
        .map(|value| real(value, &o.path("scale")))
        .transpose()?;
    let offset = o
        .take("offset")
        .map(|value| real(value, &o.path("offset")))
        .transpose()?;
    let map = register_map(o.req("map")?, &o.path("map"), ctx)?;
    let device = match o.take("device") {
        None => None,
        Some(value) => {
            let mut d = Obj::new(value, &o.path("device"))?;
            d.not_empty()?;
            // In the order of section 7.2.
            let device = ModbusDevice {
                vendor_name: text_reading(&mut d, "vendor_name", ctx, SHORT_BOUND)?,
                product_code: text_reading(&mut d, "product_code", ctx, SHORT_BOUND)?,
                revision: text_reading(&mut d, "revision", ctx, SHORT_BOUND)?,
                product_name: text_reading(&mut d, "product_name", ctx, SHORT_BOUND)?,
                model_name: text_reading(&mut d, "model_name", ctx, SHORT_BOUND)?,
                extra: Vec::new(),
            };
            Some(ModbusDevice {
                extra: d.finish(ctx.lenient)?,
                ..device
            })
        }
    };
    let source = ModbusSource {
        endpoint,
        unit_id,
        register_kind,
        address,
        count,
        data_type,
        word_order,
        byte_order,
        scale,
        offset,
        map,
        device,
        extra: o.finish(ctx.lenient)?,
    };
    check_layout(&source)?;
    Ok(source)
}

fn register_map(value: Value, path: &str, ctx: Ctx) -> Result<RegisterMap, Error> {
    let mut m = Obj::new(value, path)?;
    let digest = hex(m.req("sha256")?, &m.path("sha256"), 32, 32)?;
    let mut sha256 = [0u8; 32];
    sha256.copy_from_slice(&digest);
    let id = m
        .take("id")
        .map(|value| identifier(value, &m.path("id"), 128))
        .transpose()?;
    let point = m
        .take("point")
        .map(|value| identifier(value, &m.path("point"), 128))
        .transpose()?;
    Ok(RegisterMap {
        sha256,
        id,
        point,
        extra: m.finish(ctx.lenient)?,
    })
}

/// Rule 27: the layout of a Modbus point. Only what is present is checked:
/// an absent `word_order` or `byte_order` means the map declares none.
fn check_layout(source: &ModbusSource) -> Result<(), Error> {
    let fail = |detail: &str| Err(Error::new(Rule::ModbusLayout, "source", detail.to_owned()));
    let bits = matches!(
        source.register_kind,
        RegisterKind::Coil | RegisterKind::DiscreteInput
    );
    if bits {
        let one_bool = source.data_type == DataType::Bool && source.count == 1;
        if !one_bool && !matches!(source.data_type, DataType::Unrecognized(_)) {
            return fail("a coil or discrete input is one bool");
        }
        if source.word_order.is_some() || source.byte_order.is_some() {
            return fail("a coil or discrete input has no word or byte order");
        }
        return Ok(());
    }
    let width = match source.data_type {
        DataType::Bool => return fail("a register is never bool"),
        DataType::Int16 | DataType::Uint16 => Some(1),
        DataType::Int32 | DataType::Uint32 | DataType::Float32 => Some(2),
        DataType::Int64 | DataType::Uint64 | DataType::Float64 => Some(4),
        _ => None,
    };
    if width.is_some_and(|width| width != source.count) {
        return fail("count does not match the data type's width");
    }
    if source.word_order.is_some() && source.count == 1 {
        return fail("word_order is only for values of more than one register");
    }
    Ok(())
}

/// Whether statistics carry a histogram (section 9): required for a
/// discrete point, never for an analog BACnet object or a Modbus register,
/// optional for every other BACnet object type and for other kinds. For
/// Modbus, both rules cover only the data types this version defines: a
/// coil, discrete input or register of a later minor version's data type
/// may have a histogram and need not.
pub(crate) fn histogram(source: &Source) -> Histogram {
    match source {
        Source::Bacnet(b) if DISCRETE_OBJECT_TYPES.contains(&b.object_type) => Histogram::Required,
        Source::Bacnet(b) if ANALOG_OBJECT_TYPES.contains(&b.object_type) => Histogram::Forbidden,
        Source::Modbus(m) if matches!(m.data_type, DataType::Unrecognized(_)) => Histogram::Allowed,
        Source::Modbus(m) => match m.register_kind {
            RegisterKind::Coil | RegisterKind::DiscreteInput => Histogram::Required,
            _ => Histogram::Forbidden,
        },
        _ => Histogram::Allowed,
    }
}

/// True for a Modbus register point that may not have statistics (rule 28,
/// section 9): a value of more than one register whose map declares no word
/// order. A missing byte order does not count, since a register is then
/// decoded high byte first, the protocol's own order. The rule covers only
/// the data types this version defines: one of a later minor version is
/// not checked.
pub(crate) fn word_order_missing(source: &Source) -> bool {
    match source {
        Source::Modbus(m) => {
            let registers = !matches!(
                m.register_kind,
                RegisterKind::Coil | RegisterKind::DiscreteInput
            );
            let known = !matches!(m.data_type, DataType::Unrecognized(_));
            registers && known && m.count > 1 && m.word_order.is_none()
        }
        _ => false,
    }
}

/// BACnet object types that are discrete points: binary input, output and
/// value (3, 4, 5), multistate input, output and value (13, 14, 19), life
/// safety point and zone (21, 22), load control (28), access door (30) and
/// binary lighting output (55).
const DISCRETE_OBJECT_TYPES: [u16; 11] = [3, 4, 5, 13, 14, 19, 21, 22, 28, 30, 55];

/// BACnet analog input, output and value, which never have a histogram.
const ANALOG_OBJECT_TYPES: [u16; 3] = [0, 1, 2];

#[cfg(test)]
mod tests {
    use super::{histogram, word_order_missing};
    use crate::decode::Histogram;
    use crate::model::{DataType, ModbusSource, Order, RegisterKind, RegisterMap, Source};

    fn register(kind: RegisterKind, count: u8, data_type: DataType) -> ModbusSource {
        ModbusSource::new(
            "192.0.2.10:502",
            1,
            kind,
            0,
            count,
            data_type,
            RegisterMap::new([0; 32]),
        )
    }

    fn later(name: &str) -> DataType {
        DataType::Unrecognized(name.to_owned())
    }

    #[test]
    fn statistics_need_a_word_order_only_for_known_types() {
        let holding = RegisterKind::HoldingRegister;
        let mut uint32 = register(holding, 2, DataType::Uint32);
        assert!(word_order_missing(&Source::Modbus(uint32.clone())));
        uint32.word_order = Some(Order::HighFirst);
        assert!(!word_order_missing(&Source::Modbus(uint32)));
        // No byte order is not a missing order.
        assert!(!word_order_missing(&Source::Modbus(register(
            holding,
            1,
            DataType::Uint16
        ))));
        // A data type of a later minor version over several registers is
        // not checked.
        assert!(!word_order_missing(&Source::Modbus(register(
            holding,
            4,
            later("string")
        ))));
        let coils = register(RegisterKind::Coil, 8, later("bits"));
        assert!(!word_order_missing(&Source::Modbus(coils)));
    }

    #[test]
    fn modbus_histograms_follow_known_data_types_only() {
        let holding = RegisterKind::HoldingRegister;
        let of = |source: ModbusSource| histogram(&Source::Modbus(source));
        assert!(of(register(holding, 1, DataType::Uint16)) == Histogram::Forbidden);
        assert!(of(register(RegisterKind::Coil, 1, DataType::Bool)) == Histogram::Required);
        assert!(
            of(register(RegisterKind::DiscreteInput, 1, DataType::Bool)) == Histogram::Required
        );
        assert!(of(register(holding, 1, later("bit"))) == Histogram::Allowed);
        assert!(of(register(RegisterKind::Coil, 8, later("bits"))) == Histogram::Allowed);
    }
}
