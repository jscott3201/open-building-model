//! The typed evidence record (specification sections 5 to 9).
//!
//! Fields are public so that a writer can build a record directly. Nothing
//! is checked when a record is built: [`Record::to_canonical`] checks every
//! rule before it returns bytes.

use std::fmt;

use crate::json::Value;
use crate::syntax::{Format, PointId, Timestamp};
use crate::text::Text;

/// Fields a reader does not know, kept so that they are written back
/// unchanged. Only a record of a later minor version may have them.
pub type Extra = Vec<(String, Value)>;

/// One evidence record.
///
/// Build a new record with [`Record::new`] and set the optional fields.
/// A record of a later minor version can only come from [`crate::parse`],
/// and can only be written back unchanged (specification section 2).
///
/// Two records are equal when their content is equal: whether one was read
/// from bytes does not matter, so a record of a later minor version and one
/// built from the same parts compare equal although only the first can be
/// written. [`Record::is_relay_only`] tells them apart. `Debug` does not
/// show the kept bytes.
#[derive(Clone, PartialEq)]
#[non_exhaustive]
pub struct Record {
    /// `format`: the format version.
    pub format: Format,
    /// `point_id`: the point's identity.
    pub point_id: PointId,
    /// `source`: the kind of source and where it is.
    pub source: Source,
    /// `first_seen`: when the point id was minted, as the writer's clock
    /// read then. It is compared with no other time: a clock that was
    /// wrong then can leave it after `last_seen`, and the record is valid.
    pub first_seen: Timestamp,
    /// `last_seen`: the latest observation in this record, as the
    /// writer's clock read then. It is compared with no other time
    /// either: it may be before `first_seen`, and before the samples.
    pub last_seen: Timestamp,
    /// `properties`: descriptive properties, if any were read.
    pub properties: Option<Properties>,
    /// `stats`: value statistics, if values were sampled.
    pub stats: Option<Stats>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
    /// The bytes this record was read from, kept for a record of a later
    /// minor version so that it can be written back only unchanged.
    pub(crate) received: Received,
}

/// The bytes a record was read from. It takes no part in equality.
#[derive(Clone, Default)]
pub(crate) struct Received(pub(crate) Option<Vec<u8>>);

impl PartialEq for Received {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Record")
            .field("format", &self.format)
            .field("point_id", &self.point_id)
            .field("source", &self.source)
            .field("first_seen", &self.first_seen)
            .field("last_seen", &self.last_seen)
            .field("properties", &self.properties)
            .field("stats", &self.stats)
            .field("extra", &self.extra)
            .finish_non_exhaustive()
    }
}

impl Record {
    /// A record of format 1.0 with only its required fields.
    pub fn new(
        point_id: PointId,
        source: Source,
        first_seen: Timestamp,
        last_seen: Timestamp,
    ) -> Record {
        Record {
            format: Format::CURRENT,
            point_id,
            source,
            first_seen,
            last_seen,
            properties: None,
            stats: None,
            extra: Extra::new(),
            received: Received::default(),
        }
    }

    /// True when this record was read from bytes of a minor version later
    /// than this crate implements, so that it can only be relayed
    /// unchanged: [`Record::to_canonical`] writes it only as the bytes it
    /// was read from, and refuses it once it is changed (specification
    /// section 2).
    ///
    /// It follows where the record came from, not what its `format` says
    /// now, and a clone keeps it. A record that was built, not read, is
    /// never relay-only, even when it equals one that is; if it claims a
    /// later minor version, `to_canonical` refuses it outright, since a
    /// writer does not claim a version it does not implement.
    pub fn is_relay_only(&self) -> bool {
        self.received.0.is_some()
    }
}

impl OtherSource {
    /// A source of `kind` with these members.
    pub fn new(kind: impl Into<String>, members: Extra) -> Self {
        OtherSource {
            kind: kind.into(),
            members,
        }
    }
}

impl BacnetSource {
    /// A BACnet object with only its required fields.
    pub fn new(device_instance: u32, mac: Vec<u8>, object_type: u16, object_instance: u32) -> Self {
        BacnetSource {
            device_instance,
            network: None,
            mac,
            object_type,
            object_instance,
            device: None,
            extra: Extra::new(),
        }
    }
}

