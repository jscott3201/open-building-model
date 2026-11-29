//! Runs every test vector in `spec/evidence/vectors` against the crate.

use std::fs;
use std::path::PathBuf;

use obm_evidence::{MAX_RECORD_BYTES, Rule, canonical_number, digest, parse};

fn vectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/evidence/vectors")
}

struct Vector {
    file: String,
    valid: bool,
    digest: Option<String>,
    rule: Option<u8>,
    rule_name: Option<String>,
}

fn manifest() -> Vec<Vector> {
    let text = fs::read_to_string(vectors_dir().join("manifest.json")).expect("read the manifest");
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("the manifest is JSON");
    assert_eq!(manifest["format"], "obm-evidence/1.0");
    assert_eq!(manifest["reader_minor"], 0);
    manifest["vectors"]
        .as_array()
        .expect("a vector list")
        .iter()
        .map(|entry| Vector {
            file: entry["file"].as_str().expect("file").to_owned(),
            valid: entry["valid"].as_bool().expect("valid"),
            digest: entry["digest"].as_str().map(str::to_owned),
            rule: entry["rule"]
                .as_u64()
                .map(|rule| u8::try_from(rule).expect("a rule number")),
            rule_name: entry["rule_name"].as_str().map(str::to_owned),
        })
        .collect()
}

#[test]
fn every_valid_vector_round_trips_byte_for_byte() {
    let vectors = manifest();
    let mut seen = 0;
    for vector in vectors.iter().filter(|vector| vector.valid) {
        let bytes = fs::read(vectors_dir().join(&vector.file)).expect("read the vector");
        let record = parse(&bytes).unwrap_or_else(|error| panic!("{}: {error}", vector.file));
        let written = record.to_canonical().expect("writes");
        assert_eq!(
            String::from_utf8_lossy(&written),
            String::from_utf8_lossy(&bytes),
            "{}",
            vector.file
        );
        assert_eq!(written, bytes, "{}", vector.file);
        assert_eq!(Some(digest(&bytes)), vector.digest, "{}", vector.file);
        assert_eq!(record.digest().ok(), vector.digest, "{}", vector.file);
        // An independent JSON parser agrees that the bytes are JSON.
        serde_json::from_slice::<serde_json::Value>(&bytes).expect("JSON");
        seen += 1;
    }
    assert!(seen >= 10, "only {seen} valid vectors");
}

