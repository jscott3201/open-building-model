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
//! root. What it says is checked too: a `path` there would make rustup run
//! any program as cargo, so the file may hold only `[toolchain]` with a
//! `channel` that is an exact release (`1.100.1`), and `components`,
//! `targets` or `profile`.
//!
//! File names are compared without regard to ASCII case, because the file
//! systems of macOS and Windows find `Clippy.toml` when a tool asks for
//! `clippy.toml`.
//!
//! The tools read these files from the disk whether git ignores them or
//! not, so a file git ignores (through `.gitignore`, `.git/info/exclude` or
//! a global ignore file) fails as well.
//!
//! `CLIPPY_CONF_DIR`, which points clippy elsewhere, is removed from the
//! environment of every cargo command the gate runs.

use crate::text::shown;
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

/// Whether the file name of `path` is one of `names`, ignoring ASCII case.
fn named(path: &str, names: &[&str]) -> bool {
    let name = file_name(path);
    names.iter().any(|known| known.eq_ignore_ascii_case(name))
}

/// Whether `path` is a file this check is about.
fn watched(path: &str) -> bool {
    named(path, NAMES) || named(path, TOOLCHAIN_NAMES)
}

/// The keys `[toolchain]` may hold.
const TOOLCHAIN_KEYS: &[&str] = &["channel", "components", "targets", "profile"];

