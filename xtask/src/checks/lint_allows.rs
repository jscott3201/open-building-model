//! No source file switches off a lint the gate relies on.
//!
//! The workspace sets `missing_docs = "deny"`, and "deny" can be undone in
//! source with an `allow` attribute. (`unsafe_code` is "forbid", which the
//! compiler will not let anyone undo, but it is listed here too.) This check
//! fails on any `allow(..)` or `expect(..)` attribute, inner or outer, also
//! inside `cfg_attr(..)`, that names one of [`PROTECTED`]: `missing_docs`,
//! `unsafe_code`, `warnings`, and every lint group, since a group can hold
//! them.
//!
//! Allowing one specific other lint (`#[allow(dead_code)]`,
//! `#[allow(clippy::too_many_arguments)]`) is not this check's business.
//!
//! It also fails on the tool attributes in [`TOOL_ATTRIBUTES`], wherever
//! they appear in an attribute (outer, inner, inside `cfg_attr(..)`):
//! `clippy::msrv`, which tells clippy to skip every lint that needs a newer
//! Rust than the one named, and `rustfmt::skip` (and `rustfmt::skip::..`),
//! which leaves code unformatted while `cargo fmt --check` passes. The
//! legacy spelling of the latter, the bare `rustfmt_skip` (as in
//! `#[cfg_attr(rustfmt, rustfmt_skip)]`), is refused anywhere in an
//! attribute, and so is an `allow` or `expect` of
//! `clippy::deprecated_cfg_attr`, the lint that would otherwise flag it.
//!
//! # Known limit
//!
//! This is a token scan. It does not see an attribute a macro builds from a
//! lint name it is handed (`#[allow($lint)]`), and it does not stop
//! `#[doc(hidden)]`, which takes an item out of `missing_docs` without
//! naming the lint. Review is the other half.

use crate::lex::{self, Token};
use crate::tree::{Finding, Tree, extension};

/// Lints and lint groups that no `allow` or `expect` attribute may name.
pub const PROTECTED: &[&str] = &[
    // The lints the rules name.
    "missing_docs",
    "unsafe_code",
    // rustc's lint groups.
    "warnings",
    "deprecated_safe",
    "future_incompatible",
    "keyword_idents",
    "let_underscore",
    "nonstandard_style",
    "refining_impl_trait",
    "rust_2018_compatibility",
    "rust_2018_idioms",
    "rust_2021_compatibility",
    "rust_2024_compatibility",
    "unknown_or_malformed_diagnostic_attributes",
    "unused",
    // clippy's and rustdoc's lint groups.
    "clippy::all",
    "clippy::cargo",
    "clippy::complexity",
    "clippy::correctness",
    "clippy::nursery",
    "clippy::pedantic",
    "clippy::perf",
    "clippy::restriction",
    "clippy::style",
    "clippy::suspicious",
    "rustdoc::all",
    // Allowing it lets the legacy `#[cfg_attr(rustfmt, rustfmt_skip)]` pass
    // clippy; see [`LEGACY_SKIP`].
    "clippy::deprecated_cfg_attr",
];

/// The legacy spelling of `rustfmt::skip`, still honoured by rustfmt.
pub const LEGACY_SKIP: &str = "rustfmt_skip";

/// Tool attributes no source file may carry: `(tool, name)`.
pub const TOOL_ATTRIBUTES: &[(&str, &str)] = &[("clippy", "msrv"), ("rustfmt", "skip")];

/// Runs the check over every Rust file of the tree.
pub fn check(tree: &Tree) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for path in tree.files() {
        if extension(path) == Some("rs") {
            scan(path, &lex::tokens(&tree.read(path)?), &mut findings);
        }
    }
    Ok(findings)
}

/// Finds every attribute and looks inside it.
fn scan(path: &str, tokens: &[Token], findings: &mut Vec<Finding>) {
    let mut at = 0;
    while at < tokens.len() {
        let bang = usize::from(tokens.get(at + 1).is_some_and(|token| token.is_punct('!')));
        let opens =
            tokens[at].is_punct('#') && tokens.get(at + 1 + bang).is_some_and(|t| t.is_punct('['));
        if !opens {
            at += 1;
            continue;
        }
        let start = at + 2 + bang;
        let end = closing(tokens, start - 1, '[', ']').unwrap_or(tokens.len());
        scan_attribute(path, &tokens[start..end], findings);
        at = end;
    }
}