#[test]
fn every_invalid_vector_breaks_the_rule_the_manifest_names() {
    let vectors = manifest();
    let mut failures = Vec::new();
    for vector in vectors.iter().filter(|vector| !vector.valid) {
        let bytes = fs::read(vectors_dir().join(&vector.file)).expect("read the vector");
        let want = vector
            .rule
            .and_then(Rule::from_number)
            .unwrap_or_else(|| panic!("{}: no rule", vector.file));
        assert_eq!(
            vector.rule_name.as_deref(),
            Some(want.name()),
            "{}",
            vector.file
        );
        match parse(&bytes) {
            Ok(_) => failures.push(format!("{}: accepted", vector.file)),
            Err(error) if error.rule() != Some(want) => {
                failures.push(format!("{}: wanted {want}, got {error}", vector.file));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_rule_but_the_size_limit_has_a_vector() {
    let vectors = manifest();
    for rule in Rule::ALL.iter().copied().skip(1) {
        assert!(
            vectors
                .iter()
                .any(|vector| vector.rule == Some(rule.number())),
            "no vector for {rule}"
        );
    }
}

/// The manifest lists each vector once, in the folder its verdict names,
/// and every listed file is there.
///
/// The folder itself is not listed here: a file git ignores, such as a
/// `.DS_Store`, would change the result on one machine only. That every
/// committed vector is in the manifest is checked by the gate's `vectors`
/// step instead, in two parts: in the generator's own output, the files
/// under `valid/` and `invalid/` must be exactly the ones its manifest
/// lists, and the committed files must be exactly what the generator
/// writes.
#[test]
fn every_manifest_entry_is_a_file_in_its_folder() {
    let mut seen = std::collections::BTreeSet::new();
    for vector in manifest() {
        let folder = if vector.valid { "valid/" } else { "invalid/" };
        assert!(
            vector.file.starts_with(folder),
            "{} is in the wrong folder",
            vector.file
        );
        assert!(
            !vector.file[folder.len()..].contains(['/', '\\']),
            "{} is not directly in its folder",
            vector.file
        );
        assert!(
            vectors_dir().join(&vector.file).is_file(),
            "{} is missing",
            vector.file
        );
        assert!(
            seen.insert(vector.file.clone()),
            "{} is listed twice",
            vector.file
        );
    }
}

/// A record of a later minor version is written back only unchanged, and
/// a writer cannot claim a later minor version.
#[test]
fn a_later_minor_record_is_relayed_not_edited() {
    let bytes =
        fs::read(vectors_dir().join("valid/unknown-fields-later-minor.json")).expect("read");
    let record = parse(&bytes).expect("valid");
    assert_eq!(record.to_canonical().expect("unchanged"), bytes);
    let mut edited = record.clone();
    edited.last_seen = obm_evidence::Timestamp::new("2026-11-03T00:00:00.000Z").expect("time");
    let refusal = edited.to_canonical().expect_err("edited");
    assert_eq!(refusal.rule(), None);

    // Relabelling the record as this reader's own minor version does not
    // lift the guard: it follows where the record came from.
    let mut relabelled = record.clone();
    relabelled.extra.clear();
    relabelled.properties = None;
    if let obm_evidence::Source::Bacnet(source) = &mut relabelled.source {
        source.extra.clear();
    }
    relabelled.format.minor = 0;
    relabelled.last_seen = obm_evidence::Timestamp::new("2026-11-03T00:00:00.000Z").expect("time");
    let refusal = relabelled
        .to_canonical()
        .expect_err("relabelled and edited");
    assert!(refusal.is_refusal());

    let minimal = fs::read(vectors_dir().join("valid/minimal.json")).expect("read");
    let mut claimed = parse(&minimal).expect("valid");
    claimed.format.minor = 5;
    assert_eq!(claimed.to_canonical().expect_err("claims 1.5").rule(), None);
}

/// `is_relay_only` tells a record read from a later minor version from an
/// equal one built from its parts, which cannot be written.
#[test]
fn relay_only_follows_where_a_record_came_from() {
    let bytes =
        fs::read(vectors_dir().join("valid/unknown-fields-later-minor.json")).expect("read");
    let parsed = parse(&bytes).expect("valid");
    assert!(parsed.is_relay_only());
    assert!(parsed.clone().is_relay_only());

    let mut rebuilt = obm_evidence::Record::new(
        parsed.point_id.clone(),
        parsed.source.clone(),
        parsed.first_seen.clone(),
        parsed.last_seen.clone(),
    );
    rebuilt.format = parsed.format;
    rebuilt.properties = parsed.properties.clone();
    rebuilt.stats = parsed.stats.clone();
    rebuilt.extra = parsed.extra.clone();
    assert_eq!(rebuilt, parsed);
    assert!(!rebuilt.is_relay_only());
    assert_eq!(parsed.to_canonical().expect("unchanged"), bytes);
    assert!(rebuilt.to_canonical().expect_err("built").is_refusal());

    // Relabelled as this reader's own minor version, it is still relayed
    // only, and refused once changed.
    let mut relabelled = parsed.clone();
    relabelled.format.minor = 0;
    assert!(relabelled.is_relay_only());

    let minimal = fs::read(vectors_dir().join("valid/minimal.json")).expect("read");
    let own = parse(&minimal).expect("valid");
    assert!(!own.is_relay_only());
    let mut claimed = own.clone();
    claimed.format.minor = 5;
    assert!(!claimed.is_relay_only());
}

/// A writer builds a record with a withheld reading from the public
/// constructors, and it writes exactly the vector's bytes.
#[test]
fn a_built_withheld_reading_writes_the_vector() {
    use obm_evidence::{
        BacnetSource, Outcome, PointId, Properties, Reading, Record, Source, Timestamp,
    };
    let bytes = fs::read(vectors_dir().join("valid/withheld-object-name.json")).expect("read");
    let time = Timestamp::new("2026-11-02T09:15:00.000Z").expect("time");
    let mut record = Record::new(
        PointId::new("pt_01jd3x4q8v2n6m5r7t9w0y1z2s").expect("id"),
        Source::Bacnet(BacnetSource::new(
            1201,
            vec![0xc0, 0, 2, 2, 0xba, 0xc0],
            0,
            3,
        )),
        time.clone(),
        time,
    );
    let mut properties = Properties::default();
    properties.object_name = Some(Reading::withheld());
    properties.units = Some(Reading::offered(62));
    record.properties = Some(properties);
    assert_eq!(record.to_canonical().expect("writes"), bytes);
    let parsed = parse(&bytes).expect("valid");
    let name = parsed
        .properties
        .and_then(|p| p.object_name)
        .expect("a reading");
    assert_eq!(name.outcome, Outcome::Withheld);
}

/// The second implementation (the Python generator) wrote the canonical
/// text of every power of two; the crate must agree with each one.
#[test]
fn every_power_of_two_matches_the_second_implementation() {
    let text = fs::read_to_string(vectors_dir().join("powers-of-two.json")).expect("read");
    let table: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let rows = table["values"].as_array().expect("values");
    assert_eq!(rows.len(), 2098);
    for row in rows {
        let exponent = i32::try_from(row[0].as_i64().expect("exponent")).expect("small");
        let want = row[1].as_str().expect("text");
        let bits: u64 = if exponent < -1022 {
            1u64 << u32::try_from(exponent + 1074).expect("small")
        } else {
            u64::try_from(exponent + 1023).expect("small") << 52
        };
        let value = f64::from_bits(bits);
        assert_eq!(
            canonical_number(value).as_deref(),
            Some(want),
            "2^{exponent}"
        );
    }
}

#[test]
fn a_record_over_the_size_limit_is_rejected_before_parsing() {
    let mut bytes = vec![b' '; MAX_RECORD_BYTES + 1];
    bytes[0] = b'{';
    assert_eq!(
        parse(&bytes).map(|_| ()).unwrap_err().rule(),
        Some(Rule::TooLarge)
    );
}
