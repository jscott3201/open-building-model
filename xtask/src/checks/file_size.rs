//! The 700-line limit on source files (`AGENTS.md`).
//!
//! A source file is one of:
//!
//! - Rust (`.rs`) or Python (`.py`);
//! - a shell script (`.sh`, `.bash`, `.zsh`), or a file with no extension
//!   whose first line starts with `#!`;
//! - TOML (`.toml`) or YAML (`.yml`, `.yaml`), which covers the workflow
//!   files.
//!
//! Lockfiles are generated and exempt, by name: any `*.lock`. Documents
//! (Markdown and anything else not listed) are exempt by kind. Test vectors
//! are exempt by path: everything under a folder in [`EXEMPT_FOLDERS`].

use crate::tree::{Finding, Tree, extension, file_name};

/// The most lines a source file may have.
pub const MAX_LINES: usize = 700;

/// Extensions that make a file a source file.
const SOURCE_EXTENSIONS: &[&str] = &["rs", "py", "sh", "bash", "zsh", "toml", "yml", "yaml"];

/// Folders, with their trailing separator, whose files are test vectors:
/// exact bytes written by a generator, not source.
pub const EXEMPT_FOLDERS: &[&str] = &["spec/evidence/vectors/"];

/// Runs the check over every file of the tree.
pub fn check(tree: &Tree) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for path in tree.files() {
        let exempt = file_name(path).ends_with(".lock")
            || EXEMPT_FOLDERS.iter().any(|dir| path.starts_with(dir));
        if exempt {
            continue;
        }
        let by_name = extension(path).is_some_and(|ext| SOURCE_EXTENSIONS.contains(&ext));
        if !by_name && extension(path).is_some() {
            continue;
        }
        let bytes = tree.read_bytes(path)?;
        if !by_name && !bytes.starts_with(b"#!") {
            continue;
        }
        let lines = count_lines(&bytes);
        if lines > MAX_LINES {
            findings.push(Finding::file(
                path,
                format!("{lines} lines; a source file may have at most {MAX_LINES}. Split it."),
            ));
        }
    }
    Ok(findings)
}

/// Lines as an editor counts them: a last line with no newline still counts.
fn count_lines(bytes: &[u8]) -> usize {
    let newlines = bytes.iter().filter(|byte| **byte == b'\n').count();
    match bytes.last() {
        None | Some(b'\n') => newlines,
        Some(_) => newlines + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fixture::{Fixture, this_repository};

    fn lines(count: usize) -> String {
        "x\n".repeat(count)
    }

    fn findings(fixture: &Fixture) -> Vec<String> {
        check(&fixture.tree())
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn too_long(path: &str, lines: usize) -> String {
        format!("{path}: {lines} lines; a source file may have at most 700. Split it.")
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn this_repository_passes() {
        assert_eq!(check(&this_repository()).unwrap(), []);
    }

    #[test]
    fn a_clean_tree_passes() {
        let fixture = Fixture::new()
            .file("crates/a/src/lib.rs", &lines(700))
            .file("Cargo.toml", &lines(12))
            .file("tools/run", "#!/bin/sh\necho hi\n");
        assert_eq!(findings(&fixture), NONE);
    }

    #[test]
    fn a_rust_file_one_line_over_fails() {
        let fixture = Fixture::new().file("crates/a/src/lib.rs", &lines(701));
        assert_eq!(findings(&fixture), [too_long("crates/a/src/lib.rs", 701)]);
    }

    #[test]
    fn every_kind_of_source_file_is_limited() {
        let long = lines(701);
        let paths = [
            ".github/workflows/ci.yml",
            "a.rs",
            "b.sh",
            "c.py",
            "d.toml",
            "docs/tool.sh",
            "e.yaml",
            "spec/evidence/generator/gen.py",
            "x.bash",
            "y.zsh",
        ];
        let mut fixture = Fixture::new();
        for path in &paths {
            fixture = fixture.file(path, &long);
        }
        fixture = fixture.file("bin/tool", &format!("#!/usr/bin/env python3\n{long}"));
        let mut expected: Vec<String> = paths.iter().map(|path| too_long(path, 701)).collect();
        expected.push(too_long("bin/tool", 702));
        expected.sort();
        let mut found = findings(&fixture);
        found.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn documents_lockfiles_and_test_vectors_are_exempt() {
        let long = lines(5000);
        let fixture = Fixture::new()
            .file("spec/evidence/README.md", &long)
            .file("README.md", &long)
            .file("Cargo.lock", &long)
            .file("tools/uv.lock", &long)
            .file("LICENSE-MIT", &long)
            .file("data/table.json", &long)
            .file("spec/evidence/vectors/manifest.json", &long)
            .file("spec/evidence/vectors/valid/long.yaml", &long)
            .file("spec/evidence/vectors/invalid/script", &format!("#!{long}"));
        assert_eq!(findings(&fixture), NONE);
    }

    #[test]
    fn the_vector_exemption_is_one_exact_folder() {
        let long = lines(701);
        let fixture = Fixture::new()
            .file("spec/evidence/vectors.py", &long)
            .file("crates/a/spec/evidence/vectors/gen.py", &long);
        assert_eq!(
            findings(&fixture),
            [
                too_long("crates/a/spec/evidence/vectors/gen.py", 701),
                too_long("spec/evidence/vectors.py", 701)
            ]
        );
    }

    #[test]
    fn a_last_line_without_a_newline_counts() {
        assert_eq!(count_lines(b""), 0);
        assert_eq!(count_lines(b"a\n"), 1);
        assert_eq!(count_lines(b"a\nb"), 2);
        let mut text = lines(700);
        text.push('x');
        let fixture = Fixture::new().file("a.rs", &text);
        assert_eq!(findings(&fixture), [too_long("a.rs", 701)]);
    }
}
