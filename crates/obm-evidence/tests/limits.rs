//! The record size limit (specification section 10.1): the largest record
//! of the fields format 1.0 defines fits under it, and the limit itself is
//! exact.
//!
//! The largest record is built here from the crate's own types, and must
//! come out byte for byte as the vector the second implementation wrote.

use std::fs;
use std::path::PathBuf;

use obm_evidence::{
    BacnetDevice, BacnetSource, DataType, Failure, Flagged, HistogramEntry, MAX_RECORD_BYTES,
    ModbusDevice, ModbusSource, PointId, Properties, Reading, Reason, Record, RegisterKind,
    RegisterMap, Rule, Source, Stats, Text, Timestamp, parse,
};

/// The size of the largest record of the fields format 1.0 defines.
const LARGEST: usize = 184_844;
/// The largest count, 2^53 − 1.
const MOST: u64 = 9_007_199_254_740_991;

fn vector(file: &str) -> Vec<u8> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/evidence/vectors");
    fs::read(dir.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
}

/// An offered text at its bound in its longest form: raw, with a
/// three-digit character set number, so each byte is two hex digits.
fn longest_text(bound: usize) -> Text {
    let text = Text::from_offered(Some(255), &vec![0xff; bound]);
    assert!(matches!(text, Text::Raw { .. }));
    text
}

fn text(bound: usize) -> Option<Reading<Text>> {
    Some(Reading::offered(longest_text(bound)))
}

/// The longest reading that is not a text.
fn other<T>() -> Option<Reading<T>> {
    let mut failure = Failure::new(Reason::TooLong);
    failure.length = Some(MOST);
    Some(Reading::failed(failure))
}

/// The largest statistics, at `end`: with status flag counts for a BACnet
/// record, and without for a Modbus one.
fn largest_stats(end: &Timestamp, flagged: bool) -> Stats {
    // 256 states of ten digits. The entry counts and `non_numeric` add up
    // to `count`, at most 2^53 − 1: the most digits 257 such numbers can
    // have is 71 of fifteen digits and 186 of fourteen.
    let first_state: u32 = 4_294_967_040;
    let histogram: Vec<HistogramEntry> = (0..256u32)
        .map(|index| {
            let count = if index < 71 {
                100_000_000_000_000
            } else {
                10_000_000_000_000
            };
            HistogramEntry::new(first_state + index, count)
        })
        .collect();
    let numeric: u64 = histogram.iter().map(|entry| entry.count).sum();
    let mut stats = Stats::new(end.clone(), end.clone(), MOST, MOST, MOST - numeric);
    stats.first = Some(end.clone());
    stats.last = Some(end.clone());
    stats.changes = Some(MOST - 1);
    stats.min = Some(f64::from(first_state));
    stats.max = Some(f64::from(first_state + 255));
    stats.mean = Some(4_294_967_040.000_000_5);
    stats.distinct = Some(256);
    stats.histogram = Some(histogram);
    if flagged {
        stats.flagged = Some(Flagged::new(MOST, MOST, MOST, MOST));
    }
    stats
}

fn largest_record() -> Record {
    let end = Timestamp::new("9999-12-31T23:59:59.999Z").expect("time");

    let mut device = BacnetDevice::default();
    device.object_name = text(1024);
    device.description = text(4096);
    device.location = text(4096);
    device.vendor_identifier = other();
    device.vendor_name = text(256);
    device.model_name = text(256);
    device.firmware_revision = text(256);
    device.application_software_version = text(256);
    device.database_revision = other();
    let mut source = BacnetSource::new(4_194_302, vec![0xff; 18], 1023, 4_194_302);
    source.network = Some(65534);
    source.device = Some(device);

    let mut properties = Properties::default();
    properties.object_name = text(1024);
    properties.description = text(4096);
    properties.device_type = text(256);
    properties.profile_name = text(256);
    properties.units = other();
    properties.units_text = text(256);
    properties.inactive_text = text(256);
    properties.active_text = text(256);
    properties.state_text = Some(Reading::offered(vec![longest_text(256); 256]));
    properties.number_of_states = other();
    properties.min_present_value = other();
    properties.max_present_value = other();
    properties.cov_increment = other();
    properties.relinquish_default = other();
    properties.priority_array = other();
    properties.out_of_service = other();
    properties.reliability = other();

    let mut record = Record::new(
        PointId::new("pt_7zzzzzzzzzzzzzzzzzzzzzzzzz").expect("id"),
        Source::Bacnet(source),
        end.clone(),
        end.clone(),
    );
    record.properties = Some(properties);
    record.stats = Some(largest_stats(&end, true));
    record
}

