//! `cargo xtask fetch-profile`: download the pinned profile assets into the
//! local cache and verify each one.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use ureq::Agent;

use crate::cache;
use crate::pin::{AssetPin, PROFILE};
use crate::verify::verify;

/// Upper bound on the size of one downloaded asset.
const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;

/// Upper bound on the time one download may take, from the first connection
/// to the last byte of the body.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// What happened to one asset.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The cached file already matched its pin; nothing was downloaded.
    AlreadyCached,
    /// The asset was downloaded, matched its pin and was written.
    Downloaded,
    /// The cached file did not match its pin and was replaced by a download
    /// that does.
    Replaced,
}

/// Fetches every asset of the pinned profile into the cache.
///
/// Every asset is attempted. The result is an error if any asset could not
/// be fetched or did not match its pin.
pub fn fetch_profile(workspace_root: &Path) -> Result<(), String> {
    let cache_root = cache::cache_root(workspace_root);
    println!(
        "profile {} {} -> {}",
        PROFILE.profile_id,
        PROFILE.profile_version,
        cache::profile_dir(&cache_root, &PROFILE).display()
    );
    let agent = agent();
    let mut failures = 0_usize;
    for asset in PROFILE.assets {
        let path = cache::asset_path(&cache_root, &PROFILE, asset);
        match fetch_asset(asset, &path, |url| download(&agent, url)) {
            Ok(outcome) => {
                let note = match outcome {
                    Outcome::AlreadyCached => "ok (cached)",
                    Outcome::Downloaded => "ok (downloaded)",
                    Outcome::Replaced => "ok (replaced a cached file that did not match)",
                };
                println!("  {}  sha256 {}  {note}", asset.name, asset.sha256);
            }
            Err(message) => {
                failures += 1;
                eprintln!("  {}  FAILED: {message}", asset.name);
            }
        }
    }
    if failures == 0 {
        Ok(())
    } else {
        Err(format!(
            "{failures} of {} profile assets failed",
            PROFILE.assets.len()
        ))
    }
}

/// Makes sure the file at `path` holds the bytes `asset` pins.
///
/// A cached file that matches is left alone. Otherwise the asset is obtained
/// with `download`, verified in memory and only then written, so a download
/// that does not match its pin never reaches the cache.
fn fetch_asset(
    asset: &AssetPin,
    path: &Path,
    download: impl FnOnce(&str) -> Result<Vec<u8>, String>,
) -> Result<Outcome, String> {
    let had_bad_cache = match fs::read(path) {
        Ok(bytes) => {
            if verify(asset, &bytes).is_ok() {
                return Ok(Outcome::AlreadyCached);
            }
            true
        }
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };

    let bytes = download(asset.url).map_err(|error| format!("{}: {error}", asset.url))?;
    verify(asset, &bytes).map_err(|mismatch| format!("{mismatch} (from {})", asset.url))?;

    let dir = path
        .parent()
        .ok_or_else(|| format!("{} has no parent folder", path.display()))?;
    fs::create_dir_all(dir).map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    // The name carries the process id so that two fetches running at once do
    // not write the same partial file.
    let partial = dir.join(format!("{}.{}.part", asset.name, std::process::id()));
    let written = fs::write(&partial, &bytes)
        .map_err(|error| format!("cannot write {}: {error}", partial.display()))
        .and_then(|()| {
            fs::rename(&partial, path)
                .map_err(|error| format!("cannot move into place {}: {error}", path.display()))
        });
    if let Err(message) = written {
        // Best effort: the partial file may not exist, and the error that
        // matters is the one already in hand.
        let _ = fs::remove_file(&partial);
        return Err(message);
    }

    Ok(if had_bad_cache {
        Outcome::Replaced
    } else {
        Outcome::Downloaded
    })
}

/// Makes the HTTP agent: HTTPS only, with one time limit over the whole of
/// each request, redirects and body included.
fn agent() -> Agent {
    Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build()
        .new_agent()
}

/// Downloads `url` over HTTPS and returns the response body.
fn download(agent: &Agent, url: &str) -> Result<Vec<u8>, String> {
    let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_ASSET_BYTES)
        .read_to_vec()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::{Outcome, fetch_asset};
    use crate::pin::AssetPin;

    /// A pin for the three bytes `abc`, whose SHA-256 is a published test
    /// vector.
    const ABC: AssetPin = AssetPin {
        name: "abc.bin",
        url: "https://example.invalid/abc.bin",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    /// A fresh, empty folder for one test.
    fn scratch(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("obm-xtask-fetch-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch folder");
        dir
    }

    fn no_download(_: &str) -> Result<Vec<u8>, String> {
        panic!("the asset must not be downloaded");
    }

    #[test]
    fn a_matching_download_is_written() {
        let dir = scratch("matching-download");
        let path = dir.join("profile").join(ABC.name);
        let outcome = fetch_asset(&ABC, &path, |url| {
            assert_eq!(url, ABC.url);
            Ok(b"abc".to_vec())
        });
        assert_eq!(outcome, Ok(Outcome::Downloaded));
        assert_eq!(fs::read(&path).expect("read asset"), b"abc");
        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn a_tampered_download_fails_and_is_not_written() {
        let dir = scratch("tampered-download");
        let path = dir.join(ABC.name);
        let error = fetch_asset(&ABC, &path, |_| Ok(b"abd".to_vec()))
            .expect_err("a download that does not match must fail");
        assert!(error.contains("SHA-256 mismatch"), "{error}");
        assert_eq!(
            fs::read_dir(&dir).expect("list scratch folder").count(),
            0,
            "nothing may be left in the cache"
        );
        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn a_matching_cached_file_is_not_downloaded_again() {
        let dir = scratch("cached");
        let path = dir.join(ABC.name);
        fs::write(&path, b"abc").expect("write cached asset");
        assert_eq!(
            fetch_asset(&ABC, &path, no_download),
            Ok(Outcome::AlreadyCached)
        );
        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn a_tampered_cached_file_is_replaced_by_a_matching_download() {
        let dir = scratch("replace");
        let path = dir.join(ABC.name);
        fs::write(&path, b"abd").expect("write tampered asset");
        assert_eq!(
            fetch_asset(&ABC, &path, |_| Ok(b"abc".to_vec())),
            Ok(Outcome::Replaced)
        );
        assert_eq!(fs::read(&path).expect("read asset"), b"abc");
        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn a_tampered_cached_file_stays_when_the_download_is_also_wrong() {
        let dir = scratch("both-wrong");
        let path = dir.join(ABC.name);
        fs::write(&path, b"abd").expect("write tampered asset");
        assert!(fetch_asset(&ABC, &path, |_| Ok(b"abe".to_vec())).is_err());
        assert_eq!(fs::read(&path).expect("read asset"), b"abd");
        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn a_failed_download_is_reported_with_its_url() {
        let dir = scratch("download-error");
        let path = dir.join(ABC.name);
        let error = fetch_asset(&ABC, &path, |_| Err("connection refused".to_owned()))
            .expect_err("a failed download must fail");
        assert!(error.contains(ABC.url), "{error}");
        assert!(error.contains("connection refused"), "{error}");
        fs::remove_dir_all(dir).expect("remove scratch folder");
    }
}
