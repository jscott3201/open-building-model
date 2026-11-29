//! Which times a reader compares (specification sections 6.2 and 9, rule
//! 26): the order inside one sampling window is required, and
//! `first_seen` and `last_seen` are compared with nothing, so a writer
//! whose clock was wrong when it first saw a point, or stepped after a
//! window, can still write valid records for it.

use std::fs;
use std::path::PathBuf;

use obm_evidence::{BacnetSource, PointId, Record, Rule, Source, Stats, Timestamp};

fn time(text: &str) -> Timestamp {
    Timestamp::new(text).expect("a timestamp")
}

/// A record with a sampling window from 10:00 to 10:30 and samples from
/// 10:01 to 10:29, last seen at 10:30.
fn record(first_seen: &str) -> Record {
    let mut record = Record::new(
        PointId::new("pt_01jd3x4q8v2n6m5r7t9w0y1z2a").expect("id"),
        Source::Bacnet(BacnetSource::new(1201, vec![0x0a], 0, 3)),
        time(first_seen),
        time("2026-11-02T10:30:00.000Z"),
    );
    let mut stats = Stats::new(
        time("2026-11-02T10:00:00.000Z"),
        time("2026-11-02T10:30:00.000Z"),
        2,
        0,
        2,
    );
    stats.first = Some(time("2026-11-02T10:01:00.000Z"));
    stats.last = Some(time("2026-11-02T10:29:00.000Z"));
    stats.changes = Some(0);
    record.stats = Some(stats);
    record
}

#[test]
fn first_seen_is_compared_with_nothing() {
    for first_seen in [
        // Before the window, inside it, after last_seen, and at both ends
        // of the range a timestamp has.
        "2026-10-01T08:00:00.000Z",
        "2026-11-02T10:15:00.000Z",
        "2026-11-02T10:30:00.001Z",
        "1970-01-01T00:00:00.000Z",
        "9999-12-31T23:59:59.999Z",
    ] {
        let written = record(first_seen)
            .to_canonical()
            .unwrap_or_else(|error| panic!("{first_seen}: {error}"));
        assert_eq!(
            obm_evidence::parse(&written).expect("reads back"),
            record(first_seen)
        );
    }
}

/// A change to the statistics of a record.
type Change = fn(&mut Stats);

#[test]
fn last_seen_is_compared_with_nothing() {
    for last_seen in [
        // Before the last sample, inside the window; before the window;
        // and at both ends of the range a timestamp has.
        "2026-11-02T10:10:00.000Z",
        "2026-11-02T09:00:00.000Z",
        "1970-01-01T00:00:00.000Z",
        "9999-12-31T23:59:59.999Z",
    ] {
        let mut record = record("2026-10-01T08:00:00.000Z");
        record.last_seen = time(last_seen);
        let written = record
            .to_canonical()
            .unwrap_or_else(|error| panic!("{last_seen}: {error}"));
        assert_eq!(obm_evidence::parse(&written).expect("reads back"), record);
    }
}

#[test]
fn the_order_inside_one_window_is_required() {
    let cases: [(&str, Change); 4] = [
        ("stats.window_end", |s| {
            s.window_end = time("2026-11-02T09:59:59.999Z");
        }),
        ("stats.first", |s| {
            s.first = Some(time("2026-11-02T09:59:59.999Z"));
        }),
        ("stats.last", |s| {
            s.last = Some(time("2026-11-02T10:00:30.000Z"));
        }),
        ("stats.last", |s| {
            s.last = Some(time("2026-11-02T10:30:00.001Z"));
        }),
    ];
    for (location, change) in cases {
        let mut record = record("2026-10-01T08:00:00.000Z");
        change(record.stats.as_mut().expect("stats"));
        let error = record.to_canonical().expect_err(location);
        assert_eq!(error.rule(), Some(Rule::TimeOrder), "{location}");
        assert_eq!(error.location(), location);
    }
}

/// Each of the four comparisons of rule 26 has a vector that breaks that
/// comparison and nothing else, so a reader that leaves any one of them
/// out accepts a vector it must reject. A vector counts for a comparison
/// when it is the only one of the four it breaks, the manifest lists no
/// other rule for it, and moving one time to restore that comparison
/// makes the record valid.
#[test]
fn each_window_comparison_has_a_vector_that_breaks_only_it() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/evidence/vectors");
    let text = fs::read_to_string(dir.join("manifest.json")).expect("read the manifest");
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("the manifest is JSON");
    let mut covered = [false; 4];
    for entry in manifest["vectors"].as_array().expect("a vector list") {
        if entry["rule"].as_u64() != Some(26) {
            continue;
        }
        let file = entry["file"].as_str().expect("file");
        let bytes = fs::read_to_string(dir.join(file)).expect("read the vector");
        let error = obm_evidence::parse(bytes.as_bytes()).expect_err(file);
        assert_eq!(error.rule(), Some(Rule::TimeOrder), "{file}");
        let record: serde_json::Value = serde_json::from_str(&bytes).expect("JSON");
        let at = |key: &str| record["stats"][key].as_str();
        let start = at("window_start").expect("window_start");
        let end = at("window_end").expect("window_end");
        let (first, last) = (at("first"), at("last"));
        // Timestamps have one fixed form, so their text orders them.
        let broken = [
            start > end,
            first.is_some_and(|first| first < start),
            matches!((first, last), (Some(first), Some(last)) if first > last),
            last.is_some_and(|last| last > end),
        ];
        let count = broken.iter().filter(|broken| **broken).count();
        assert!(count >= 1, "{file} breaks no comparison of rule 26");
        let Some(index) = broken.iter().position(|broken| *broken) else {
            continue;
        };
        if count != 1 || !entry["also_breaks"].is_null() {
            continue;
        }
        let (key, value) = match index {
            0 => ("window_end", start),
            1 => ("first", start),
            2 => ("last", first.unwrap_or(start)),
            _ => ("last", end),
        };
        let old = at(key).expect("the time to move");
        let repaired = bytes.replace(
            &format!("\"{key}\":\"{old}\""),
            &format!("\"{key}\":\"{value}\""),
        );
        assert_ne!(repaired, bytes, "{file}");
        if obm_evidence::parse(repaired.as_bytes()).is_ok() {
            covered[index] = true;
        }
    }
    assert_eq!(
        covered, [true; 4],
        "window_start <= window_end, window_start <= first, first <= last, last <= window_end"
    );
}
