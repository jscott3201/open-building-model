//! The lint configuration the workspace must keep (`AGENTS.md`).
//!
//! - `[workspace.lints]` keeps `unsafe_code = "forbid"`, `missing_docs =
//!   "deny"` and clippy's `all` at "deny", and sets none of the lints or
//!   lint groups in [`PROTECTED`] to "allow".
//! - Every package inherits the workspace lints (`[lints] workspace =
//!   true`); cargo then lets the package set no lint of its own.
//! - The root of every library, binary and build script carries
//!   `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]` itself, so the
//!   rule still holds where the crate is built outside this workspace.
//!   Tests, examples and benches are covered by the workspace lints.
//! - The crate root of every target, tests and examples too, sits in its
//!   own package folder: a root borrowed from another package by path would
//!   build that package's code a second time, outside its own manifest.
//! - Every `Cargo.toml` in the repository is the workspace manifest or one
//!   of its members, so no code sits outside what the gate builds.
//!
//! Manifests are parsed with the `toml` crate, and the packages and their
//! crate roots come from `cargo metadata`, so nothing is guessed from file
//! names. Whatever cannot be read is a failure: a manifest that does not
//! parse, a tree cargo rejects, a crate root outside the repository.

use toml::{Table, Value};

use super::lint_allows::PROTECTED;
use crate::cargo_meta;
use crate::lex::{self, Token};
use crate::tree::{Finding, Tree, file_name};

const ROOT_MANIFEST: &str = "Cargo.toml";

/// The lints `[workspace.lints]` must keep: the tool, the lint, the level.
const REQUIRED: &[(&str, &str, &str)] = &[
    ("rust", "unsafe_code", "forbid"),
    ("rust", "missing_docs", "deny"),
    ("clippy", "all", "deny"),
];

/// Runs the check over the workspace of the tree.
pub fn check(tree: &Tree) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    if !tree.has(ROOT_MANIFEST) {
        findings.push(Finding::file(
            ROOT_MANIFEST,
            "the workspace manifest is missing",
        ));
        return Ok(findings);
    }
    match parse(tree, ROOT_MANIFEST)? {
        Ok(manifest) => workspace_table(&manifest, &mut findings),
        Err(finding) => {
            findings.push(finding);
            return Ok(findings);
        }
    }
    match cargo_meta::packages(tree.root()) {
        Ok(packages) => {
            let mut members = vec![ROOT_MANIFEST.to_owned()];
            for package in &packages {
                check_package(tree, package, &mut members, &mut findings)?;
            }
            for manifest in tree
                .files()
                .iter()
                .filter(|path| file_name(path) == ROOT_MANIFEST && !members.contains(path))
            {
                findings.push(Finding::file(
                    manifest,
                    "this manifest is not a member of the workspace, so the gate does not cover \
                     its code; add it to `members`",
                ));
            }
        }
        Err(error) => findings.push(Finding::file(
            ROOT_MANIFEST,
            format!("cannot list the packages: {error}"),
        )),
    }
    Ok(findings)
}

/// The `[workspace.lints]` table: the required lints, and nothing in
/// [`PROTECTED`] set to "allow".
fn workspace_table(manifest: &Table, findings: &mut Vec<Finding>) {
    let tools = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("lints"))
        .and_then(Value::as_table);
    let level_of = |tool: &str, lint: &str| {
        tools
            .and_then(|tools| tools.get(tool))
            .and_then(|lints| lints.get(lint))
            .and_then(lint_level)
    };
    for (tool, lint, level) in REQUIRED {
        let found = level_of(tool, lint);
        if found != Some(level) {
            let now = found.map_or("not set".to_owned(), |level| format!("\"{level}\""));
            findings.push(Finding::file(
                ROOT_MANIFEST,
                format!(
                    "`[workspace.lints.{tool}]` must keep `{lint} = \"{level}\"` (it is {now})"
                ),
            ));
        }
    }
    for (tool, lints) in tools.into_iter().flatten() {
        for (lint, setting) in lints.as_table().into_iter().flatten() {
            let name = if tool == "rust" {
                lint.clone()
            } else {
                format!("{tool}::{lint}")
            };
            // A required lint already has its own finding.
            let required = REQUIRED.iter().any(|(required_tool, required_lint, _)| {
                tool == required_tool && lint == required_lint
            });
            if !required
                && PROTECTED.contains(&name.as_str())
                && lint_level(setting) == Some("allow")
            {
                findings.push(Finding::file(
                    ROOT_MANIFEST,
                    format!(
                        "`[workspace.lints.{tool}]` sets `{lint}` to \"allow\"; a lint the gate \
                         relies on, or a whole lint group, may not be switched off"
                    ),
                ));
            }
        }
    }
}