impl ModbusSource {
    /// A Modbus point with only its required fields: no word or byte
    /// order, scale, offset or device block.
    pub fn new(
        endpoint: impl Into<String>,
        unit_id: u8,
        register_kind: RegisterKind,
        address: u16,
        count: u8,
        data_type: DataType,
        map: RegisterMap,
    ) -> Self {
        ModbusSource {
            endpoint: endpoint.into(),
            unit_id,
            register_kind,
            address,
            count,
            data_type,
            word_order: None,
            byte_order: None,
            scale: None,
            offset: None,
            map,
            device: None,
            extra: Extra::new(),
        }
    }
}

impl RegisterMap {
    /// A map known only by its SHA-256.
    pub fn new(sha256: [u8; 32]) -> Self {
        RegisterMap {
            sha256,
            id: None,
            point: None,
            extra: Extra::new(),
        }
    }
}

impl Stats {
    /// Statistics with only their required fields, as for a window with
    /// no samples.
    pub fn new(
        window_start: Timestamp,
        window_end: Timestamp,
        count: u64,
        failed: u64,
        non_numeric: u64,
    ) -> Self {
        Stats {
            window_start,
            window_end,
            count,
            failed,
            non_numeric,
            first: None,
            last: None,
            changes: None,
            min: None,
            max: None,
            mean: None,
            distinct: None,
            histogram: None,
            flagged: None,
            extra: Extra::new(),
        }
    }
}

impl HistogramEntry {
    /// An entry for `state`.
    pub fn new(state: u32, count: u64) -> Self {
        HistogramEntry {
            state,
            count,
            extra: Extra::new(),
        }
    }
}

impl Flagged {
    /// Flag counts.
    pub fn new(in_alarm: u64, fault: u64, overridden: u64, out_of_service: u64) -> Self {
        Flagged {
            in_alarm,
            fault,
            overridden,
            out_of_service,
            extra: Extra::new(),
        }
    }
}

/// The source of a record, a tagged union on `kind`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Source {
    /// `kind` `bacnet`.
    Bacnet(BacnetSource),
    /// `kind` `modbus`.
    Modbus(ModbusSource),
    /// An extension kind (`x-…`), or a kind of a later minor version: kept
    /// as it is and given no meaning. Once this crate learns a kind, the
    /// same record reads back as its own variant instead.
    Other(OtherSource),
}

/// A source this reader gives no meaning to.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct OtherSource {
    /// The `kind`.
    pub kind: String,
    /// Every other member, as written.
    pub members: Extra,
}

/// A BACnet object (section 7.1).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct BacnetSource {
    /// The device object instance, 0 to 4194302.
    pub device_instance: u32,
    /// The source network number of a routed answer, 1 to 65534.
    pub network: Option<u16>,
    /// The MAC address the answer came from, 1 to 18 bytes.
    pub mac: Vec<u8>,
    /// The object type, 0 to 1023.
    pub object_type: u16,
    /// The object instance, 0 to 4194302.
    pub object_instance: u32,
    /// What the device object offered about itself.
    pub device: Option<BacnetDevice>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// Readings of a BACnet device object.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct BacnetDevice {
    /// `Object_Name`.
    pub object_name: Option<Reading<Text>>,
    /// `Description`.
    pub description: Option<Reading<Text>>,
    /// `Location`.
    pub location: Option<Reading<Text>>,
    /// `Vendor_Identifier`.
    pub vendor_identifier: Option<Reading<u16>>,
    /// `Vendor_Name`.
    pub vendor_name: Option<Reading<Text>>,
    /// `Model_Name`.
    pub model_name: Option<Reading<Text>>,
    /// `Firmware_Revision`.
    pub firmware_revision: Option<Reading<Text>>,
    /// `Application_Software_Version`.
    pub application_software_version: Option<Reading<Text>>,
    /// `Database_Revision`.
    pub database_revision: Option<Reading<u32>>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// A Modbus point declared by a register map (section 7.2).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ModbusSource {
    /// The TCP endpoint as configured, 1 to 255 identifier characters.
    pub endpoint: String,
    /// The unit identifier.
    pub unit_id: u8,
    /// The data table.
    pub register_kind: RegisterKind,
    /// The wire address of the first coil or register.
    pub address: u16,
    /// The number of coils or registers, 1 to 125.
    pub count: u8,
    /// How the map declares the registers are decoded.
    pub data_type: DataType,
    /// The order of the registers in a value, as the map declares it;
    /// `None` when the map declares none, and never with a `count` of 1.
    /// A value of more than one register with none has no statistics,
    /// unless its data type is one of a later minor version, which this
    /// version does not check.
    pub word_order: Option<Order>,
    /// The order of the two bytes in each register, as the map declares
    /// it; `None` when the map declares none, never for a coil or discrete
    /// input. `None` is never filled in, but a register is then decoded
    /// high byte first, the Modbus protocol's own order.
    pub byte_order: Option<Order>,
    /// The map's declared multiplier.
    pub scale: Option<f64>,
    /// The map's declared offset.
    pub offset: Option<f64>,
    /// The register map that declared the point.
    pub map: RegisterMap,
    /// What the device said through Read Device Identification.
    pub device: Option<ModbusDevice>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// The identity of a register map.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RegisterMap {
    /// The SHA-256 of the map file's bytes.
    pub sha256: [u8; 32],
    /// The map's name in its library.
    pub id: Option<String>,
    /// The map's own key for the point.
    pub point: Option<String>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// Readings from Modbus Read Device Identification.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ModbusDevice {
    /// Object 0, VendorName.
    pub vendor_name: Option<Reading<Text>>,
    /// Object 1, ProductCode.
    pub product_code: Option<Reading<Text>>,
    /// Object 2, MajorMinorRevision.
    pub revision: Option<Reading<Text>>,
    /// Object 4, ProductName.
    pub product_name: Option<Reading<Text>>,
    /// Object 5, ModelName.
    pub model_name: Option<Reading<Text>>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// A Modbus data table, a closed set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterKind {
    /// `coil`.
    Coil,
    /// `discrete_input`.
    DiscreteInput,
    /// `input_register`.
    InputRegister,
    /// `holding_register`.
    HoldingRegister,
}

