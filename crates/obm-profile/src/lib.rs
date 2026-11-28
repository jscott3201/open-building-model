//! The ontology profile pin for open-building-model.
//!
//! A profile is a named, versioned set of ontology assets. Each asset is
//! identified by its SHA-256 hash, not by an upstream version name: the pin
//! records the file name, the exact URL the bytes came from and the hash of
//! those bytes. The assets themselves are never part of this repository or
//! of this crate. They are fetched into a local cache (`cargo xtask
//! fetch-profile` in the repository) and checked against the pin.
//!
//! This crate holds the pin ([`PROFILE`]), a pure function that checks bytes
//! against a pin ([`verify`]) and the layout of the local cache ([`cache`]).
//! It does no I/O beyond reading one environment variable in
//! [`cache::cache_root`].
//!
//! The crate's build script checks any asset already present in the cache
//! and fails the build if one does not match its pin. It never touches the
//! network, and an absent asset is not an error at build time.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod cache;
mod pin;
mod verify;

pub use pin::{AssetPin, PROFILE, ProfilePin};
pub use verify::{Mismatch, sha256_hex, verify};
