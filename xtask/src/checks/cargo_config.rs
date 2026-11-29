//! Committed cargo configuration holds the aliases the repository needs and
//! nothing else.
//!
//! A `.cargo/config.toml` can hand the compiler flags (`[build] rustflags`,
//! `[target.<triple>] rustflags`), a wrapper (`[build] rustc-wrapper`) or
//! environment variables (`[env]`), any of which can switch off the lints
//! the gate runs. So every `.cargo/config.toml` and `.cargo/config` in the
//! repository, at any depth, may hold one table: `[alias]`. A file that does
//! not parse fails too.
//!
//! An alias can switch a step off as well: with `deny = "help"`, the gate's
//! `cargo deny --locked check` prints help and exits 0. So `[alias]` may
//! define only the names in [`ALLOWED_ALIASES`].
//!
//! Cargo reads these files whether git ignores them or not, so a cargo
//! config that git ignores fails, whatever it holds.
//!
//! Out of reach: a cargo config outside the repository, such as the one in
//! a contributor's home folder. CI runs on a clean machine and is the
//! authority.

use toml::Table;

use crate::tree::{Finding, Tree};

/// The alias names a committed cargo config may define.
pub const ALLOWED_ALIASES: &[&str] = &["xtask"];

/// Whether `path` is a cargo configuration file. Names are compared
/// without regard to ASCII case, because the file systems of macOS and
/// Windows find `.Cargo/Config` when cargo asks for `.cargo/config`.
fn is_cargo_config(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let in_cargo_dir = |name: &str| {
        path.strip_suffix(name)
            .is_some_and(|dir| dir == ".cargo/" || dir.ends_with("/.cargo/"))
    };
    in_cargo_dir("config.toml") || in_cargo_dir("config")
}