/// A declared data type, an open set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DataType {
    /// `bool`.
    Bool,
    /// `int16`.
    Int16,
    /// `uint16`.
    Uint16,
    /// `int32`.
    Int32,
    /// `uint32`.
    Uint32,
    /// `int64`.
    Int64,
    /// `uint64`.
    Uint64,
    /// `float32`.
    Float32,
    /// `float64`.
    Float64,
    /// A value of a later minor version. Once this crate learns the name,
    /// the same text reads back as the named variant instead.
    Unrecognized(String),
}

/// A word or byte order, a closed set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// `high_first`.
    HighFirst,
    /// `low_first`.
    LowFirst,
}

/// What happened when the writer asked the source for one property
/// (section 6.4).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Reading<T> {
    /// Offered, not offered, failed or withheld.
    pub outcome: Outcome<T>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

impl<T> Reading<T> {
    /// A reading of an offered value.
    pub fn offered(value: T) -> Self {
        Reading {
            outcome: Outcome::Offered(value),
            extra: Extra::new(),
        }
    }

    /// A reading of a property the source shows it does not have.
    pub fn not_offered(basis: Basis) -> Self {
        Reading {
            outcome: Outcome::NotOffered(basis),
            extra: Extra::new(),
        }
    }

    /// A reading that failed.
    pub fn failed(failure: Failure) -> Self {
        Reading {
            outcome: Outcome::Failed(failure),
            extra: Extra::new(),
        }
    }

    /// A reading the writer made and holds back under its data policy.
    pub fn withheld() -> Self {
        Reading {
            outcome: Outcome::Withheld,
            extra: Extra::new(),
        }
    }
}

/// The four outcomes of a reading (section 6.4). `status` is a closed set
/// within a major version, so this enum is exhaustive.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome<T> {
    /// `offered`, with the value.
    Offered(T),
    /// `not_offered`, with how the source showed it.
    NotOffered(Basis),
    /// `failed`, with why.
    Failed(Failure),
    /// `withheld`: the writer read the property and holds the value back
    /// under its data policy. The property exists and was readable; the
    /// reading carries nothing else.
    Withheld,
}

/// How a source showed a property is missing, an open set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Basis {
    /// `unknown_property`.
    UnknownProperty,
    /// `property_list`.
    PropertyList,
    /// `register_map`.
    RegisterMap,
    /// `device_identification`.
    DeviceIdentification,
    /// `source`.
    Source,
    /// A value of a later minor version. Once this crate learns the name,
    /// the same text reads back as the named variant instead.
    Unrecognized(String),
}

