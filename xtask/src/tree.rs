//! The tree a gate check looks at: a root folder and the files in it.
//!
//! The gate lists files with `git ls-files`; tests build a small tree in a
//! temporary folder and walk it. A check sees no difference.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::text::shown;

/// One thing a check found wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file, relative to the root, with `/` separators.
    pub path: String,
    /// The line, when the fault is on one.
    pub line: Option<usize>,
    /// What is wrong and what to do about it.
    pub message: String,
}

impl Finding {
    /// A finding about a whole file.
    pub fn file(path: &str, message: impl Into<String>) -> Self {
        Self {
            path: path.to_owned(),
            line: None,
            message: message.into(),
        }
    }

    /// A finding on one line of a file.
    pub fn line(path: &str, line: usize, message: impl Into<String>) -> Self {
        Self {
            path: path.to_owned(),
            line: Some(line),
            message: message.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(
                f,
                "{}:{}: {}",
                shown(&self.path),
                line,
                shown(&self.message)
            ),
            None => write!(f, "{}: {}", shown(&self.path), shown(&self.message)),
        }
    }
}

/// A root folder and the files under it that the checks cover.
#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
    files: Vec<String>,
}

impl Tree {
    /// The files git knows in `root`: tracked files, and new files that are
    /// not ignored, so a check sees a file before its first `git add`. A
    /// tracked file deleted in the working tree is left out. A tracked path
    /// that exists but is not a regular file (a submodule, a symlink to a
    /// folder) is an error: its content would escape every check.
    ///
    /// `git` makes a `git` command that runs in `root`.
    pub fn from_git(root: &Path, git: &dyn Fn() -> Command) -> Result<Self, String> {
        let tracked = git_ls_files(git(), &["--cached"])?;
        let mut files = regular_files(root, &tracked)?;
        let untracked = git_ls_files(git(), &["--others", "--exclude-standard"])?;
        files.extend(
            untracked
                .into_iter()
                .filter(|path| root.join(path).is_file()),
        );
        files.sort();
        files.dedup();
        Ok(Self {
            root: root.to_owned(),
            files,
        })
    }

    /// Every file under `root`, found by walking it. For fixture trees.
    #[cfg(test)]
    pub fn from_walk(root: &Path) -> Result<Self, String> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
            let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for entry in entries {
                let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
                let name = entry.file_name().to_string_lossy().into_owned();
                let relative = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                if entry.path().is_dir() {
                    walk(&entry.path(), &relative, out)?;
                } else {
                    out.push(relative);
                }
            }
            Ok(())
        }
        let mut files = Vec::new();
        walk(root, "", &mut files)?;
        files.sort();
        Ok(Self {
            root: root.to_owned(),
            files,
        })
    }

    /// The root folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The files, relative to the root, sorted, with `/` separators.
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The files on disk under the root that `wanted` picks by path but that
    /// the tree does not list: files git ignores. A check whose files are
    /// read by a tool from the disk, ignored or not, uses this to see them.
    /// The `.git` folders and the build output folder `target` at the root
    /// are not searched, and symlinks are not followed. `wanted` decides on
    /// the name; the checks that call this compare names without regard to
    /// ASCII case.
    pub fn hidden(&self, wanted: &dyn Fn(&str) -> bool) -> Result<Vec<String>, String> {
        fn walk(
            tree: &Tree,
            dir: &Path,
            prefix: &str,
            wanted: &dyn Fn(&str) -> bool,
            out: &mut Vec<String>,
        ) -> Result<(), String> {
            let entries = fs::read_dir(dir)
                .map_err(|e| format!("cannot list {}: {e}", shown(&dir.display().to_string())))?;
            for entry in entries {
                let entry = entry.map_err(|e| format!("cannot list a folder: {e}"))?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case(".git") || (prefix.is_empty() && name == "target") {
                    continue;
                }
                let relative = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                let kind = entry
                    .file_type()
                    .map_err(|e| format!("cannot read {}: {e}", shown(&relative)))?;
                if kind.is_dir() {
                    walk(tree, &entry.path(), &relative, wanted, out)?;
                } else if wanted(&relative) && !tree.has(&relative) {
                    out.push(relative);
                }
            }
            Ok(())
        }
        let mut out = Vec::new();
        walk(self, &self.root, "", wanted, &mut out)?;
        out.sort();
        Ok(out)
    }

    /// Whether `path` is one of the files.
    pub fn has(&self, path: &str) -> bool {
        self.files
            .binary_search_by(|file| file.as_str().cmp(path))
            .is_ok()
    }

    /// The bytes of a file.
    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        fs::read(self.root.join(path)).map_err(|e| format!("cannot read {}: {e}", shown(path)))
    }

    /// The text of a file, which must be UTF-8.
    pub fn read(&self, path: &str) -> Result<String, String> {
        String::from_utf8(self.read_bytes(path)?)
            .map_err(|_| format!("{} is not UTF-8", shown(path)))
    }
}

