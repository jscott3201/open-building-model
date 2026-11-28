//! Where fetched profile assets live on disk.
//!
//! The cache is a folder outside version control. Each asset is stored at
//! `<cache root>/<profile_id>-<profile_version>/<asset name>`.
//!
//! This file is also compiled into the crate's build script and into the
//! repository's `xtask`, so it depends only on the standard library and the
//! sibling `pin` module.

use std::env;
use std::path::{Path, PathBuf};

use crate::pin::{AssetPin, ProfilePin};

/// Environment variable that, when set and not empty, names the cache root
/// instead of the default folder in the workspace.
pub const CACHE_ENV_VAR: &str = "OBM_PROFILE_CACHE";

/// Name of the default cache folder, directly under the workspace root. It
/// is listed in `.gitignore`.
pub const CACHE_DIR_NAME: &str = ".obm-cache";

/// Returns the cache root: the value of [`CACHE_ENV_VAR`] when it is set and
/// not empty, otherwise [`CACHE_DIR_NAME`] under `workspace_root`.
#[must_use]
pub fn cache_root(workspace_root: &Path) -> PathBuf {
    match env::var_os(CACHE_ENV_VAR) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => workspace_root.join(CACHE_DIR_NAME),
    }
}

/// Returns the folder under `cache_root` that holds the assets of `profile`.
#[must_use]
pub fn profile_dir(cache_root: &Path, profile: &ProfilePin) -> PathBuf {
    cache_root.join(format!(
        "{}-{}",
        profile.profile_id, profile.profile_version
    ))
}

/// Returns the path under `cache_root` where `asset` of `profile` is stored.
#[must_use]
pub fn asset_path(cache_root: &Path, profile: &ProfilePin, asset: &AssetPin) -> PathBuf {
    profile_dir(cache_root, profile).join(asset.name)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{asset_path, profile_dir};
    use crate::pin::{AssetPin, ProfilePin};

    const ASSET: AssetPin = AssetPin {
        name: "a+b.bin",
        url: "https://example.invalid/a%2Bb.bin",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    const PROFILE: ProfilePin = ProfilePin {
        profile_id: "test-profile",
        profile_version: "1.2.3",
        assets: &[ASSET],
    };

    #[test]
    fn assets_are_stored_by_profile_identity_then_name() {
        let root = Path::new("cache");
        assert_eq!(
            profile_dir(root, &PROFILE),
            Path::new("cache/test-profile-1.2.3")
        );
        assert_eq!(
            asset_path(root, &PROFILE, &ASSET),
            Path::new("cache/test-profile-1.2.3/a+b.bin")
        );
    }
}
