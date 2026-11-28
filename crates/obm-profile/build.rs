//! Build script: fails the build when a cached profile asset does not match
//! its pin.
//!
//! It reads only the local cache. It never touches the network, and an
//! asset that is absent from the cache is not an error here: fetching is
//! `cargo xtask fetch-profile`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::ExitCode;

#[allow(
    dead_code,
    reason = "shared with the library; the build script uses part of it"
)]
#[path = "src/cache.rs"]
mod cache;
#[allow(
    dead_code,
    reason = "shared with the library; the build script uses part of it"
)]
#[path = "src/pin.rs"]
mod pin;
#[allow(
    dead_code,
    reason = "shared with the library; the build script uses part of it"
)]
#[path = "src/verify.rs"]
mod verify;

fn main() -> ExitCode {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/cache.rs");
    println!("cargo::rerun-if-changed=src/pin.rs");
    println!("cargo::rerun-if-changed=src/verify.rs");
    println!("cargo::rerun-if-env-changed={}", cache::CACHE_ENV_VAR);

    let Some(manifest_dir) = env::var_os("CARGO_MANIFEST_DIR") else {
        println!("cargo::error=CARGO_MANIFEST_DIR is not set");
        return ExitCode::FAILURE;
    };
    // In this repository the crate lives at `crates/obm-profile`.
    let workspace_root = PathBuf::from(manifest_dir).join("..").join("..");
    let cache_root = cache::cache_root(&workspace_root);

    let mut failed = false;
    for asset in pin::PROFILE.assets {
        let path = cache::asset_path(&cache_root, &pin::PROFILE, asset);
        // A path that does not exist yet makes cargo rerun this script on
        // every build, which is what lets it notice the asset appearing.
        println!("cargo::rerun-if-changed={}", path.display());
        match fs::read(&path) {
            Ok(bytes) => {
                if let Err(mismatch) = verify::verify(asset, &bytes) {
                    failed = true;
                    println!(
                        "cargo::error={mismatch} (cached at {}). Delete the file or run \
                         `cargo xtask fetch-profile` to replace it.",
                        path.display()
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                failed = true;
                println!(
                    "cargo::error=cannot read cached profile asset {}: {error}",
                    path.display()
                );
            }
        }
    }

    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
