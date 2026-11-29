//! The evidence record of open-building-model.
//!
//! An evidence record describes one object discovered on a building
//! network, such as a BACnet object or a Modbus register, exactly as the
//! source offered it. The format is specified in `spec/evidence/README.md`
//! in the repository, with test vectors beside it. This crate implements
//! format 1.0:
//!
//! - [`parse`] reads a record. It accepts only the canonical encoding and
//!   checks every rule of the specification, so a record it returns is
//!   valid.
//! - [`Record::to_canonical`] writes a record in the canonical encoding,
//!   after checking it.
//! - [`Record::digest`] and [`digest`] give the record's digest,
//!   `obm:evidence1:` and the SHA-256 of the canonical bytes.
//!
//! Every failure is an [`Error`]. A record that is not valid gives the
//! numbered [`Rule`] it breaks; a record this crate may not write (one of a
//! later minor version that was changed after it was read) gives a refusal
//! with no rule. No input makes the parser panic.
//!
//! ```
//! use obm_evidence::{Rule, parse};
//!
//! let bytes = br#"{"first_seen":"2026-11-02T09:15:00.000Z","format":"obm-evidence/1.0","last_seen":"2026-11-02T09:15:00.000Z","point_id":"pt_01jd3x4q8v2n6m5r7t9w0y1z2a","source":{"device_instance":1201,"kind":"bacnet","mac":"0a","object_instance":3,"object_type":0}}"#;
//! let record = parse(bytes)?;
//! assert_eq!(record.to_canonical()?, bytes);
//!
//! let spaced = br#"{"first_seen": "2026-11-02T09:15:00.000Z"}"#;
//! assert_eq!(parse(spaced).unwrap_err().rule(), Some(Rule::Whitespace));
//! # Ok::<(), obm_evidence::Error>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod decode;
mod encode;
mod error;
mod json;
mod model;
mod number;
mod syntax;
mod text;

use sha2::{Digest, Sha256};

pub use error::{Error, Rule};
pub use json::{
    MAX_DEPTH, MAX_ITEMS, MAX_KEY_BYTES, MAX_MEMBERS, MAX_RECORD_BYTES, MAX_STRING_BYTES, Value,
};
pub use model::{
    BacnetDevice, BacnetSource, Basis, DataType, Extra, Failure, Flagged, HistogramEntry,
    ModbusDevice, ModbusSource, Order, OtherSource, Outcome, Properties, Reading, Reason, Record,
    RegisterKind, RegisterMap, Source, Stats,
};
pub use syntax::{Format, PointId, Timestamp};
pub use text::Text;

/// The minor version of format 1 that this crate implements. Unknown
/// fields are an error in records of this minor version or lower, and are
/// preserved in records of a later one.
pub const READER_MINOR: u16 = Format::CURRENT.minor;

/// The prefix of a digest.
pub const DIGEST_PREFIX: &str = "obm:evidence1:";

/// Reads and checks a record in the canonical encoding.
///
/// A record of a later minor version keeps the bytes it was read from, so
/// that [`Record::to_canonical`] can refuse to write it back changed.
///
/// The length is checked first (rule 1), which costs nothing here, but by
/// then the caller has the whole input in memory. A caller that reads from
/// a network or a file caps what it reads at [`MAX_RECORD_BYTES`] + 1
/// bytes: one byte over the limit is enough to know the record is too
/// large.
pub fn parse(bytes: &[u8]) -> Result<Record, Error> {
    let members = json::parse(bytes)?;
    let mut record = decode::record(members, READER_MINOR)?;
    if record.format.minor > READER_MINOR {
        record.received.0 = Some(bytes.to_vec());
    }
    Ok(record)
}

/// Returns the canonical text of a number (specification section 10.3),
/// or `None` if it is not finite.
///
/// ```
/// use obm_evidence::canonical_number;
///
/// assert_eq!(canonical_number(2f64.powi(-24)).as_deref(), Some("5.960464477539063e-8"));
/// assert_eq!(canonical_number(-0.0).as_deref(), Some("0"));
/// ```
pub fn canonical_number(value: f64) -> Option<String> {
    number::format(value)
}

/// Returns the digest of canonical record bytes: `obm:evidence1:` and the
/// SHA-256 of the bytes as 64 lower-case hex digits. It does not check the
/// bytes; call [`parse`] first, or use [`Record::digest`].
pub fn digest(canonical: &[u8]) -> String {
    let hash = Sha256::digest(canonical);
    format!("{DIGEST_PREFIX}{}", syntax::to_hex(&hash))
}

impl Record {
    /// Writes the record in the canonical encoding.
    ///
    /// The bytes are checked by reading them back with [`parse`], so this
    /// fails with the rule a record breaks, for example a NaN statistic or
    /// a text over its bound, and never returns bytes another reader would
    /// reject.
    ///
    /// A record of a minor version later than [`READER_MINOR`] is written
    /// only if it is unchanged since it was read: this reader does not know
    /// what the fields it preserved mean, so it may not edit the record
    /// (specification section 2). Such a record that was not read, but
    /// built, is refused too: a writer does not claim a minor version it
    /// does not implement. Both refusals are errors with no rule.
    pub fn to_canonical(&self) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        json::write(&encode::record(self), &mut out)?;
        // The guard follows where the record came from, not what its
        // `format` now says: a record read from bytes of a later minor
        // version is written back only as those bytes, even if its
        // version has since been edited.
        match &self.received.0 {
            Some(received) if *received != out => {
                return Err(Error::refusal(
                    "format",
                    "a record of a later minor version is written back only unchanged",
                ));
            }
            None if self.format.minor > READER_MINOR => {
                return Err(Error::refusal(
                    "format",
                    "a writer does not claim a minor version it does not implement",
                ));
            }
            _ => {}
        }
        parse(&out)?;
        Ok(out)
    }

    /// The record's digest, over its canonical bytes.
    pub fn digest(&self) -> Result<String, Error> {
        Ok(digest(&self.to_canonical()?))
    }
}
