//! `cargo xtask check-repo`: rules about what this repository may track.
//!
//! Ontology and standards files are never committed here. Profile assets
//! are fetched and identified by SHA-256 instead. Every crate manifest
//! carries the repository's licence expression, and this tool never depends
//! on the `obm-profile` crate.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use crate::env;
use crate::text::shown;

/// The licence line every crate manifest must contain.
const LICENCE_LINE: &str = "license = \"MIT OR Apache-2.0\"";

/// The manifest of this tool, as git names it.
const XTASK_MANIFEST: &str = "xtask/Cargo.toml";

/// The default cache folder, as git names it, with its trailing separator.
const CACHE_DIR_PREFIX: &str = ".obm-cache/";

/// The one file git may track in the cache folder. It is empty, and it is
/// there so that the folder exists in every checkout: the build script of
/// `obm-profile` can only watch a folder that exists.
const CACHE_MARKER: &str = ".obm-cache/.gitkeep";

/// File name suffixes of RDF serialisations and stores, which is how
/// ontologies are distributed. They may never be tracked.
const RDF_SUFFIXES: &[&str] = &[
    "ttl", "turtle", "rdf", "rdfxml", "owl", "nt", "ntriples", "nq", "nquads", "n3", "trig",
    "trix", "hdt", "shacl",
];

/// File name suffixes of archives and compressed files, which could hide an
/// ontology or standards file. They may never be tracked.
const ARCHIVE_SUFFIXES: &[&str] = &[
    "zip", "gz", "tgz", "tar", "bz2", "tbz", "tbz2", "xz", "txz", "zst", "7z", "rar",
];

/// File name suffixes of compiled Python, which embed the absolute path of
/// the checkout they were made in. They may never be tracked, nor anything
/// in a `__pycache__` folder.
const COMPILED_SUFFIXES: &[&str] = &["pyc", "pyo"];

/// Returns true if a file with this suffix may never be tracked.
fn always_forbidden(suffix: &str) -> bool {
    RDF_SUFFIXES.contains(&suffix) || ARCHIVE_SUFFIXES.contains(&suffix)
}

/// File name suffixes that may be tracked only at a path listed in
/// [`EXCEPTIONS`]: JSON-LD, which carries ontologies but also plain test
/// vectors, and PDF, which is how standards are distributed.
const FORBIDDEN_UNLESS_EXCEPTED: &[&str] = &["jsonld", "pdf"];

/// One tracked path that is allowed to carry a suffix from
/// [`FORBIDDEN_UNLESS_EXCEPTED`].
struct Exception {
    /// The exact path, as git names it, with `/` separators.
    path: &'static str,
    /// Why this file is neither an ontology nor a standards file.
    reason: &'static str,
}

/// The reviewed list of exceptions. Adding a line here is the one way to
/// track a `.jsonld` or `.pdf` file.
const EXCEPTIONS: &[Exception] = &[];

/// Returns the dot-suffixes of the file name of `path`, lowercased, with
/// surrounding whitespace removed. `a/Model.TTL.gz ` gives `ttl` and `gz`,
/// and a file named `.ttl` gives `ttl`.
fn suffixes(path: &str) -> Vec<String> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.trim()
        .to_lowercase()
        .split('.')
        .skip(1)
        .map(|suffix| suffix.trim().to_owned())
        .filter(|suffix| !suffix.is_empty())
        .collect()
}