/// The paths `git ls-files -z <args>` prints.
fn git_ls_files(mut git: Command, args: &[&str]) -> Result<Vec<String>, String> {
    let output = git
        .args(["ls-files", "-z"])
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git (is it installed?): {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git ls-files failed: {}", shown(stderr.trim())));
    }
    let listing = String::from_utf8(output.stdout)
        .map_err(|_| "git ls-files printed a path that is not UTF-8".to_owned())?;
    Ok(listing
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The tracked paths that are regular files. A path that is gone is left
/// out; one that exists as anything else is an error.
fn regular_files(root: &Path, tracked: &[String]) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    let mut irregular = Vec::new();
    for path in tracked {
        let full = root.join(path);
        if full.is_file() {
            files.push(path.clone());
        } else if full.exists() {
            irregular.push(path.as_str());
        }
    }
    if irregular.is_empty() {
        Ok(files)
    } else {
        Err(format!(
            "tracked but not a regular file (a submodule, or a symlink to a folder), so no \
             check can read it: {}",
            shown(&irregular.join(", "))
        ))
    }
}

/// The last component of a `/`-separated path.
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The extension of a `/`-separated path, without the dot.
pub fn extension(path: &str) -> Option<&str> {
    let name = file_name(path);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => Some(ext),
        _ => None,
    }
}

/// Fixture trees and an isolated `git`, for tests.
#[cfg(test)]
pub mod fixture {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::Tree;
    use crate::repo::git_with;

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    /// The root manifest of [`Fixture::workspace`].
    pub const WORKSPACE: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n\
                                 [workspace.lints.rust]\nunsafe_code = \"forbid\"\n\
                                 missing_docs = \"deny\"\n\n[workspace.lints.clippy]\n\
                                 all = { level = \"deny\", priority = -1 }\n";

    /// Returns a `git` command for `dir` that cannot be redirected by the
    /// environment of whoever runs the tests.
    ///
    /// Inside a git hook, variables such as `GIT_DIR` and `GIT_INDEX_FILE`
    /// point at the repository the hook runs for, and a test that ran
    /// `git add` with them set would write to that repository's index. So,
    /// as for the gate's own git, every `GIT_*` variable is removed and
    /// neither the system nor the global configuration is read; unlike the
    /// gate's, not even the global ignore file is carried over.
    pub fn isolated_git(dir: &Path) -> Command {
        git_with(
            dir,
            &crate::env::parent(),
            Some(std::ffi::OsStr::new(crate::repo::NO_CONFIG)),
        )
    }