#[test]
fn the_largest_record_of_defined_fields_fits_under_the_limit() {
    let written = largest_record().to_canonical().expect("valid");
    assert_eq!(written.len(), LARGEST);
    assert!(written.len() < MAX_RECORD_BYTES);
    assert_eq!(MAX_RECORD_BYTES, 245_760);
    // The second implementation built the same record on its own.
    let bytes = vector("valid/largest-defined-record.json");
    assert_eq!(bytes.len(), LARGEST);
    assert!(written == bytes, "the two encoders disagree");
    assert_eq!(parse(&bytes).expect("valid"), largest_record());
}

/// A BACnet record whose property `name` is `reading`, written out.
fn with_reading(name: &str, reading: &str) -> Vec<u8> {
    format!(
        r#"{{"first_seen":"2026-11-02T09:15:00.000Z","format":"obm-evidence/1.0","last_seen":"2026-11-02T09:15:00.000Z","point_id":"pt_01jd3x4q8v2n6m5r7t9w0y1z2a","properties":{{"{name}":{reading}}},"source":{{"device_instance":1201,"kind":"bacnet","mac":"0a","object_instance":3,"object_type":0}}}}"#
    )
    .into_bytes()
}

/// The largest record uses, for every reading that is not a text, a failed
/// reading with the largest `length`. Every other shape of such a reading,
/// at its longest, is valid and shorter.
#[test]
fn no_reading_of_a_number_is_longer_than_the_one_the_largest_record_uses() {
    let longest = r#"{"length":9007199254740991,"reason":"too_long","status":"failed"}"#;
    assert_eq!(longest.len(), 65);
    parse(&with_reading("units", longest)).expect("valid");
    parse(&with_reading("cov_increment", longest)).expect("valid");
    parse(&with_reading("out_of_service", longest)).expect("valid");
    let others = [
        r#"{"status":"offered","value":4294967295}"#,
        r#"{"basis":"unknown_property","status":"not_offered"}"#,
        r#"{"basis":"property_list","status":"not_offered"}"#,
        r#"{"class":65535,"code":65535,"reason":"error","status":"failed"}"#,
        r#"{"code":65535,"reason":"reject","status":"failed"}"#,
        r#"{"code":65535,"reason":"abort","status":"failed"}"#,
        r#"{"reason":"unexpected_type","status":"failed"}"#,
        r#"{"reason":"undecodable","status":"failed"}"#,
        r#"{"reason":"timeout","status":"failed"}"#,
        r#"{"reason":"other","status":"failed"}"#,
        r#"{"status":"withheld"}"#,
    ];
    for reading in others {
        parse(&with_reading("units", reading)).unwrap_or_else(|error| panic!("{reading}: {error}"));
        assert!(reading.len() < longest.len(), "{reading}");
    }
    // The longest text of a number is 25 characters, and of a boolean 5.
    let real = r#"{"status":"offered","value":-0.0000012345678901234567}"#;
    parse(&with_reading("cov_increment", real)).expect("valid");
    let boolean = r#"{"status":"offered","value":false}"#;
    parse(&with_reading("out_of_service", boolean)).expect("valid");
    assert!(real.len() < longest.len() && boolean.len() < real.len());
    // A failure carries a class only with `error` and a length only with
    // `too_long`, so no failure has all three numbers.
    let all = r#"{"class":65535,"code":65535,"length":9007199254740991,"reason":"error","status":"failed"}"#;
    assert_eq!(
        parse(&with_reading("units", all))
            .map(|_| ())
            .unwrap_err()
            .rule(),
        Some(Rule::ReadingShape)
    );
    let coded = r#"{"code":65535,"length":9007199254740991,"reason":"too_long","status":"failed"}"#;
    assert_eq!(
        parse(&with_reading("units", coded))
            .map(|_| ())
            .unwrap_err()
            .rule(),
        Some(Rule::ReadingShape)
    );
}

#[test]
fn a_record_of_exactly_the_limit_is_read_and_one_byte_more_is_not() {
    let exact = vector("valid/size-limit-exact.json");
    assert_eq!(exact.len(), MAX_RECORD_BYTES);
    let record = parse(&exact).expect("valid");
    assert!(record.to_canonical().expect("writes") == exact);

    let over = vector("invalid/01-size-limit-plus-one.json");
    assert_eq!(over.len(), MAX_RECORD_BYTES + 1);
    assert_eq!(
        parse(&over).map(|_| ()).unwrap_err().rule(),
        Some(Rule::TooLarge)
    );
    // It breaks no other rule: with one byte of its padding removed it is
    // the record of exactly the limit.
    let at = over
        .windows(2)
        .rposition(|pair| pair == b"p\"")
        .expect("padding");
    let mut trimmed = over.clone();
    trimmed.remove(at);
    assert!(trimmed == exact);
}