/// Returns why `path` may not be tracked, or `None` if it may.
fn forbidden(path: &str, exceptions: &[Exception]) -> Option<String> {
    let suffixes = suffixes(path);
    let in_cache_folder = path
        .split(['/', '\\'])
        .any(|part| part.trim() == "__pycache__");
    if in_cache_folder
        || suffixes
            .iter()
            .any(|suffix| COMPILED_SUFFIXES.contains(&suffix.as_str()))
    {
        return Some(format!(
            "{path}: compiled Python files are not committed; they embed local paths and change on every run"
        ));
    }
    if let Some(suffix) = suffixes.iter().find(|suffix| always_forbidden(suffix)) {
        return Some(format!(
            "{path}: `.{suffix}` files (ontology files and archives) are not committed to this repository"
        ));
    }
    let suffix = suffixes
        .iter()
        .find(|suffix| FORBIDDEN_UNLESS_EXCEPTED.contains(&suffix.as_str()))?;
    if exceptions.iter().any(|exception| exception.path == path) {
        return None;
    }
    Some(format!(
        "{path}: `.{suffix}` files (ontology or standards files) are not committed to this \
         repository unless the path is listed, with a reason, in the exceptions of the \
         tracked-file check"
    ))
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

/// Returns true if `manifest` names the `obm-profile` crate as a dependency
/// of any kind: as a key, as a table, or as the package behind another name.
fn depends_on_obm_profile(manifest: &str) -> bool {
    manifest.lines().any(|line| {
        let line = line.split('#').next().unwrap_or("").trim();
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        line.starts_with("obm-profile")
            || line.starts_with("\"obm-profile\"")
            || (line.starts_with('[') && line.contains("obm-profile"))
            || compact.contains("package=\"obm-profile\"")
    })
}

/// The file that stands for "no configuration".
pub const NO_CONFIG: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Returns a `git` command that runs in `root`, as every check of the gate
/// runs git.
///
/// - Every `GIT_*` variable is removed: `GIT_DIR`, `GIT_WORK_TREE`,
///   `GIT_INDEX_FILE` and their like could point git at another repository
///   or index, as they do inside a git hook.
/// - The system and global configuration are not read
///   (`GIT_CONFIG_NOSYSTEM`, `GIT_CONFIG_GLOBAL`). The checks only read the
///   repository, which needs neither. What is carried over is the user's
///   global ignore file, so that files a contributor ignores everywhere are
///   ignored here too, as they are by `git status`: the global
///   `core.excludesFile` when it is set, and otherwise git's own default,
///   `$XDG_CONFIG_HOME/git/ignore` or `~/.config/git/ignore`, which git
///   reads when that setting is unset. Ignoring hides only untracked files,
///   and the checks that an untracked file could fool also look at ignored
///   files ([`crate::tree::Tree::hidden`]). The repository's own
///   configuration is still read: it is part of the checkout.
/// - Replacement objects are ignored (`--no-replace-objects`), so that
///   `git replace` cannot show other content than what was committed, and
///   the file system monitor and the untracked cache are off, so that git
///   looks at the files themselves.
/// - `root` is marked as a safe directory for this one command, so that the
///   checks also work in a checkout owned by another user, as in some CI
///   containers.
pub fn git_at(root: &Path) -> Command {
    git_with(root, &env::parent(), global_excludes())
}

/// [`git_at`] with the given parent environment and global ignore file:
/// `excludes` is passed as `core.excludesFile`, and with `None` git uses its
/// default file. [`NO_CONFIG`] there means no global ignore file at all.
pub fn git_with(root: &Path, parent: &[(OsString, OsString)], excludes: Option<&OsStr>) -> Command {
    let real_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut git = Command::new("git");
    env::set(&mut git, parent, env::strips_for_git);
    git.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", NO_CONFIG)
        .arg("--no-replace-objects")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
        ])
        .arg("-c")
        .arg(format!("safe.directory={}", real_root.display()));
    if let Some(file) = excludes {
        let mut setting = OsString::from("core.excludesFile=");
        setting.push(file);
        git.arg("-c").arg(setting);
    }
    git.arg("-C").arg(root);
    git
}

/// The `core.excludesFile` of the global git configuration, read once.
fn global_excludes() -> Option<&'static OsStr> {
    static EXCLUDES: OnceLock<Option<OsString>> = OnceLock::new();
    EXCLUDES
        .get_or_init(|| {
            let mut git = Command::new("git");
            env::set(&mut git, &env::parent(), env::strips_for_git);
            let output = git
                .args(["config", "--global", "--path", "--get", "core.excludesFile"])
                .output()
                .ok()?;
            let text = String::from_utf8(output.stdout).ok()?;
            let path = text.trim_end_matches(['\n', '\r']);
            (output.status.success() && !path.is_empty()).then(|| OsString::from(path))
        })
        .as_deref()
}

/// Lists the files the given `git` command tracks, including files that are
/// staged but not yet committed.
fn tracked_files(mut git: Command) -> Result<Vec<String>, String> {
    let output = git
        .args(["ls-files", "-z"])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            shown(String::from_utf8_lossy(&output.stderr).trim())
        ));
    }
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

/// Returns every rule violation among the files `git` tracks under `root`.
fn violations(root: &Path, git: Command) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for path in tracked_files(git)? {
        if let Some(reason) = forbidden(&path, EXCEPTIONS) {
            found.push(reason);
        } else if path.starts_with(CACHE_DIR_PREFIX) && path != CACHE_MARKER {
            found.push(format!(
                "{path}: nothing in the cache folder is committed except `{CACHE_MARKER}`"
            ));
        }
        if path.rsplit('/').next() == Some("Cargo.toml") {
            // A tracked file can be deleted in the working tree; that is not
            // a problem with its content.
            let Ok(manifest) = fs::read_to_string(root.join(&path)) else {
                continue;
            };
            if is_crate_manifest(&manifest) && !has_licence_line(&manifest) {
                found.push(format!("{path}: missing `{LICENCE_LINE}`"));
            }
            if path == XTASK_MANIFEST && depends_on_obm_profile(&manifest) {
                found.push(format!(
                    "{path}: xtask must not depend on obm-profile. That crate's build fails \
                     when the cache holds a bad asset, and xtask is the tool that repairs \
                     the cache, so it has to build in that state"
                ));
            }
        }
    }
    Ok(found)
}