/// Runs the check over every cargo config file of the tree.
pub fn check(tree: &Tree) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for path in tree.hidden(&is_cargo_config)? {
        findings.push(Finding::file(
            &path,
            "git ignores this cargo config, but cargo still reads it; delete it or move it out \
             of the repository",
        ));
    }
    for path in tree.files().iter().filter(|path| is_cargo_config(path)) {
        let table = match tree.read(path)?.parse::<Table>() {
            Ok(table) => table,
            Err(error) => {
                let message = format!("the cargo config cannot be parsed: {}", error.message());
                findings.push(Finding::file(path, message));
                continue;
            }
        };
        for (key, value) in &table {
            if key != "alias" {
                findings.push(Finding::file(
                    path,
                    format!(
                        "`{key}` is not allowed in committed cargo config, which may hold only \
                         `[alias]`: it could pass flags to the compiler and switch lints off"
                    ),
                ));
                continue;
            }
            let Some(aliases) = value.as_table() else {
                findings.push(Finding::file(path, "`alias` must be a table"));
                continue;
            };
            for name in aliases
                .keys()
                .filter(|name| !ALLOWED_ALIASES.contains(&name.as_str()))
            {
                findings.push(Finding::file(
                    path,
                    format!(
                        "the alias `{name}` is not allowed in committed cargo config, which may \
                         define only `{}`: an alias can replace a cargo command the gate runs",
                        ALLOWED_ALIASES.join("`, `")
                    ),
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

    fn not_allowed(path: &str, key: &str) -> String {
        format!(
            "{path}: `{key}` is not allowed in committed cargo config, which may hold only \
             `[alias]`: it could pass flags to the compiler and switch lints off"
        )
    }

    const NONE: [&str; 0] = [];
    const ALIAS: &str = "# Aliases.\n[alias]\nxtask = \"run --package xtask --\"\n";

    #[test]
    fn names_are_compared_without_regard_to_case() {
        assert!(is_cargo_config(".cargo/Config"));
        assert!(is_cargo_config("crates/a/.Cargo/CONFIG.toml"));
        assert!(!is_cargo_config("crates/a/cargo/config.toml"));
        let fixture =
            Fixture::new().file(".cargo/Config", "[build]\nrustflags = [\"-Awarnings\"]\n");
        assert_eq!(findings(&fixture), [not_allowed(".cargo/Config", "build")]);
    }

    #[test]
    fn a_cargo_config_git_ignores_fails() {
        let fixture = Fixture::new()
            .file(".cargo/config.toml", ALIAS)
            .file(".cargo/config", "[build]\nrustflags = [\"-Awarnings\"]\n")
            .file("crates/a/.cargo/config.toml", ALIAS);
        fixture.git(&["init", "--quiet"]);
        std::fs::write(
            fixture.root().join(".git/info/exclude"),
            "/.cargo/config\ncrates/\n",
        )
        .unwrap();
        let tree = crate::tree::Tree::from_git(fixture.root(), &|| {
            crate::tree::fixture::isolated_git(fixture.root())
        })
        .unwrap();
        let found: Vec<String> = check(&tree)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        let message = "git ignores this cargo config, but cargo still reads it; delete it or \
                       move it out of the repository";
        assert_eq!(
            found,
            [
                format!(".cargo/config: {message}"),
                format!("crates/a/.cargo/config.toml: {message}"),
            ]
        );
    }

    #[test]
    fn this_repository_passes() {
        assert_eq!(check(&this_repository()).unwrap(), []);
    }

    #[test]
    fn a_config_with_only_aliases_passes() {
        let fixture = Fixture::new()
            .file(".cargo/config.toml", ALIAS)
            .file("crates/a/.cargo/config.toml", "alias.xtask = \"run\"\n")
            .file(
                "docs/cargo/config.toml",
                "[build]\nrustflags = [\"-Awarnings\"]\n",
            )
            .file(
                "crates/a/config.toml",
                "[build]\nrustflags = [\"-Awarnings\"]\n",
            );
        assert_eq!(findings(&fixture), NONE);
    }

    fn alias_not_allowed(path: &str, name: &str) -> String {
        format!(
            "{path}: the alias `{name}` is not allowed in committed cargo config, which may \
             define only `xtask`: an alias can replace a cargo command the gate runs"
        )
    }

    #[test]
    fn an_alias_that_replaces_a_command_of_the_gate_fails() {
        let config = format!("{ALIAS}deny = \"help\"\nnextest = [\"help\"]\n");
        let fixture = Fixture::new()
            .file(".cargo/config.toml", &config)
            .file("crates/a/.cargo/config", "alias.t = \"test\"\n");
        assert_eq!(
            findings(&fixture),
            [
                alias_not_allowed(".cargo/config.toml", "deny"),
                alias_not_allowed(".cargo/config.toml", "nextest"),
                alias_not_allowed("crates/a/.cargo/config", "t"),
            ]
        );
    }

    #[test]
    fn an_alias_key_that_is_not_a_table_fails() {
        let fixture = Fixture::new().file(".cargo/config.toml", "alias = \"x\"\n");
        assert_eq!(
            findings(&fixture),
            [".cargo/config.toml: `alias` must be a table"]
        );
    }

    #[test]
    fn build_rustflags_fail() {
        let config = format!("{ALIAS}\n[build]\nrustflags = [\"--cap-lints=allow\"]\n");
        let fixture = Fixture::new().file(".cargo/config.toml", &config);
        assert_eq!(
            findings(&fixture),
            [not_allowed(".cargo/config.toml", "build")]
        );
    }

    #[test]
    fn target_rustflags_fail() {
        let config = "[target.x86_64-unknown-linux-gnu]\nrustflags = [\"-A\", \"missing_docs\"]\n";
        let fixture = Fixture::new().file(".cargo/config.toml", config);
        assert_eq!(
            findings(&fixture),
            [not_allowed(".cargo/config.toml", "target")]
        );
    }

    #[test]
    fn every_other_table_fails_in_every_config_file() {
        let config = "build.rustc-wrapper = \"w\"\n[env]\nRUSTFLAGS = \"-Awarnings\"\n\
                      [profile.dev]\nopt-level = 1\n";
        for path in [
            ".cargo/config.toml",
            ".cargo/config",
            "crates/a/.cargo/config.toml",
        ] {
            let fixture = Fixture::new().file(path, config);
            assert_eq!(
                findings(&fixture),
                [
                    not_allowed(path, "build"),
                    not_allowed(path, "env"),
                    not_allowed(path, "profile")
                ]
            );
        }
    }

    #[test]
    fn a_config_that_does_not_parse_fails() {
        let fixture = Fixture::new().file(".cargo/config.toml", "[alias\n");
        let found = findings(&fixture);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].starts_with(".cargo/config.toml: the cargo config cannot be parsed:"),
            "{found:?}"
        );
    }
}
