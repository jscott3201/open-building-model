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
    for path in tree.files() {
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
    use crate::tree::fixture::{Fixture, this_repository};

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