/// Checks the tracked files under `root` against the repository's rules.
pub fn check_repo(root: &Path) -> Result<(), String> {
    let found = violations(root, git_at(root))?;
    if found.is_empty() {
        for exception in EXCEPTIONS {
            println!(
                "check-repo: {} is tracked by exception: {}",
                exception.path, exception.reason
            );
        }
        println!("check-repo: ok");
        Ok(())
    } else {
        Err(format!(
            "check-repo found {} problem(s):\n  {}",
            found.len(),
            found
                .iter()
                .map(|line| shown(line))
                .collect::<Vec<_>>()
                .join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{
        CACHE_MARKER, EXCEPTIONS, Exception, FORBIDDEN_UNLESS_EXCEPTED, always_forbidden,
        depends_on_obm_profile, forbidden, has_licence_line, is_crate_manifest, suffixes,
        tracked_files, violations,
    };
    use crate::tree::fixture::{isolated_git, workspace_root};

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
        let status = isolated_git(dir).args(args).status().expect("run git");
        assert!(status.success(), "git {args:?} failed");
    }

    #[test]
    fn this_repository_follows_its_own_rules() {
        let root = workspace_root();
        let found = violations(&root, isolated_git(&root)).expect("list tracked files");
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn the_cache_folder_is_tracked_through_its_empty_marker_only() {
        let root = workspace_root();
        let tracked = tracked_files(isolated_git(&root)).expect("list tracked files");
        assert!(
            tracked.iter().any(|path| path == CACHE_MARKER),
            "{CACHE_MARKER} must be tracked so that the cache folder exists in every checkout"
        );
        let marker = fs::read(root.join(CACHE_MARKER)).expect("read the marker");
        assert!(marker.is_empty(), "{CACHE_MARKER} must be empty");
    }

    #[test]
    fn a_file_committed_into_the_cache_folder_fails_the_check() {
        let dir = scratch_repo("cache-folder");
        fs::create_dir_all(dir.join(".obm-cache/profile")).expect("create folder");
        fs::write(dir.join(CACHE_MARKER), "").expect("write file");
        fs::write(dir.join(".obm-cache/profile/asset.bin"), "x").expect("write file");
        fs::write(dir.join(".obm-cache/notes.md"), "x").expect("write file");
        git(&dir, &["add", "."]);
        let found = violations(&dir, isolated_git(&dir)).expect("list tracked files");
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(found[0].starts_with(".obm-cache/notes.md:"), "{found:#?}");
        assert!(
            found[1].starts_with(".obm-cache/profile/asset.bin:"),
            "{found:#?}"
        );

        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn suffixes_are_every_dot_suffix_of_the_trimmed_lowercased_name() {
        assert_eq!(suffixes("a.b/Model.TTL.gz"), ["ttl", "gz"]);
        assert_eq!(suffixes(".ttl"), ["ttl"]);
        assert_eq!(suffixes("dir/x.ttl "), ["ttl"]);
        assert_eq!(suffixes("x.ttl ."), ["ttl"]);
        assert_eq!(suffixes("ttl"), Vec::<String>::new());
        assert_eq!(suffixes("folder.ttl/readme"), Vec::<String>::new());
    }

    #[test]
    fn ontology_files_and_archives_are_forbidden() {
        for path in [
            "Brick.ttl",
            "assets/Brick+imports.ttl",
            "deep/folder/model.TTL",
            "schema.owl",
            "graph.rdf",
            "graph.rdfxml",
            "graph.nt",
            "graph.ntriples",
            "graph.nq",
            "graph.nquads",
            "graph.n3",
            "graph.trig",
            "graph.trix",
            "shapes.shacl",
            // Hidden behind another suffix, or with no stem at all.
            "x.ttl.gz",
            "x.ttl.bak",
            ".ttl",
            "assets/.ttl",
            // Trailing whitespace and a trailing dot.
            "x.ttl ",
            "x.ttl.",
            // Archives.
            "bundle.zip",
            "bundle.tar",
            "bundle.tar.gz",
            "bundle.tgz",
            "bundle.tar.xz",
            "bundle.zst",
            "bundle.7z",
            // Compiled Python.
            "spec/generator/__pycache__/canon.cpython-315.pyc",
            "tool.pyc",
            "tool.pyo",
            "spec/__pycache__/notes.txt",
        ] {
            assert!(forbidden(path, &[]).is_some(), "{path:?} must be forbidden");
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
            "folder.ttl/readme.md",
            ".gitignore",
            ".config/nextest.toml",
            "data/vectors.json",
            "spec/evidence/generator/gen.py",
            "pycache/readme.md",
        ] {
            assert_eq!(forbidden(path, &[]), None, "{path} must be allowed");
        }
    }

    #[test]
    fn json_ld_and_pdf_are_forbidden_unless_the_exact_path_is_excepted() {
        let exceptions = [Exception {
            path: "tests/vectors/case.jsonld",
            reason: "a hand-written test vector",
        }];
        assert!(forbidden("context.jsonld", &[]).is_some());
        assert!(forbidden("docs/standard.pdf", &[]).is_some());
        assert_eq!(forbidden("tests/vectors/case.jsonld", &exceptions), None);
        assert!(forbidden("tests/vectors/other.jsonld", &exceptions).is_some());
        assert!(forbidden("docs/standard.pdf", &exceptions).is_some());
    }

    #[test]
    fn an_exception_cannot_allow_an_ontology_file_or_an_archive() {
        let exceptions = [
            Exception {
                path: "assets/model.ttl",
                reason: "not allowed whatever the reason",
            },
            Exception {
                path: "assets/case.jsonld.gz",
                reason: "not allowed whatever the reason",
            },
        ];
        assert!(forbidden("assets/model.ttl", &exceptions).is_some());
        assert!(forbidden("assets/case.jsonld.gz", &exceptions).is_some());
    }

    #[test]
    fn every_listed_exception_is_needed_and_has_a_reason() {
        for exception in EXCEPTIONS {
            assert!(
                !exception.reason.trim().is_empty(),
                "{} needs a reason",
                exception.path
            );
            assert!(
                forbidden(exception.path, &[]).is_some(),
                "{} does not need an exception",
                exception.path
            );
            assert_eq!(
                forbidden(exception.path, EXCEPTIONS),
                None,
                "{} cannot be excepted",
                exception.path
            );
        }
    }

    #[test]
    fn the_two_suffix_lists_do_not_overlap() {
        for suffix in FORBIDDEN_UNLESS_EXCEPTED {
            assert!(!always_forbidden(suffix), "{suffix}");
        }
    }

    #[test]
    fn adding_an_ontology_file_fails_the_check() {
        let dir = scratch_repo("ttl");
        fs::write(dir.join("README.md"), "ok\n").expect("write file");
        git(&dir, &["add", "README.md"]);
        assert_eq!(violations(&dir, isolated_git(&dir)), Ok(Vec::new()));

        fs::create_dir_all(dir.join("assets")).expect("create folder");
        fs::write(dir.join("assets/added.ttl"), "placeholder\n").expect("write file");
        git(&dir, &["add", "assets/added.ttl"]);
        let found = violations(&dir, isolated_git(&dir)).expect("list tracked files");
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
        let found = violations(&dir, isolated_git(&dir)).expect("list tracked files");
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with("b/Cargo.toml:"), "{found:#?}");

        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn an_xtask_that_depends_on_obm_profile_fails_the_check() {
        let dir = scratch_repo("xtask-dependency");
        fs::create_dir_all(dir.join("xtask")).expect("create folder");
        fs::write(
            dir.join("xtask/Cargo.toml"),
            "[package]\nname = \"xtask\"\nlicense = \"MIT OR Apache-2.0\"\n\n\
             [dependencies]\nobm-profile = { path = \"../crates/obm-profile\" }\n",
        )
        .expect("write file");
        git(&dir, &["add", "."]);
        let found = violations(&dir, isolated_git(&dir)).expect("list tracked files");
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("xtask/Cargo.toml: xtask must not depend on obm-profile"),
            "{found:#?}"
        );

        fs::remove_dir_all(dir).expect("remove scratch folder");
    }

    #[test]
    fn every_way_of_naming_the_dependency_is_seen() {
        for manifest in [
            "[dependencies]\nobm-profile = \"0.1\"\n",
            "[dependencies]\nobm-profile.workspace = true\n",
            "[dependencies]\n\"obm-profile\" = \"0.1\"\n",
            "[dependencies.obm-profile]\npath = \"../crates/obm-profile\"\n",
            "[build-dependencies]\n  obm-profile = { workspace = true }\n",
            "[dependencies]\nprofile = { package = \"obm-profile\", version = \"0.1\" }\n",
            "[dependencies]\nprofile = { package=\"obm-profile\" }\n",
        ] {
            assert!(depends_on_obm_profile(manifest), "{manifest}");
        }
        for manifest in [
            "[dependencies]\nsha2 = \"0.11\"\n",
            "[dependencies]\n# obm-profile = \"0.1\"\n",
            "[package]\ndescription = \"Tasks around obm-profile assets\"\n",
        ] {
            assert!(!depends_on_obm_profile(manifest), "{manifest}");
        }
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
