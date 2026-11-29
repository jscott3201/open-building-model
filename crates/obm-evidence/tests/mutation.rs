//! A fuzz-style test: mutated vectors never make the parser panic, and any
//! input it accepts is already canonical, so it is written back byte for
//! byte.

use std::fs;
use std::path::PathBuf;

use obm_evidence::parse;

/// A small deterministic generator (xorshift64), so a failure repeats.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).unwrap_or(1)).unwrap_or(0)
    }
}

/// Bytes worth inserting: JSON punctuation, digits, escapes, controls,
/// multi-byte and invalid UTF-8.
const INTERESTING: &[&[u8]] = &[
    b"{",
    b"}",
    b"[",
    b"]",
    b"\"",
    b":",
    b",",
    b" ",
    b"\\",
    b"\\u0000",
    b"\\ud800",
    b"0",
    b"-",
    b"1e400",
    b"-0",
    b".5",
    b"e",
    b"null",
    b"true",
    b"\x00",
    b"\x1b",
    b"\x7f",
    b"\xc2\x85",
    b"\xff",
    b"\xe2\x80\xae",
    b"\xf0\x9f\x8c\xa1",
    b"\"x\":1",
    b"{\"a\":{\"b\":[[[[[[[1]]]]]]]}}",
];

fn mutate(rng: &mut Rng, input: &[u8]) -> Vec<u8> {
    let mut out = input.to_vec();
    for _ in 0..=rng.below(3) {
        let at = rng.below(out.len() + 1);
        match rng.below(6) {
            0 if !out.is_empty() => {
                let index = at.min(out.len() - 1);
                out[index] ^= 1 << rng.below(8);
            }
            1 if at < out.len() => {
                let end = (at + 1 + rng.below(8)).min(out.len());
                out.drain(at..end);
            }
            2 => {
                let piece = INTERESTING[rng.below(INTERESTING.len())];
                out.splice(at..at, piece.iter().copied());
            }
            3 => out.truncate(at),
            4 if at < out.len() => {
                let byte = out[at];
                out.insert(at, byte);
            }
            _ => {
                let other = rng.below(out.len() + 1);
                let (low, high) = (at.min(other), at.max(other));
                out[low..high].reverse();
            }
        }
    }
    out
}

#[test]
fn mutated_vectors_never_panic_and_accepted_input_is_canonical() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/evidence/vectors");
    // The seeds are the vectors the manifest lists, not whatever the folder
    // holds, so a file git ignores cannot change them.
    let text = fs::read_to_string(dir.join("manifest.json")).expect("read the manifest");
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("the manifest is JSON");
    let mut seeds = Vec::new();
    for entry in manifest["vectors"].as_array().expect("a vector list") {
        let file = entry["file"].as_str().expect("file");
        seeds.push(fs::read(dir.join(file)).expect("read vector"));
    }
    seeds.sort();
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut accepted = 0usize;
    for round in 0..40_000 {
        let seed = &seeds[round % seeds.len()];
        let input = mutate(&mut rng, seed);
        if let Ok(record) = parse(&input) {
            accepted += 1;
            let written = record.to_canonical().expect("an accepted record writes");
            assert_eq!(written, input, "accepted input was not canonical");
        }
    }
    // Some mutations (inside a name, say) keep a record valid.
    assert!(accepted > 0);
}
