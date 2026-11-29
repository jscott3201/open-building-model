//! Fixture tests for the lint configuration check. Every fixture is a real
//! cargo workspace, because the check asks cargo for the crate roots.

use super::*;
use crate::tree::fixture::{Fixture, WORKSPACE, this_repository};

const ROOT_OK: &str = "//! A crate.\n\n#![forbid(unsafe_code)]\n#![deny(missing_docs)]\n";
const NO_FORBID: &str = "the crate root does not carry `#![forbid(unsafe_code)]`";
const NO_DOCS: &str = "the crate root does not carry `#![deny(missing_docs)]`";
const NO_INHERIT: &str = "the package does not inherit the workspace lints; add `[lints]` with \
                          `workspace = true`";

fn clean() -> Fixture {
    Fixture::workspace()
        .package("crates/a", "")
        .file("crates/a/src/lib.rs", ROOT_OK)
        .file("crates/a/src/main.rs", ROOT_OK)
        .file("crates/a/src/bin/tool.rs", ROOT_OK)
        .file("crates/a/build.rs", ROOT_OK)
        .file("crates/a/src/inner.rs", "//! Not a root, needs nothing.\n")
        .file(
            "crates/a/tests/it.rs",
            "//! A test crate: the workspace lints cover it.\n",
        )
}

fn findings(fixture: &Fixture) -> Vec<String> {
    check(&fixture.tree())
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The findings for the clean tree with its root manifest replaced.
fn with_root_manifest(manifest: &str) -> Vec<String> {
    findings(&clean().file("Cargo.toml", manifest))
}

const NONE: [&str; 0] = [];

#[test]
fn this_repository_passes() {
    assert_eq!(check(&this_repository()).unwrap(), []);
}

#[test]
fn a_clean_tree_passes() {
    assert_eq!(findings(&clean()), NONE);
}

#[test]
fn each_crate_root_needs_both_attributes() {
    for root in ["src/lib.rs", "src/main.rs", "src/bin/tool.rs", "build.rs"] {
        let path = format!("crates/a/{root}");
        let fixture = clean().file(&path, "//! A crate with no attribute.\n");
        assert_eq!(
            findings(&fixture),
            [format!("{path}: {NO_FORBID}"), format!("{path}: {NO_DOCS}")]
        );
    }
}

#[test]
fn an_attribute_in_a_comment_or_of_the_wrong_kind_does_not_count() {
    let source = "//! A crate.\n// #![forbid(unsafe_code)]\n#![deny(unsafe_code)]\n\
                  #![warn(missing_docs)]\n#[forbid(unsafe_code)]\nmod m {}\n";
    let fixture = clean().file("crates/a/src/lib.rs", source);
    assert_eq!(
        findings(&fixture),
        [
            format!("crates/a/src/lib.rs: {NO_FORBID}"),
            format!("crates/a/src/lib.rs: {NO_DOCS}")
        ]
    );
}

#[test]
fn both_lints_in_one_attribute_count() {
    let source = "//! A crate.\n#![forbid(unsafe_code, missing_docs)]\n";
    let fixture = clean().file("crates/a/src/lib.rs", source);
    assert_eq!(findings(&fixture), NONE);
}

#[test]
fn a_crate_root_outside_its_package_folder_fails() {
    let outside = |target: &str| {
        format!(
            "crates/b/Cargo.toml: the crate root of target `{target}` is outside its package \
             folder; a crate root is not borrowed from another package by path"
        )
    };
    let fixture = clean()
        .package("crates/b", "[lib]\npath = \"../a/src/lib.rs\"\n")
        .file("crates/b/src/unused.rs", "");
    assert_eq!(findings(&fixture), [outside("b")]);
    // A test target is held to the same rule, and so is a root outside the
    // repository altogether.
    let fixture = clean()
        .package(
            "crates/b",
            "[[test]]\nname = \"borrowed\"\npath = \"../a/tests/it.rs\"\n\n\
             [[bin]]\nname = \"far\"\npath = \"../../../far.rs\"\n",
        )
        .file("crates/b/src/lib.rs", ROOT_OK);
    let mut found = findings(&fixture);
    found.sort();
    assert_eq!(found, [outside("borrowed"), outside("far")]);
}

#[test]
fn custom_crate_roots_are_found_from_cargo() {
    let manifest = "[package]\nname = \"b\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
                    build = \"gen.rs\"\n\n[lints]\nworkspace = true\n\n\
                    [lib]\npath = \"lib/entry.rs\"\n\n\
                    [[bin]]\nname = \"odd\"\npath = \"cmd/odd.rs\"\n";
    let fixture = clean()
        .file("crates/b/Cargo.toml", manifest)
        .file("crates/b/lib/entry.rs", ROOT_OK)
        .file("crates/b/cmd/odd.rs", ROOT_OK)
        .file("crates/b/gen.rs", ROOT_OK);
    assert_eq!(findings(&fixture), NONE);
    let fixture = fixture
        .file("crates/b/lib/entry.rs", "//! Bare.\n")
        .file("crates/b/cmd/odd.rs", "//! Bare.\n#![deny(missing_docs)]\n")
        .file("crates/b/gen.rs", "//! Bare.\n#![forbid(unsafe_code)]\n");
    let mut found = findings(&fixture);
    found.sort();
    assert_eq!(
        found,
        [
            format!("crates/b/cmd/odd.rs: {NO_FORBID}"),
            format!("crates/b/gen.rs: {NO_DOCS}"),
            format!("crates/b/lib/entry.rs: {NO_DOCS}"),
            format!("crates/b/lib/entry.rs: {NO_FORBID}"),
        ]
    );
}

#[test]
fn a_package_that_does_not_inherit_the_workspace_lints_fails() {
    for lints in ["", "[lints.rust]\nmissing_docs = \"allow\"\n"] {
        let manifest =
            format!("[package]\nname = \"a\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n{lints}");
        let fixture = clean().file("crates/a/Cargo.toml", &manifest);
        assert_eq!(
            findings(&fixture),
            [format!("crates/a/Cargo.toml: {NO_INHERIT}")]
        );
    }
}

#[test]
fn each_required_workspace_lint_must_keep_its_level() {
    let required = |lint: &str, level: &str, now: &str| {
        let tool = if lint == "all" { "clippy" } else { "rust" };
        format!(
            "Cargo.toml: `[workspace.lints.{tool}]` must keep `{lint} = \"{level}\"` (it is {now})"
        )
    };
    assert_eq!(
        with_root_manifest(
            &WORKSPACE.replace("unsafe_code = \"forbid\"", "unsafe_code = \"deny\"")
        ),
        [required("unsafe_code", "forbid", "\"deny\"")]
    );
    assert_eq!(
        with_root_manifest(&WORKSPACE.replace("missing_docs = \"deny\"\n", "")),
        [required("missing_docs", "deny", "not set")]
    );
    assert_eq!(
        with_root_manifest(
            &WORKSPACE.replace("missing_docs = \"deny\"", "missing_docs = \"warn\"")
        ),
        [required("missing_docs", "deny", "\"warn\"")]
    );
    assert_eq!(
        with_root_manifest(&WORKSPACE.replace("level = \"deny\"", "level = \"allow\"")),
        [required("all", "deny", "\"allow\"")]
    );
    let no_table = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";
    let found = with_root_manifest(no_table);
    assert_eq!(
        found[..3],
        [
            required("unsafe_code", "forbid", "not set"),
            required("missing_docs", "deny", "not set"),
            required("all", "deny", "not set"),
        ]
    );
    // Cargo itself rejects a package that inherits a table that is gone.
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found[3].starts_with("Cargo.toml: cannot list the packages: cargo metadata failed:"),
        "{found:?}"
    );
}