/// One package: it inherits the workspace lints, and each crate root that
/// ships carries the two attributes.
fn check_package(
    tree: &Tree,
    package: &cargo_meta::Package,
    members: &mut Vec<String>,
    findings: &mut Vec<Finding>,
) -> Result<(), String> {
    let Some(manifest) = &package.manifest else {
        findings.push(Finding::file(
            ROOT_MANIFEST,
            format!(
                "package `{}` has its manifest outside the repository",
                package.name
            ),
        ));
        return Ok(());
    };
    members.push(manifest.clone());
    if !tree.has(manifest) {
        // A member git ignores: cargo builds and tests it, no commit holds it.
        findings.push(Finding::file(
            manifest,
            "this package is a member of the workspace but git ignores it, so its code and \
             settings take part in the gate without being committed; delete it or stop \
             ignoring it",
        ));
        return Ok(());
    }
    match parse(tree, manifest)? {
        Ok(table) => {
            let inherits = table
                .get("lints")
                .and_then(|lints| lints.get("workspace"))
                .and_then(Value::as_bool);
            if inherits != Some(true) {
                findings.push(Finding::file(
                    manifest,
                    "the package does not inherit the workspace lints; add `[lints]` with \
                     `workspace = true`",
                ));
            }
        }
        Err(finding) => findings.push(finding),
    }
    let package_dir = manifest.strip_suffix(ROOT_MANIFEST).unwrap_or_default();
    for target in &package.targets {
        let Some(root) = target
            .root
            .as_ref()
            .filter(|root| root.starts_with(package_dir))
        else {
            findings.push(Finding::file(
                manifest,
                format!(
                    "the crate root of target `{}` is outside its package folder; a crate root \
                     is not borrowed from another package by path",
                    target.name
                ),
            ));
            continue;
        };
        if !target.ships() {
            continue;
        }
        let tokens = lex::tokens(&tree.read(root)?);
        if !has_inner_attribute(&tokens, &["forbid"], "unsafe_code") {
            findings.push(Finding::file(
                root,
                "the crate root does not carry `#![forbid(unsafe_code)]`",
            ));
        }
        if !has_inner_attribute(&tokens, &["deny", "forbid"], "missing_docs") {
            findings.push(Finding::file(
                root,
                "the crate root does not carry `#![deny(missing_docs)]`",
            ));
        }
    }
    Ok(())
}

/// Parses a manifest; a parse error is a finding.
fn parse(tree: &Tree, manifest: &str) -> Result<Result<Table, Finding>, String> {
    let text = tree.read(manifest)?;
    Ok(text.parse::<Table>().map_err(|error| {
        let reason = error.message().to_owned();
        Finding::file(manifest, format!("the manifest cannot be parsed: {reason}"))
    }))
}

/// The level of a lint setting: `"deny"`, or `{ level = "deny", .. }`.
fn lint_level(value: &Value) -> Option<&str> {
    match value {
        Value::String(level) => Some(level),
        Value::Table(table) => table.get("level").and_then(Value::as_str),
        _ => None,
    }
}

/// Whether the tokens hold the inner attribute `#![<level>(.. <lint> ..)]`
/// for one of `levels`.
fn has_inner_attribute(tokens: &[Token], levels: &[&str], lint: &str) -> bool {
    tokens.windows(5).enumerate().any(|(at, window)| {
        let opens = window[0].is_punct('#')
            && window[1].is_punct('!')
            && window[2].is_punct('[')
            && levels.iter().any(|level| window[3].is_ident(level))
            && window[4].is_punct('(');
        opens
            && tokens[at + 5..]
                .iter()
                .take_while(|token| !token.is_punct(')'))
                .any(|token| token.is_ident(lint))
    })
}

#[cfg(test)]
#[path = "lints_tests.rs"]
mod tests;
