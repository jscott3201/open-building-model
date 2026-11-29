//! Clippy and rustfmt run with their default settings.
//!
//! Both tools look for a configuration file in the folder of the code and
//! then in every folder above it, and use the first one they find:
//! `clippy.toml` or `.clippy.toml`, `rustfmt.toml` or `.rustfmt.toml`. A
//! file there can raise a lint threshold or switch formatting off
//! (`disable_all_formatting`), and one in a folder above the repository
//! would do so for a local run without anyone seeing it. So the repository
//! root holds a `clippy.toml` and a `rustfmt.toml` with no settings in them,
//! which stops the search there, and no other configuration file of either
//! tool may exist anywhere in the repository. Comments and blank lines are
//! allowed, to say why the files are there.
//!
//! The toolchain is chosen the same way: rustup reads the first
//! `rust-toolchain.toml` or `rust-toolchain` in the current folder or a
//! folder above it, so the only one allowed is `rust-toolchain.toml` at the
//! root.
//!
//! The tools read these files from the disk whether git ignores them or
//! not, so a file git ignores (through `.gitignore`, `.git/info/exclude` or
//! a global ignore file) fails as well.
//!
//! `CLIPPY_CONF_DIR`, which points clippy elsewhere, is removed from the
//! environment of every cargo command the gate runs.

use crate::tree::{Finding, Tree, file_name};

/// The configuration files that must sit, empty, at the root.
pub const ROOT_FILES: &[&str] = &["clippy.toml", "rustfmt.toml"];

/// Every file name either tool reads its configuration from.
const NAMES: &[&str] = &[
    "clippy.toml",
    ".clippy.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
];

/// The file names rustup reads a toolchain from.
const TOOLCHAIN_NAMES: &[&str] = &["rust-toolchain.toml", "rust-toolchain"];

/// The one toolchain file allowed.
const TOOLCHAIN: &str = "rust-toolchain.toml";

/// Whether `path` is a file this check is about.
fn watched(path: &str) -> bool {
    let name = file_name(path);
    NAMES.contains(&name) || TOOLCHAIN_NAMES.contains(&name)
}

