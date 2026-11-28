//! The profile pin: which assets make up the profile, where each came from
//! and the SHA-256 of its bytes.
//!
//! This file is also compiled into the crate's build script and into the
//! repository's `xtask`, so it must not depend on anything outside the
//! standard library.

/// One pinned asset of a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct AssetPin {
    /// File name of the asset, also its name in the local cache.
    pub name: &'static str,
    /// The exact URL the pinned bytes were downloaded from.
    pub url: &'static str,
    /// SHA-256 of the asset's bytes, as 64 lowercase hex digits.
    pub sha256: &'static str,
}

impl AssetPin {
    /// Makes a pin from a file name, the URL the bytes came from and the
    /// SHA-256 of the bytes as 64 lowercase hex digits.
    #[must_use]
    pub const fn new(name: &'static str, url: &'static str, sha256: &'static str) -> Self {
        Self { name, url, sha256 }
    }
}

/// A named, versioned set of pinned assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProfilePin {
    /// Identifier of the profile.
    pub profile_id: &'static str,
    /// Version of the profile. It changes whenever the set of assets or any
    /// hash changes.
    pub profile_version: &'static str,
    /// The assets of the profile.
    pub assets: &'static [AssetPin],
}

impl ProfilePin {
    /// Makes a profile pin from its identifier, its version and its assets.
    #[must_use]
    pub const fn new(
        profile_id: &'static str,
        profile_version: &'static str,
        assets: &'static [AssetPin],
    ) -> Self {
        Self {
            profile_id,
            profile_version,
            assets,
        }
    }

    /// Returns the pin of the asset with the given file name, if the profile
    /// has one.
    #[must_use]
    pub fn asset(&self, name: &str) -> Option<&'static AssetPin> {
        self.assets.iter().find(|asset| asset.name == name)
    }
}

/// The profile this workspace is built against.
///
/// The three assets are the Brick 1.5.0 release files. The hashes were
/// computed on 2026-11-28 from the files downloaded from the URLs below.
pub const PROFILE: ProfilePin = ProfilePin {
    profile_id: "obm-profile",
    profile_version: "0.1.0",
    assets: &[
        AssetPin {
            name: "Brick.ttl",
            url: "https://github.com/BrickSchema/Brick/releases/download/v1.5.0/Brick.ttl",
            sha256: "f665c93e5426a66257a8f34173ceb87a4674b9b15286e0390a5a61cfb905f8a9",
        },
        AssetPin {
            name: "Brick+imports.ttl",
            url: "https://github.com/BrickSchema/Brick/releases/download/v1.5.0/Brick%2Bimports.ttl",
            sha256: "e906efcf337d51adf33307eae7456c31f54d58b450c6b15529eec83743eddf08",
        },
        AssetPin {
            name: "Brick+extensions.ttl",
            url: "https://github.com/BrickSchema/Brick/releases/download/v1.5.0/Brick%2Bextensions.ttl",
            sha256: "4d3eaee871e79f94c23563790648eb5b398152767dc97feb688ca0778e971a11",
        },
    ],
};

#[cfg(test)]
mod tests {
    use super::PROFILE;

    #[test]
    fn profile_identity_is_as_decided() {
        assert_eq!(PROFILE.profile_id, "obm-profile");
        assert_eq!(PROFILE.profile_version, "0.1.0");
    }

    #[test]
    fn every_hash_is_64_lowercase_hex_digits() {
        for asset in PROFILE.assets {
            assert_eq!(asset.sha256.len(), 64, "{}", asset.name);
            assert!(
                asset
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{}",
                asset.name
            );
        }
    }

    #[test]
    fn asset_names_are_unique_plain_file_names() {
        for (index, asset) in PROFILE.assets.iter().enumerate() {
            assert!(!asset.name.is_empty());
            assert!(!asset.name.contains(['/', '\\']), "{}", asset.name);
            assert_ne!(asset.name, "..");
            assert!(
                PROFILE.assets[..index]
                    .iter()
                    .all(|other| other.name != asset.name),
                "duplicate asset name {}",
                asset.name
            );
        }
    }

    #[test]
    fn every_url_is_https() {
        for asset in PROFILE.assets {
            assert!(asset.url.starts_with("https://"), "{}", asset.name);
        }
    }

    #[test]
    fn asset_lookup_finds_pinned_names_only() {
        let first = &PROFILE.assets[0];
        assert_eq!(PROFILE.asset(first.name), Some(first));
        assert_eq!(PROFILE.asset("not-pinned"), None);
    }
}