#[test]
fn a_workspace_lint_group_set_to_allow_fails() {
    let manifest = format!("{WORKSPACE}pedantic = \"allow\"\ntoo_many_arguments = \"allow\"\n");
    assert_eq!(
        with_root_manifest(&manifest),
        [
            "Cargo.toml: `[workspace.lints.clippy]` sets `pedantic` to \"allow\"; a lint the gate \
             relies on, or a whole lint group, may not be switched off"
        ]
    );
    let manifest = WORKSPACE.replace(
        "missing_docs = \"deny\"\n",
        "missing_docs = \"deny\"\nwarnings = { level = \"allow\", priority = -2 }\n",
    );
    assert_eq!(
        with_root_manifest(&manifest),
        [
            "Cargo.toml: `[workspace.lints.rust]` sets `warnings` to \"allow\"; a lint the gate \
             relies on, or a whole lint group, may not be switched off"
        ]
    );
}

#[test]
fn a_manifest_outside_the_workspace_fails() {
    let fixture = clean()
        .file(
            "tools/extra/Cargo.toml",
            "[package]\nname = \"extra\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n",
        )
        .file("tools/extra/src/lib.rs", ROOT_OK);
    assert_eq!(
        findings(&fixture),
        [
            "tools/extra/Cargo.toml: this manifest is not a member of the workspace, so the gate \
             does not cover its code; add it to `members`"
        ]
    );
}

#[test]
fn a_tree_that_cannot_be_read_fails() {
    let fixture = Fixture::new().file("README.md", "no manifest\n");
    assert_eq!(
        findings(&fixture),
        ["Cargo.toml: the workspace manifest is missing"]
    );
    let found = with_root_manifest("[workspace\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("Cargo.toml: the manifest cannot be parsed:"),
        "{found:?}"
    );
    // The members glob matches a folder with no manifest that cargo can use.
    let fixture = clean().file("crates/b/Cargo.toml", "[package]\nname = 3\n");
    let found = findings(&fixture);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("Cargo.toml: cannot list the packages: cargo metadata failed:"),
        "{found:?}"
    );
}

#[test]
fn a_member_git_ignores_fails() {
    // `crates/*` takes in a crate git ignores: cargo builds it, no commit
    // holds it.
    let fixture = clean()
        .package("crates/hidden", "")
        .file("crates/hidden/src/lib.rs", "//! Hidden.\n");
    fixture.git(&["init", "--quiet"]);
    std::fs::write(
        fixture.root().join(".git/info/exclude"),
        "/crates/hidden/\n",
    )
    .unwrap();
    let tree = Tree::from_git(fixture.root(), &|| {
        crate::tree::fixture::isolated_git(fixture.root())
    })
    .unwrap();
    let found: Vec<String> = check(&tree)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        found,
        [
            "crates/hidden/Cargo.toml: this package is a member of the workspace but git ignores \
          it, so its code and settings take part in the gate without being committed; delete \
          it or stop ignoring it"
        ]
    );
}
