//! `cargo xtask check-repo`: rules about what this repository may track.
//!
//! Ontology and standards files are never committed here. Profile assets
//! are fetched and identified by SHA-256 instead. Every crate manifest
//! carries the repository's licence expression.

use std::fs;
use std::path::Path;
use std::process::Command;

/// The licence line every crate manifest must contain.
const LICENCE_LINE: &str = "license = \"MIT OR Apache-2.0\"";

/// File extensions that may not be tracked: RDF serialisations, which is
/// how ontologies are distributed, and PDF, which is how standards are.
const FORBIDDEN_EXTENSIONS: &[&str] = &[
    "ttl", "turtle", "rdf", "owl", "nt", "nq", "n3", "trig", "jsonld", "hdt", "shacl", "pdf",
];

/// Returns why `path` may not be tracked, or `None` if it may.
fn forbidden(path: &str) -> Option<String> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    FORBIDDEN_EXTENSIONS
        .contains(&extension.as_str())
        .then(|| format!("{path}: `.{extension}` files (ontology or standards files) are not committed to this repository"))
}

/// Returns true if `manifest` is the text of a crate manifest, as opposed to
/// a workspace-only one.
fn is_crate_manifest(manifest: &str) -> bool {
    manifest.lines().any(|line| line.trim() == "[package]")
}

/// Returns true if `manifest` states the repository's licence expression
/// literally.
fn has_licence_line(manifest: &str) -> bool {
    manifest.lines().any(|line| line.trim() == LICENCE_LINE)
}

/// Lists the files git tracks under `root`, including files that are staged
/// but not yet committed.
fn tracked_files(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed in {}: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

/// Returns every rule violation among the tracked files under `root`.
fn violations(root: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for path in tracked_files(root)? {
        if let Some(reason) = forbidden(&path) {
            found.push(reason);
        }
        if Path::new(&path).file_name().and_then(|name| name.to_str()) == Some("Cargo.toml") {
            // A tracked file can be deleted in the working tree; that is not
            // a licence problem.
            let Ok(manifest) = fs::read_to_string(root.join(&path)) else {
                continue;
            };
            if is_crate_manifest(&manifest) && !has_licence_line(&manifest) {
                found.push(format!("{path}: missing `{LICENCE_LINE}`"));
            }
        }
    }
    Ok(found)
}

/// Checks the tracked files under `root` against the repository's rules.
pub fn check_repo(root: &Path) -> Result<(), String> {
    let found = violations(root)?;
    if found.is_empty() {
        println!("check-repo: ok");
        Ok(())
    } else {
        Err(format!(
            "check-repo found {} problem(s):\n  {}",
            found.len(),
            found.join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::{forbidden, has_licence_line, is_crate_manifest, violations};

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask lives one level under the workspace root")
            .to_path_buf()
    }

    /// A fresh git repository for one test, outside this repository's tree
    /// so that git does not see it as part of the workspace.
    fn scratch_repo(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("obm-xtask-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch folder");
        git(&dir, &["init", "--quiet"]);
        dir
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .expect("run git");
        assert!(status.success(), "git {args:?} failed");
    }

    #[test]
    fn this_repository_tracks_no_forbidden_file_and_every_crate_is_licensed() {
        let found = violations(&workspace_root()).expect("list tracked files");
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn ontology_and_standards_extensions_are_forbidden() {
        for path in [
            "Brick.ttl",
            "assets/Brick+imports.ttl",
            "deep/folder/model.TTL",
            "schema.owl",
            "graph.rdf",
            "graph.nt",
            "graph.nq",
            "graph.n3",
            "graph.trig",
            "context.jsonld",
            "shapes.shacl",
            "docs/standard.pdf",
        ] {
            assert!(forbidden(path).is_some(), "{path} must be forbidden");
        }
    }

    #[test]
    fn ordinary_files_are_allowed() {
        for path in [
            "README.md",
            "Cargo.toml",
            "Cargo.lock",
            "LICENSE-MIT",
            "crates/obm-profile/src/pin.rs",
            "notes/ttl",
            "ttl.rs",
            ".gitignore",
        ] {
            assert_eq!(forbidden(path), None, "{path} must be allowed");
        }
    }

    #[test]
    fn adding_an_ontology_file_fails_the_check() {
        let dir = scratch_repo("ttl");
        fs::write(dir.join("README.md"), "ok\n").expect("write file");
        git(&dir, &["add", "README.md"]);
        assert_eq!(violations(&dir), Ok(Vec::new()));

        fs::create_dir_all(dir.join("assets")).expect("create folder");
        fs::write(dir.join("assets/added.ttl"), "placeholder\n").expect("write file");
        git(&dir, &["add", "assets/added.ttl"]);
        let found = violations(&dir).expect("list tracked files");
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with("assets/added.ttl:"), "{found:#?}");

        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn a_crate_manifest_without_the_licence_fails_the_check() {
        let dir = scratch_repo("licence");
        fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"a\", \"b\"]\n",
        )
        .expect("write file");
        fs::create_dir_all(dir.join("a")).expect("create folder");
        fs::create_dir_all(dir.join("b")).expect("create folder");
        fs::write(
            dir.join("a/Cargo.toml"),
            "[package]\nname = \"a\"\nlicense = \"MIT OR Apache-2.0\"\n",
        )
        .expect("write file");
        fs::write(
            dir.join("b/Cargo.toml"),
            "[package]\nname = \"b\"\nlicense = \"MIT\"\n",
        )
        .expect("write file");
        git(&dir, &["add", "."]);
        let found = violations(&dir).expect("list tracked files");
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with("b/Cargo.toml:"), "{found:#?}");

        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn manifest_helpers_read_whole_lines() {
        assert!(is_crate_manifest("[package]\nname = \"a\"\n"));
        assert!(!is_crate_manifest("[workspace]\n[workspace.package]\n"));
        assert!(has_licence_line("license = \"MIT OR Apache-2.0\"\n"));
        assert!(!has_licence_line("# license = \"MIT OR Apache-2.0\"\n"));
        assert!(!has_licence_line("license.workspace = true\n"));
    }
}
