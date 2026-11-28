//! Repository tasks for open-building-model, run as `cargo xtask <task>`.
//!
//! - `fetch-profile` downloads each pinned profile asset into the local,
//!   git-ignored cache and checks it against its SHA-256 pin.
//! - `check-repo` fails if git tracks an ontology or standards file, or if a
//!   crate manifest does not carry the repository's licence expression.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod fetch;
mod repo;

// The pin, the verify function and the cache layout are compiled in from the
// `obm-profile` sources instead of through a dependency on the crate. The
// crate's build script fails when a cached asset does not match its pin, and
// this tool is what repairs the cache, so it must build in that state.
#[allow(
    dead_code,
    reason = "shared with obm-profile; this tool uses part of it"
)]
#[path = "../../crates/obm-profile/src/cache.rs"]
mod cache;
#[allow(
    dead_code,
    reason = "shared with obm-profile; this tool uses part of it"
)]
#[path = "../../crates/obm-profile/src/pin.rs"]
mod pin;
#[allow(
    dead_code,
    reason = "shared with obm-profile; this tool uses part of it"
)]
#[path = "../../crates/obm-profile/src/verify.rs"]
mod verify;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage: cargo xtask <task>

tasks:
  fetch-profile   download the pinned profile assets into the local cache and
                  verify each against its SHA-256 pin
  check-repo      fail if git tracks an ontology or standards file, or if a
                  crate manifest lacks the licence expression";

/// Returns the workspace root, the parent of this crate's folder.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let task = args.next();
    if args.next().is_some() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let root = workspace_root();
    let result = match task.as_deref() {
        Some("fetch-profile") => fetch::fetch_profile(&root),
        Some("check-repo") => repo::check_repo(&root),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