/// Runs the check over the tree.
pub fn check(tree: &Tree) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for name in ROOT_FILES {
        if !tree.has(name) {
            findings.push(Finding::file(
                name,
                "is missing: it must exist, with no settings, so that the tool does not take \
                 its settings from a folder above the repository",
            ));
        }
    }
    for path in tree.hidden(&watched)? {
        findings.push(Finding::file(
            &path,
            "git ignores this file, but clippy, rustfmt or rustup still reads it and it would \
             change what the gate checks; delete it or move it out of the repository",
        ));
    }
    for path in tree.files() {
        if TOOLCHAIN_NAMES.contains(&file_name(path)) && path != TOOLCHAIN {
            findings.push(Finding::file(
                path,
                "the only toolchain file allowed is `rust-toolchain.toml` at the root: this one \
                 would pick another toolchain for the code below it",
            ));
        }
        if !NAMES.contains(&file_name(path)) {
            continue;
        }
        if !ROOT_FILES.contains(&path.as_str()) {
            findings.push(Finding::file(
                path,
                "no clippy or rustfmt configuration is allowed except the empty `clippy.toml` \
                 and `rustfmt.toml` at the root: a setting here would change what the gate \
                 checks",
            ));
            continue;
        }
        let text = tree.read(path)?;
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                findings.push(Finding::line(
                    path,
                    index + 1,
                    "holds a setting; this file must stay empty (comments only), so that the \
                     tool runs with its defaults",
                ));
            }
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fixture::{Fixture, isolated_git, this_repository};

    fn findings(fixture: &Fixture) -> Vec<String> {
        check(&fixture.tree())
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    const NONE: [&str; 0] = [];
    const COMMENT: &str = "# Empty on purpose.\n\n";

    fn clean() -> Fixture {
        Fixture::new()
            .file("clippy.toml", COMMENT)
            .file("rustfmt.toml", "")
    }

    #[test]
    fn this_repository_passes() {
        assert_eq!(check(&this_repository()).unwrap(), []);
    }

    #[test]
    fn empty_files_at_the_root_pass() {
        assert_eq!(findings(&clean()), NONE);
    }

    #[test]
    fn a_missing_root_file_fails() {
        let fixture = Fixture::new().file("clippy.toml", "");
        assert_eq!(
            findings(&fixture),
            [
                "rustfmt.toml: is missing: it must exist, with no settings, so that the tool does \
              not take its settings from a folder above the repository"
            ]
        );
    }

    #[test]
    fn a_setting_in_a_root_file_fails() {
        let fixture = clean()
            .file("clippy.toml", "# why\ntoo-many-arguments-threshold = 99\n")
            .file("rustfmt.toml", "  disable_all_formatting = true\n");
        assert_eq!(
            findings(&fixture),
            [
                "clippy.toml:2: holds a setting; this file must stay empty (comments only), so \
                 that the tool runs with its defaults",
                "rustfmt.toml:1: holds a setting; this file must stay empty (comments only), so \
                 that the tool runs with its defaults",
            ]
        );
    }

    #[test]
    fn a_toolchain_file_other_than_the_root_one_fails() {
        let fixture = clean()
            .file("rust-toolchain.toml", "[toolchain]\nchannel = \"1.0.0\"\n")
            .file("rust-toolchain", "1.0.0\n")
            .file("crates/a/rust-toolchain.toml", "");
        let message = "the only toolchain file allowed is `rust-toolchain.toml` at the root: this \
                       one would pick another toolchain for the code below it";
        assert_eq!(
            findings(&fixture),
            [
                format!("crates/a/rust-toolchain.toml: {message}"),
                format!("rust-toolchain: {message}"),
            ]
        );
    }

    #[test]
    fn a_config_file_git_ignores_fails() {
        let fixture = clean()
            .file(".gitignore", "/crates/a/clippy.toml\n")
            .file(
                "crates/a/clippy.toml",
                "too-many-arguments-threshold = 99\n",
            )
            .file("crates/b/rustfmt.toml", "disable_all_formatting = true\n")
            .file("crates/b/rust-toolchain", "1.0.0\n")
            .file("target/x/clippy.toml", "");
        fixture.git(&["init", "--quiet"]);
        std::fs::write(
            fixture.root().join(".git/info/exclude"),
            "/crates/b/\n/target/\n",
        )
        .unwrap();
        let tree = Tree::from_git(fixture.root(), &|| isolated_git(fixture.root())).unwrap();
        let found: Vec<String> = check(&tree)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        let message = "git ignores this file, but clippy, rustfmt or rustup still reads it and it \
                       would change what the gate checks; delete it or move it out of the \
                       repository";
        assert_eq!(
            found,
            [
                format!("crates/a/clippy.toml: {message}"),
                format!("crates/b/rust-toolchain: {message}"),
                format!("crates/b/rustfmt.toml: {message}"),
            ]
        );
    }

    #[test]
    fn any_other_config_file_fails_even_when_empty() {
        let fixture = clean()
            .file(".clippy.toml", "")
            .file(".rustfmt.toml", "")
            .file("crates/a/clippy.toml", "")
            .file("crates/a/src/rustfmt.toml", "")
            .file("crates/a/.rustfmt.toml", "")
            .file("docs/not-clippy.toml", "x = 1\n");
        let found = findings(&fixture);
        assert_eq!(found.len(), 5, "{found:?}");
        for path in [
            ".clippy.toml",
            ".rustfmt.toml",
            "crates/a/clippy.toml",
            "crates/a/src/rustfmt.toml",
            "crates/a/.rustfmt.toml",
        ] {
            assert!(
                found.contains(&format!(
                    "{path}: no clippy or rustfmt configuration is allowed except the empty \
                     `clippy.toml` and `rustfmt.toml` at the root: a setting here would change \
                     what the gate checks"
                )),
                "{path}"
            );
        }
    }
}