/// The index of the token that closes the bracket opened at `open`.
fn closing(tokens: &[Token], open: usize, left: char, right: char) -> Option<usize> {
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        if token.is_punct(left) {
            depth += 1;
        } else if token.is_punct(right) {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

/// Inside one attribute: every `allow(..)` and `expect(..)`, and every
/// tool attribute in [`TOOL_ATTRIBUTES`], at any depth.
fn scan_attribute(path: &str, attribute: &[Token], findings: &mut Vec<Finding>) {
    for (at, token) in attribute.iter().enumerate() {
        if token.is_ident(LEGACY_SKIP) {
            findings.push(Finding::line(
                path,
                token.line,
                format!(
                    "`{LEGACY_SKIP}` switches part of a tool off; the gate runs clippy and \
                     rustfmt on all code with their defaults"
                ),
            ));
        }
        for (tool, name) in TOOL_ATTRIBUTES {
            let path_matches = token.is_ident(tool)
                && attribute.get(at + 1).is_some_and(|t| t.is_punct(':'))
                && attribute.get(at + 2).is_some_and(|t| t.is_punct(':'))
                && attribute.get(at + 3).is_some_and(|t| t.is_ident(name));
            if path_matches {
                findings.push(Finding::line(
                    path,
                    token.line,
                    format!(
                        "`{tool}::{name}` switches part of a tool off; the gate runs clippy and \
                         rustfmt on all code with their defaults"
                    ),
                ));
            }
        }
        let Some(word) = token
            .ident()
            .filter(|word| matches!(*word, "allow" | "expect"))
        else {
            continue;
        };
        if !attribute
            .get(at + 1)
            .is_some_and(|token| token.is_punct('('))
        {
            continue;
        }
        let end = closing(attribute, at + 1, '(', ')').unwrap_or(attribute.len());
        for lint in lint_names(&attribute[at + 2..end]) {
            if PROTECTED.contains(&lint.as_str()) {
                findings.push(Finding::line(
                    path,
                    token.line,
                    format!(
                        "`{word}({lint})` switches off a lint the gate relies on; fix the code, \
                         or allow one specific lint"
                    ),
                ));
            }
        }
    }
}

/// The lint paths in the arguments of an `allow`: `a`, `tool::b`, ...
fn lint_names(arguments: &[Token]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut joined = false;
    for (at, token) in arguments.iter().enumerate() {
        match token.ident() {
            Some(word) if joined => {
                if let Some(last) = names.last_mut() {
                    last.push_str("::");
                    last.push_str(word);
                }
                joined = false;
            }
            Some(word) => names.push(word.to_owned()),
            None => {
                joined = token.is_punct(':')
                    && at > 0
                    && arguments[at - 1].is_punct(':')
                    && !names.is_empty();
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fixture::{Fixture, this_repository};

    const FILE: &str = "crates/a/src/lib.rs";

    fn findings(source: &str) -> Vec<String> {
        let fixture = Fixture::new().file(FILE, source);
        check(&fixture.tree())
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn reason(line: usize, what: &str) -> String {
        format!(
            "{FILE}:{line}: `{what}` switches off a lint the gate relies on; fix the code, or \
             allow one specific lint"
        )
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn this_repository_passes() {
        assert_eq!(check(&this_repository()).unwrap(), []);
    }

    fn tool(line: usize, what: &str) -> String {
        format!(
            "{FILE}:{line}: `{what}` switches part of a tool off; the gate runs clippy and \
             rustfmt on all code with their defaults"
        )
    }

    #[test]
    fn tool_attributes_that_switch_a_tool_off_fail() {
        let source = "#![clippy::msrv = \"1.60\"]\n#[clippy::msrv = \"1.60\"]\nfn a() {}\n\
                      #[rustfmt::skip]\nfn b() {}\n#![rustfmt::skip]\n\
                      #[cfg_attr(test, rustfmt::skip)]\nfn c() {}\n\
                      #[rustfmt::skip::macros(vec)]\nfn d() {}\n\
                      #[cfg_attr(all(), clippy :: msrv = \"1.0\")]\nfn e() {}\n";
        assert_eq!(
            findings(source),
            [
                tool(1, "clippy::msrv"),
                tool(2, "clippy::msrv"),
                tool(4, "rustfmt::skip"),
                tool(6, "rustfmt::skip"),
                tool(7, "rustfmt::skip"),
                tool(9, "rustfmt::skip"),
                tool(11, "clippy::msrv"),
            ]
        );
        // The legacy form, and the allow that keeps clippy quiet about it.
        let source = "#[allow(clippy::deprecated_cfg_attr, reason = \"x\")]\n\
                      #[cfg_attr(rustfmt, rustfmt_skip)]\nmod m {}\n#![rustfmt_skip]\n\
                      #[expect(clippy::deprecated_cfg_attr)]\nfn g() {}\n";
        assert_eq!(
            findings(source),
            [
                reason(1, "allow(clippy::deprecated_cfg_attr)"),
                tool(2, "rustfmt_skip"),
                tool(4, "rustfmt_skip"),
                reason(5, "expect(clippy::deprecated_cfg_attr)"),
            ]
        );
        // Text that only mentions them is fine.
        let source = "//! `#[rustfmt::skip]`\n#[doc = \"clippy::msrv\"]\nfn f() {}\n\
                      // #[rustfmt::skip]\nconst S: &str = \"#[clippy::msrv]\";\n";
        assert_eq!(findings(source), NONE);
    }

    #[test]
    fn a_clean_file_passes() {
        let source = "//! Docs.\n#![forbid(unsafe_code)]\n#![deny(missing_docs)]\n\
                      #[allow(dead_code)]\n#[allow(clippy::too_many_arguments, unused_variables)]\n\
                      #[derive(Debug)]\n#[doc = \"allow(missing_docs)\"]\nstruct S;\n\
                      // #![allow(missing_docs)]\n\
                      fn f(x: Option<u8>) -> u8 { x.expect(\"warnings\") }\n";
        assert_eq!(findings(source), NONE);
    }

    #[test]
    fn an_inner_allow_fails() {
        assert_eq!(
            findings("#![allow(missing_docs)]\n"),
            [reason(1, "allow(missing_docs)")]
        );
    }

    #[test]
    fn an_outer_allow_fails() {
        let source = "/// Docs.\n#[allow(missing_docs)]\npub mod m {}\n";
        assert_eq!(findings(source), [reason(2, "allow(missing_docs)")]);
    }

    #[test]
    fn expect_fails_like_allow() {
        let source =
            "#![expect(missing_docs, reason = \"later\")]\n#[expect(warnings)]\nfn f() {}\n";
        assert_eq!(
            findings(source),
            [
                reason(1, "expect(missing_docs)"),
                reason(2, "expect(warnings)")
            ]
        );
    }

    #[test]
    fn an_allow_inside_cfg_attr_fails() {
        let source = "#![cfg_attr(not(test), allow(missing_docs))]\n\
                      #[cfg_attr(feature = \"x\", cfg_attr(test, expect(unsafe_code)))]\nfn f() {}\n";
        assert_eq!(
            findings(source),
            [
                reason(1, "allow(missing_docs)"),
                reason(2, "expect(unsafe_code)")
            ]
        );
    }

    #[test]
    fn every_protected_name_fails() {
        for lint in PROTECTED {
            let source = format!("fn a() {{}}\n#[allow({lint})]\nfn b() {{}}\n");
            assert_eq!(
                findings(&source),
                [reason(2, &format!("allow({lint})"))],
                "{lint}"
            );
        }
    }

    #[test]
    fn a_protected_name_among_others_fails() {
        let source =
            "#[allow(\n    dead_code,\n    clippy :: all,\n    clippy::pedantic\n)]\nfn f() {}\n";
        assert_eq!(
            findings(source),
            [
                reason(1, "allow(clippy::all)"),
                reason(1, "allow(clippy::pedantic)")
            ]
        );
    }

    #[test]
    fn a_lint_that_only_starts_like_a_group_passes() {
        assert_eq!(
            findings("#[allow(unused_imports, clippy::all_the_things)]\nfn f() {}\n"),
            NONE
        );
    }

    #[test]
    fn only_rust_files_are_scanned() {
        let fixture = Fixture::new().file("docs/x.md", "#![allow(missing_docs)]\n");
        assert_eq!(check(&fixture.tree()).unwrap(), []);
    }
}