/// A writer cannot write a record over the limit either.
#[test]
fn a_record_over_the_limit_is_not_written() {
    let exact = vector("valid/size-limit-exact.json");
    let mut record = parse(&exact).expect("valid");
    let Source::Other(source) = &mut record.source else {
        panic!("an extension source");
    };
    source
        .members
        .push(("q".to_owned(), obm_evidence::Value::Bool(true)));
    assert_eq!(
        record.to_canonical().map(|_| ()).unwrap_err().rule(),
        Some(Rule::TooLarge)
    );
}

/// The size of the largest Modbus record of the fields format 1.0 defines.
const LARGEST_MODBUS: usize = 163_799;

/// The largest Modbus record: a discrete input of type `bool`, the one
/// kind of Modbus point with a histogram. Its identifiers are quote
/// characters, each written as two bytes; its raw texts carry no
/// `charset`; it has no `flagged` and no `priority_array`.
fn largest_modbus_record() -> Record {
    let end = Timestamp::new("9999-12-31T23:59:59.999Z").expect("time");
    let raw = |bound: usize| {
        let text = Text::from_offered(None, &vec![0xff; bound]);
        assert!(matches!(text, Text::Raw { .. }));
        text
    };
    let text = |bound: usize| Some(Reading::offered(raw(bound)));
    // The longest text of a number: 25 characters.
    let longest_number = -0.000_001_234_567_890_123_456_7;

    let mut device = ModbusDevice::default();
    device.vendor_name = text(256);
    device.product_code = text(256);
    device.revision = text(256);
    device.product_name = text(256);
    device.model_name = text(256);
    let mut map = RegisterMap::new([0xff; 32]);
    map.id = Some("\"".repeat(128));
    map.point = Some("\"".repeat(128));
    let mut source = ModbusSource::new(
        "\"".repeat(255),
        255,
        RegisterKind::DiscreteInput,
        65535,
        1,
        DataType::Bool,
        map,
    );
    source.scale = Some(longest_number);
    source.offset = Some(longest_number);
    source.device = Some(device);

    let mut properties = Properties::default();
    properties.object_name = text(1024);
    properties.description = text(4096);
    properties.device_type = text(256);
    properties.profile_name = text(256);
    properties.units = other();
    properties.units_text = text(256);
    properties.inactive_text = text(256);
    properties.active_text = text(256);
    properties.state_text = Some(Reading::offered(vec![raw(256); 256]));
    properties.number_of_states = other();
    properties.min_present_value = other();
    properties.max_present_value = other();
    properties.cov_increment = other();
    properties.relinquish_default = other();
    properties.out_of_service = other();
    properties.reliability = other();

    let mut record = Record::new(
        PointId::new("pt_7zzzzzzzzzzzzzzzzzzzzzzzzz").expect("id"),
        Source::Modbus(source),
        end.clone(),
        end.clone(),
    );
    record.properties = Some(properties);
    record.stats = Some(largest_stats(&end, false));
    record
}

#[test]
fn the_largest_modbus_record_is_smaller_than_the_largest_bacnet_record() {
    let written = largest_modbus_record().to_canonical().expect("valid");
    assert_eq!(written.len(), LARGEST_MODBUS);
    assert!(written.len() < LARGEST);
    // What a Modbus record cannot have is not valid in one.
    let mut flagged = largest_modbus_record();
    flagged.stats = Some(largest_stats(
        &Timestamp::new("9999-12-31T23:59:59.999Z").expect("time"),
        true,
    ));
    assert_eq!(
        flagged.to_canonical().map(|_| ()).unwrap_err().rule(),
        Some(Rule::Stats)
    );
    let mut commandable = largest_modbus_record();
    if let Some(properties) = &mut commandable.properties {
        properties.priority_array = other();
    }
    assert_eq!(
        commandable.to_canonical().map(|_| ()).unwrap_err().rule(),
        Some(Rule::ReadingShape)
    );
}

/// A record of a later minor version can be longer than the largest 1.0
/// record without one new member: its `format` text is longer. It is
/// still under the limit, and is relayed unchanged.
#[test]
fn a_later_minor_record_can_be_longer_than_the_largest_1_0_record() {
    let bytes = vector("valid/largest-defined-record.json");
    let text = String::from_utf8(bytes).expect("UTF-8");
    let later = text.replace("\"obm-evidence/1.0\"", "\"obm-evidence/1.999\"");
    assert_eq!(later.len(), LARGEST + 2);
    let record = parse(later.as_bytes()).expect("valid");
    assert!(record.is_relay_only());
    assert!(record.to_canonical().expect("relayed") == later.as_bytes());
    assert!(later.len() < MAX_RECORD_BYTES);
}
