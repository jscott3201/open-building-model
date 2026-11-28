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
//! against a pin ([`verify()`]) and the layout of the local cache
//! ([`cache`]). It does no I/O beyond reading one environment variable in
//! [`cache::cache_root`].
//!
//! # Verify the bytes you use
//!
//! Code that reads an asset must call [`verify()`] on the exact bytes it is
//! about to use, every time it loads them. That call is the guarantee.
//!
//! ```
//! use obm_profile::{AssetPin, verify};
//!
//! let pin = AssetPin::new(
//!     "abc.bin",
//!     "https://example.invalid/abc.bin",
//!     "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
//! );
//! assert!(verify(&pin, b"abc").is_ok());
//! assert!(verify(&pin, b"abd").is_err());
//! ```
//!
//! # What the build-time check covers
//!
//! The crate's build script checks the assets present in one cache folder
//! and fails the build if one does not match its pin. It never touches the
//! network. It is a convenience for work in the open-building-model
//! repository, not a guarantee for programs that depend on this crate:
//!
//! - It looks in one place only: the folder named by `OBM_PROFILE_CACHE`,
//!   or else `.obm-cache` at the root of the checkout this crate was built
//!   from. When the crate is a git dependency of another workspace, that
//!   checkout is cargo's copy, not the consumer's workspace, so set
//!   `OBM_PROFILE_CACHE` to an absolute path to have the check look at a
//!   consumer's cache. A relative value is resolved against that checkout's
//!   root.
//! - An asset that has not been fetched is not checked and is not an error.
//! - It runs when cargo reruns the build script, which is when the cache
//!   folder or the pin changes. It does not run on every build and it never
//!   runs at run time, so it says nothing about a file changed afterwards or
//!   read from anywhere else.
//! - The script can only watch a folder that exists when it runs. The
//!   default `.obm-cache` folder is tracked (empty) in the repository, so
//!   it always exists and assets fetched into it later are noticed. The one
//!   remaining limit is `OBM_PROFILE_CACHE` naming a folder that does not
//!   exist yet: a cache created there after a build is not noticed until
//!   the script next runs, which is after a change to the pin or to
//!   `OBM_PROFILE_CACHE`, or after `cargo clean -p obm-profile`. Create the
//!   folder before the first build to avoid this.
//!
//! The guarantee is the call to [`verify()`] at run time, on the bytes
//! used.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod cache;
mod pin;
mod verify;

pub use pin::{AssetPin, PROFILE, ProfilePin};
pub use verify::{Mismatch, sha256_hex, verify};