/// What is wrong with the text of the root toolchain file.
fn toolchain_problems(text: &str) -> Vec<String> {
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(error) => return vec![format!("cannot be parsed: {}", error.message())],
    };
    let mut found = Vec::new();
    for key in table.keys().filter(|key| *key != "toolchain") {
        found.push(format!(
            "`{}` is not allowed; the file holds only `[toolchain]`",
            shown(key)
        ));
    }
    let Some(toolchain) = table.get("toolchain").and_then(toml::Value::as_table) else {
        found.push("has no `[toolchain]` table".to_owned());
        return found;
    };
    for key in toolchain
        .keys()
        .filter(|key| !TOOLCHAIN_KEYS.contains(&key.as_str()))
    {
        found.push(format!(
            "`toolchain.{}` is not allowed: only {} may be set{}",
            shown(key),
            TOOLCHAIN_KEYS.join(", "),
            if key == "path" {
                "; a path makes rustup run any program as cargo"
            } else {
                ""
            }
        ));
    }
    let release = toolchain
        .get("channel")
        .and_then(toml::Value::as_str)
        .is_some_and(|channel| {
            let parts: Vec<&str> = channel.split('.').collect();
            parts.len() == 3
                && parts
                    .iter()
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        });
    if !release {
        found.push(
            "`toolchain.channel` must be an exact release such as \"1.100.1\": not a moving \
             name, a date or a custom toolchain"
                .to_owned(),
        );
    }
    for key in ["components", "targets"] {
        if let Some(value) = toolchain.get(key) {
            let strings = value
                .as_array()
                .is_some_and(|list| list.iter().all(toml::Value::is_str));
            if !strings {
                found.push(format!("`toolchain.{key}` must be a list of names"));
            }
        }
    }
    if let Some(profile) = toolchain.get("profile")
        && !matches!(profile.as_str(), Some("minimal" | "default" | "complete"))
    {
        found.push("`toolchain.profile` must be minimal, default or complete".to_owned());
    }
    found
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
    if tree.has(TOOLCHAIN) {
        for problem in toolchain_problems(&tree.read(TOOLCHAIN)?) {
            findings.push(Finding::file(TOOLCHAIN, problem));
        }
    } else {
        findings.push(Finding::file(
            TOOLCHAIN,
            "is missing: it pins the toolchain the gate runs with",
        ));
    }
    for path in tree.files() {
        if named(path, TOOLCHAIN_NAMES) && path != TOOLCHAIN {
            findings.push(Finding::file(
                path,
                "the only toolchain file allowed is `rust-toolchain.toml` at the root: this one \
                 would pick another toolchain for the code below it",
            ));
        }
        if !named(path, NAMES) {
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

    const TOOLCHAIN_OK: &str =
        "[toolchain]\nchannel = \"1.100.1\"\ncomponents = [\"rustfmt\", \"clippy\"]\n";

    fn clean() -> Fixture {
        Fixture::new()
            .file("clippy.toml", COMMENT)
            .file("rustfmt.toml", "")
            .file("rust-toolchain.toml", TOOLCHAIN_OK)
    }

    /// The findings for the clean tree with this toolchain file.
    fn toolchain(text: &str) -> Vec<String> {
        findings(&clean().file("rust-toolchain.toml", text))
    }

    #[test]
    fn a_plain_toolchain_file_passes() {
        let text = format!(
            "{TOOLCHAIN_OK}targets = [\"x86_64-unknown-linux-gnu\"]\nprofile = \"minimal\"\n"
        );
        assert_eq!(toolchain(&text), NONE);
    }

    #[test]
    fn a_toolchain_path_or_other_key_fails() {
        // The reviewer's case: rustup would run the `cargo` in that folder.
        assert_eq!(
            toolchain("[toolchain]\npath = \"/home/runner/work/x/fake\"\n"),
            [
                "rust-toolchain.toml: `toolchain.path` is not allowed: only channel, components, \
                 targets, profile may be set; a path makes rustup run any program as cargo",
                "rust-toolchain.toml: `toolchain.channel` must be an exact release such as \
                 \"1.100.1\": not a moving name, a date or a custom toolchain",
            ]
        );
        assert_eq!(
            toolchain(&format!("{TOOLCHAIN_OK}path = \"/x\"\n")),
            [
                "rust-toolchain.toml: `toolchain.path` is not allowed: only channel, components, \
              targets, profile may be set; a path makes rustup run any program as cargo"
            ]
        );
        assert_eq!(
            toolchain(&format!("{TOOLCHAIN_OK}[other]\nx = 1\n")),
            ["rust-toolchain.toml: `other` is not allowed; the file holds only `[toolchain]`"]
        );
        assert_eq!(
            toolchain(&format!("{TOOLCHAIN_OK}profile = \"huge\"\n")),
            ["rust-toolchain.toml: `toolchain.profile` must be minimal, default or complete"]
        );
        assert_eq!(
            toolchain("[toolchain]\nchannel = \"1.100.1\"\ncomponents = \"clippy\"\n"),
            ["rust-toolchain.toml: `toolchain.components` must be a list of names"]
        );
        assert_eq!(toolchain("[toolchain\n").len(), 1);
        assert_eq!(
            toolchain("x = 1\n"),
            [
                "rust-toolchain.toml: `x` is not allowed; the file holds only `[toolchain]`",
                "rust-toolchain.toml: has no `[toolchain]` table",
            ]
        );
    }

    #[test]
    fn a_moving_or_custom_channel_fails() {
        for channel in [
            "stable",
            "beta",
            "nightly",
            "nightly-2026-11-01",
            "1.100",
            "1.100.1-x",
            "my-toolchain",
            "",
        ] {
            assert_eq!(
                toolchain(&format!("[toolchain]\nchannel = \"{channel}\"\n")),
                [
                    "rust-toolchain.toml: `toolchain.channel` must be an exact release such as \
                  \"1.100.1\": not a moving name, a date or a custom toolchain"
                ],
                "{channel}"
            );
        }
    }

    #[test]
    fn names_are_compared_without_regard_to_case() {
        let fixture = clean()
            .file("crates/a/Clippy.toml", "")
            .file("crates/a/RUSTFMT.toml", "")
            .file("crates/a/Rust-Toolchain", "");
        let found = findings(&fixture);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(
            found[0].starts_with("crates/a/Clippy.toml: no clippy"),
            "{found:?}"
        );
        assert!(
            found[1].starts_with("crates/a/RUSTFMT.toml: no clippy"),
            "{found:?}"
        );
        assert!(
            found[2].starts_with("crates/a/Rust-Toolchain: the only toolchain"),
            "{found:?}"
        );
        // And among the files git ignores.
        let fixture = clean().file(
            "crates/b/CLIPPY.TOML",
            "too-many-arguments-threshold = 99\n",
        );
        fixture.git(&["init", "--quiet"]);
        std::fs::write(fixture.root().join(".git/info/exclude"), "crates/b/\n").unwrap();
        let tree = Tree::from_git(fixture.root(), &|| isolated_git(fixture.root())).unwrap();
        let found: Vec<String> = check(&tree)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("crates/b/CLIPPY.TOML: git ignores this file"),
            "{found:?}"
        );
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
                 not take its settings from a folder above the repository",
                "rust-toolchain.toml: is missing: it pins the toolchain the gate runs with",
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
