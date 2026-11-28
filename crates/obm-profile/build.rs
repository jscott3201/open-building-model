//! Build script: fails the build when a cached profile asset does not match
//! its pin.
//!
//! It reads only the local cache. It never touches the network, and an
//! asset that is absent from the cache is not checked and is not an error
//! here: fetching is `cargo xtask fetch-profile` in the open-building-model
//! repository.
//!
//! The script reruns when the cache folder changes, not on every build, and
//! it says nothing about the bytes a program reads at run time.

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

    // Watch only a folder that exists. Cargo treats a watched path that does
    // not exist as always changed, which would rebuild this crate and all
    // that depends on it on every invocation. Cargo scans a watched folder,
    // so watching the profile folder covers every asset in it, and watching
    // the cache root covers the profile folder appearing. The default cache
    // root is tracked in the repository, so it always exists there. When
    // `OBM_PROFILE_CACHE` names a folder that does not exist, nothing is
    // watched, and a cache created there later is not noticed until this
    // script next runs for another reason. Assets fetched in the meantime
    // are verified by the fetch itself.
    let profile_dir = cache::profile_dir(&cache_root, &pin::PROFILE);
    if profile_dir.is_dir() {
        println!("cargo::rerun-if-changed={}", profile_dir.display());
    } else if cache_root.is_dir() {
        println!("cargo::rerun-if-changed={}", cache_root.display());
    }

    let mut failed = false;
    for asset in pin::PROFILE.assets {
        let path = cache::asset_path(&cache_root, &pin::PROFILE, asset);
        match fs::read(&path) {
            Ok(bytes) => {
                if let Err(mismatch) = verify::verify(asset, &bytes) {
                    failed = true;
                    println!(
                        "cargo::error={mismatch} (cached at {}). Delete the file, or run \
                         `cargo xtask fetch-profile` in the open-building-model repository \
                         to replace it.",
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