    /// A small tree of files to run a check over, in a temporary folder
    /// outside this repository, removed when dropped.
    pub struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        /// An empty tree in a fresh temporary folder.
        pub fn new() -> Self {
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("obm-xtask-tree-{}-{unique}", std::process::id()));
            // A leftover from a killed run with the same process id.
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("create the fixture folder");
            Self { root }
        }

        /// A tree that is a cargo workspace: a root manifest with members
        /// `crates/*` and the workspace lints the gate requires.
        pub fn workspace() -> Self {
            Self::new().file("Cargo.toml", WORKSPACE)
        }

        /// Adds a package manifest in `dir`, named after the folder, that
        /// inherits the workspace lints, followed by `extra`. The crate root
        /// is added with [`Fixture::file`].
        pub fn package(self, dir: &str, extra: &str) -> Self {
            let name = dir.rsplit('/').next().expect("a folder name");
            let manifest = format!(
                "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
                 [lints]\nworkspace = true\n\n{extra}"
            );
            self.file(&format!("{dir}/Cargo.toml"), &manifest)
        }

        /// The root folder.
        pub fn root(&self) -> &Path {
            &self.root
        }

        /// Adds a file, creating its folders.
        pub fn file(self, path: &str, content: &str) -> Self {
            let full = self.root.join(path);
            fs::create_dir_all(full.parent().expect("a file has a parent"))
                .expect("create fixture folders");
            fs::write(full, content).expect("write a fixture file");
            self
        }

        /// Runs `git` in the tree, isolated from the caller's environment.
        pub fn git(&self, args: &[&str]) {
            let status = isolated_git(&self.root)
                .args(args)
                .status()
                .expect("run git");
            assert!(status.success(), "git {args:?} failed");
        }

        /// The tree as a check sees it.
        pub fn tree(&self) -> Tree {
            Tree::from_walk(&self.root).expect("walk the fixture")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    /// This process's environment with `XDG_CONFIG_HOME` pointing at a
    /// folder whose git ignore file ignores every JSON and Python file.
    pub fn hostile_ignore(home: &Fixture) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        let mut parent: Vec<_> = crate::env::parent()
            .into_iter()
            .filter(|(name, _)| name != "XDG_CONFIG_HOME")
            .collect();
        parent.push(("XDG_CONFIG_HOME".into(), home.root().into()));
        parent
    }

    /// The root of this repository.
    pub fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask lives one level under the workspace root")
            .to_path_buf()
    }

    /// This repository as the gate sees it.
    pub fn this_repository() -> Tree {
        let root = workspace_root();
        Tree::from_git(&root, &|| isolated_git(&root)).expect("list the repository's files")
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{Fixture, isolated_git, this_repository};
    use super::*;

    #[test]
    fn a_fixture_lists_its_files_sorted() {
        let fixture = Fixture::new()
            .file("b/two.rs", "")
            .file("a.toml", "x = 1\n");
        let tree = fixture.tree();
        assert_eq!(tree.files(), ["a.toml", "b/two.rs"]);
        assert!(tree.has("b/two.rs"));
        assert!(!tree.has("b"));
        assert_eq!(tree.read("a.toml").unwrap(), "x = 1\n");
    }

    #[test]
    fn git_lists_tracked_and_new_files_but_not_ignored_or_deleted_ones() {
        let fixture = Fixture::new()
            .file(".gitignore", "/target\n")
            .file("tracked.rs", "")
            .file("deleted.rs", "")
            .file("target/built.rs", "");
        fixture.git(&["init", "--quiet"]);
        fixture.git(&["add", "."]);
        let fixture = fixture.file("new.rs", "");
        fs::remove_file(fixture.root().join("deleted.rs")).expect("delete a file");
        let tree = Tree::from_git(fixture.root(), &|| isolated_git(fixture.root())).unwrap();
        assert_eq!(tree.files(), [".gitignore", "new.rs", "tracked.rs"]);
    }

    #[test]
    fn a_tracked_path_that_is_not_a_regular_file_is_an_error() {
        let fixture = Fixture::new().file("a.rs", "").file("vendor/lib/x.rs", "");
        let listed = |paths: &[&str]| {
            let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
            regular_files(fixture.root(), &paths)
        };
        assert_eq!(
            listed(&["a.rs", "vendor/lib/x.rs"]).unwrap(),
            ["a.rs", "vendor/lib/x.rs"]
        );
        // Deleted in the working tree: left out.
        assert_eq!(listed(&["a.rs", "gone.rs"]).unwrap(), ["a.rs"]);
        // A folder where one path is tracked: a submodule.
        assert_eq!(
            listed(&["a.rs", "vendor/lib"]).unwrap_err(),
            "tracked but not a regular file (a submodule, or a symlink to a folder), so no \
             check can read it: vendor/lib"
        );
    }

    #[test]
    fn names_and_extensions() {
        assert_eq!(file_name("crates/a/src/lib.rs"), "lib.rs");
        assert_eq!(extension("crates/a/src/lib.rs"), Some("rs"));
        assert_eq!(extension(".gitignore"), None);
        assert_eq!(extension("Makefile"), None);
        assert_eq!(extension(".github/workflows/ci.yml"), Some("yml"));
    }

    #[test]
    fn findings_print_as_path_line_message() {
        assert_eq!(Finding::line("a.rs", 3, "bad").to_string(), "a.rs:3: bad");
        assert_eq!(Finding::file("a.rs", "bad").to_string(), "a.rs: bad");
    }

    #[test]
    fn the_test_git_reads_no_ignore_file_of_the_user() {
        let home = Fixture::new().file("git/ignore", "*.json\n*.py\n");
        let fixture = Fixture::new().file("a.json", "{}").file("b.py", "");
        fixture.git(&["init", "--quiet"]);
        let parent = super::fixture::hostile_ignore(&home);
        // Plain git with no global configuration still reads the default
        // ignore file.
        let mut plain = std::process::Command::new("git");
        crate::env::set(&mut plain, &parent, crate::env::strips_for_git);
        let listed = plain
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .arg("-C")
            .arg(fixture.root())
            .args(["ls-files", "--others", "--exclude-standard"])
            .output()
            .expect("run git");
        assert_eq!(listed.stdout, b"", "the seed does not work");
        // The fixtures' git does not.
        let git = || {
            crate::repo::git_with(
                fixture.root(),
                &parent,
                Some(std::ffi::OsStr::new(crate::repo::NO_CONFIG)),
            )
        };
        let tree = Tree::from_git(fixture.root(), &git).unwrap();
        assert_eq!(tree.files(), ["a.json", "b.py"]);
    }

    #[test]
    fn this_repository_lists_this_file_and_no_build_output() {
        let tree = this_repository();
        assert!(tree.has("xtask/src/tree.rs"));
        assert!(tree.files().iter().all(|file| !file.starts_with("target/")));
    }
}
