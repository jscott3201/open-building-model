//! Checking bytes against a pin.
//!
//! This file is also compiled into the crate's build script and into the
//! repository's `xtask`, so it depends only on the standard library, `sha2`
//! and the sibling `pin` module.

use std::fmt;

use sha2::{Digest, Sha256};

use crate::pin::AssetPin;

/// Returns the SHA-256 of `bytes` as 64 lowercase hex digits.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push(char::from(HEX[usize::from(byte >> 4)]));
        hex.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    hex
}

/// Bytes that do not match the pin they were checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Mismatch {
    /// Name of the asset that was checked.
    pub name: &'static str,
    /// The SHA-256 the pin requires.
    pub expected: &'static str,
    /// The SHA-256 of the bytes that were given.
    pub actual: String,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SHA-256 mismatch for {}: the pin requires {}, the bytes hash to {}",
            self.name, self.expected, self.actual
        )
    }
}

impl std::error::Error for Mismatch {}

/// Checks that `bytes` are exactly the bytes `pin` describes.
///
/// The check is a comparison of SHA-256 hashes. The function is pure: it
/// reads nothing but its arguments.
///
/// # Errors
///
/// Returns a [`Mismatch`] carrying both hashes when the hash of `bytes` is
/// not the pinned one.
pub fn verify(pin: &AssetPin, bytes: &[u8]) -> Result<(), Mismatch> {
    let actual = sha256_hex(bytes);
    if actual == pin.sha256 {
        Ok(())
    } else {
        Err(Mismatch {
            name: pin.name,
            expected: pin.sha256,
            actual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{sha256_hex, verify};
    use crate::pin::AssetPin;

    /// A pin for the three bytes `abc`, whose SHA-256 is a published test
    /// vector.
    const ABC: AssetPin = AssetPin {
        name: "abc.bin",
        url: "https://example.invalid/abc.bin",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn sha256_hex_matches_published_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(sha256_hex(b"abc"), ABC.sha256);
    }

    #[test]
    fn matching_bytes_verify() {
        assert_eq!(verify(&ABC, b"abc"), Ok(()));
    }

    #[test]
    fn tampered_bytes_are_rejected() {
        let mismatch = verify(&ABC, b"abd").expect_err("one changed byte must not verify");
        assert_eq!(mismatch.name, "abc.bin");
        assert_eq!(mismatch.expected, ABC.sha256);
        assert_eq!(mismatch.actual, sha256_hex(b"abd"));
        assert_ne!(mismatch.actual, mismatch.expected);
    }

    #[test]
    fn truncated_and_extended_bytes_are_rejected() {
        assert!(verify(&ABC, b"ab").is_err());
        assert!(verify(&ABC, b"abc\n").is_err());
        assert!(verify(&ABC, b"").is_err());
    }

    #[test]
    fn an_uppercase_pin_does_not_verify() {
        let upper = AssetPin {
            sha256: "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
            ..ABC
        };
        assert!(verify(&upper, b"abc").is_err());
    }

    #[test]
    fn mismatch_message_names_the_asset_and_both_hashes() {
        let message = verify(&ABC, b"abd")
            .expect_err("must not verify")
            .to_string();
        assert!(message.contains("abc.bin"));
        assert!(message.contains(ABC.sha256));
        assert!(message.contains(&sha256_hex(b"abd")));
    }
}