/// Why a reading failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Failure {
    /// The reason.
    pub reason: Reason,
    /// The BACnet error class, with reason `error`.
    pub class: Option<u16>,
    /// The protocol's error, exception, reject or abort code.
    pub code: Option<u16>,
    /// With reason `too_long`: the length of the form the writer would
    /// have written, in bytes, or the number of items of a list.
    pub length: Option<u64>,
}

impl Failure {
    /// A failure with no codes.
    pub fn new(reason: Reason) -> Self {
        Failure {
            reason,
            class: None,
            code: None,
            length: None,
        }
    }
}

/// Why a read failed, an open set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// `timeout`.
    Timeout,
    /// `error`.
    Error,
    /// `reject`.
    Reject,
    /// `abort`.
    Abort,
    /// `too_long`.
    TooLong,
    /// `undecodable`.
    Undecodable,
    /// `unexpected_type`.
    UnexpectedType,
    /// `other`.
    Other,
    /// A value of a later minor version. Once this crate learns the name,
    /// the same text reads back as the named variant instead.
    Unrecognized(String),
}

/// Descriptive properties as offered (section 8).
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Properties {
    /// `object_name`.
    pub object_name: Option<Reading<Text>>,
    /// `description`.
    pub description: Option<Reading<Text>>,
    /// `device_type`.
    pub device_type: Option<Reading<Text>>,
    /// `profile_name`.
    pub profile_name: Option<Reading<Text>>,
    /// `units`: the BACnet engineering units number.
    pub units: Option<Reading<u32>>,
    /// `units_text`.
    pub units_text: Option<Reading<Text>>,
    /// `inactive_text`.
    pub inactive_text: Option<Reading<Text>>,
    /// `active_text`.
    pub active_text: Option<Reading<Text>>,
    /// `state_text`: item 0 of the list is state 1.
    pub state_text: Option<Reading<Vec<Text>>>,
    /// `number_of_states`.
    pub number_of_states: Option<Reading<u32>>,
    /// `min_present_value`.
    pub min_present_value: Option<Reading<f64>>,
    /// `max_present_value`.
    pub max_present_value: Option<Reading<f64>>,
    /// `cov_increment`.
    pub cov_increment: Option<Reading<f64>>,
    /// `relinquish_default`, as a number.
    pub relinquish_default: Option<Reading<f64>>,
    /// `priority_array`: the number of entries the object reported for
    /// its `Priority_Array`.
    pub priority_array: Option<Reading<u32>>,
    /// `out_of_service`.
    pub out_of_service: Option<Reading<bool>>,
    /// `reliability`.
    pub reliability: Option<Reading<u32>>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// Value statistics over one window (section 9).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Stats {
    /// When the window started.
    pub window_start: Timestamp,
    /// When it ended.
    pub window_end: Timestamp,
    /// Number of samples.
    pub count: u64,
    /// Number of reads that returned no value.
    pub failed: u64,
    /// Number of samples that were not numeric.
    pub non_numeric: u64,
    /// Time of the first sample.
    pub first: Option<Timestamp>,
    /// Time of the last sample.
    pub last: Option<Timestamp>,
    /// Number of samples that differ from the one before.
    pub changes: Option<u64>,
    /// Smallest numeric sample.
    pub min: Option<f64>,
    /// Largest numeric sample.
    pub max: Option<f64>,
    /// Mean of the numeric samples.
    pub mean: Option<f64>,
    /// Number of distinct numeric values.
    pub distinct: Option<u64>,
    /// Samples per state (section 9). Required for a discrete point (a
    /// BACnet binary, multistate or other state object, or a Modbus coil
    /// or discrete input of type `bool`) when there is a numeric sample
    /// and `distinct` is at most 256, and absent otherwise. Never for an
    /// analog BACnet object or a Modbus register of a data type this
    /// version defines. Optional for every other point, including a
    /// Modbus point of a later minor version's data type.
    pub histogram: Option<Vec<HistogramEntry>>,
    /// Samples per BACnet status flag; never in a Modbus record.
    pub flagged: Option<Flagged>,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// One histogram entry.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct HistogramEntry {
    /// The state.
    pub state: u32,
    /// How many samples had it, at least 1.
    pub count: u64,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}

/// How many samples had each BACnet status flag set.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Flagged {
    /// `in_alarm`.
    pub in_alarm: u64,
    /// `fault`.
    pub fault: u64,
    /// `overridden`.
    pub overridden: u64,
    /// `out_of_service`.
    pub out_of_service: u64,
    /// Preserved fields of a later minor version.
    pub extra: Extra,
}
