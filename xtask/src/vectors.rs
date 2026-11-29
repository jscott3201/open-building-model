//! The `vectors` step: the committed evidence test vectors are exactly what
//! the committed generator writes.
//!
//! The step never writes, deletes or renames anything in the repository.
//!
//! 1. It checks that the repository root is the top of its git checkout,
//!    that it has a commit, and that `spec/evidence/vectors` and the folders
//!    above it are real folders, not symlinks.
//! 2. It copies the last commit's `spec/evidence/generator/` out of git's
//!    object store into a fresh temporary folder outside the repository and
//!    runs that copy with `python3 -I -B`, without any `PYTHON*` variable,
//!    in a second temporary folder: neither an edit in the working tree, nor
//!    a stray module beside the scripts, nor `PYTHONPATH` changes what runs.
//!    A generator folder in the working tree that differs from the commit
//!    fails the step first, so that nobody believes their edit was checked.
//! 3. It checks the generator's output against itself: the files under
//!    `valid/` and `invalid/` are exactly the ones the generated
//!    `manifest.json` lists, each once and in the folder its verdict names.
//!    The crate's tests read only what the manifest lists, so this is where
//!    an unlisted vector is caught.
//! 4. It hashes every generated file as git would store it, unchanged
//!    (`git hash-object --no-filters`), and fails unless the last commit
//!    (`git ls-tree HEAD`), the index (`git ls-files --stage`) and the
//!    working tree hold exactly those files under `spec/evidence/vectors/`:
//!    the same set, the same object ids, every one a plain `100644` file,
//!    the same bytes on disk, and no untracked file that git does not
//!    ignore. The committed bytes are compared themselves, so neither
//!    `assume-unchanged`, `skip-worktree`, a clean filter nor stale stat
//!    data can hide a difference. Ignored files there, such as `.DS_Store`,
//!    are left alone.
//!
//! The temporary folder is removed when the step ends, pass or fail; only a
//! process killed by a signal can leave it behind, in the system's
//! temporary folder.
//!
//! What it cannot prevent: the committed generator is a program, and one
//! that writes outside the folder it is given could change files anywhere.
//! A relative path lands in the temporary folder, and a change under
//! `spec/evidence/vectors/` is caught by the comparison, which runs after
//! it; a change elsewhere is not.

mod git;
mod manifest;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::env;
use crate::repo::git_at;
use crate::text::shown;

/// The Python interpreter the step runs.
const PYTHON: &str = "python3";

/// The generator folder, from the repository root.
const GENERATOR_DIR: &str = "spec/evidence/generator";

/// The generator script, from the repository root.
const GENERATOR: &str = "spec/evidence/generator/gen.py";

/// The RFC 8785 check script, from the repository root.
const CHECKER: &str = "spec/evidence/generator/check_rfc8785.py";

/// The folder of committed vectors, from the repository root.
const VECTORS: &str = "spec/evidence/vectors";

/// How many problems a failure lists before it only counts the rest.
const SHOWN: usize = 20;

/// The commands of the step, for messages.
pub const COMMANDS: &[&str] = &[
    "git cat-file --batch: HEAD's spec/evidence/generator into <temporary folder>",
    "python3 -I -B <temporary folder>/spec/evidence/generator/gen.py <temporary folder>/vectors",
    "python3 -I -B <temporary folder>/spec/evidence/generator/check_rfc8785.py \
     <temporary folder>/vectors",
    "compare <temporary folder>/vectors with HEAD, the index and the working tree of \
     spec/evidence/vectors",
];

/// Runs the step in the repository at `root`.
pub fn check(root: &Path) -> Result<(), String> {
    run(
        root,
        PYTHON,
        &std::env::temp_dir(),
        &|| git_at(root),
        &env::parent(),
    )
}

/// Runs the step with the given interpreter, parent of the temporary
/// folder, `git` command maker and parent environment for Python.
fn run(
    root: &Path,
    python: &str,
    temp: &Path,
    git: &dyn Fn() -> Command,
    parent: &[(OsString, OsString)],
) -> Result<(), String> {
    let root = fs::canonicalize(root).map_err(|error| {
        format!(
            "cannot resolve `{}`: {error}",
            shown(&root.display().to_string())
        )
    })?;
    is_top_of_checkout(&root, git)?;
    if !git::has_head(git)? {
        return Err("the repository has no commit yet, so there is nothing to compare with".into());
    }
    plain_folders(&root)?;
    let scratch = Scratch::new(temp, &root)?;
    let source = scratch.path().join("source");
    let generator = committed_generator(&root, git)?;
    for (path, bytes) in &generator {
        let file = source.join(path);
        let folder = file.parent().ok_or("a generator file has no folder")?;
        fs::create_dir_all(folder)
            .and_then(|()| fs::write(&file, bytes))
            .map_err(|error| format!("cannot copy the generator: {error}"))?;
    }
    let out = scratch.path().join("vectors");
    let work = scratch.path().join("work");
    fs::create_dir(&work).map_err(|error| format!("cannot create a temporary folder: {error}"))?;
    let python = Python {
        program: python,
        source: &source,
        work: &work,
        parent,
    };
    python.run(GENERATOR, &out)?;
    python.run(CHECKER, &out)?;
    let generated = generated_files(&out)?;
    manifest::check(&generated)?;
    let problems = compare(&root, &generated, git)?;
    drop(scratch);
    if problems.is_empty() {
        return Ok(());
    }
    Err(failure(&problems))
}

/// Fails unless git's top folder for `root` is `root` itself: from inside
/// another repository, git would compare with the wrong one.
fn is_top_of_checkout(root: &Path, git: &dyn Fn() -> Command) -> Result<(), String> {
    let top = git::top_folder(git)?;
    let top = Path::new(&top);
    let top = fs::canonicalize(top).unwrap_or_else(|_| top.to_path_buf());
    if top == root {
        return Ok(());
    }
    Err(format!(
        "`{}` is not the top folder of its git checkout (git's is `{}`), so git cannot say \
         what is committed under `{VECTORS}/`; run the step in a checkout of this repository",
        shown(&root.display().to_string()),
        shown(&top.display().to_string())
    ))
}

/// Fails when the vectors folder or a folder above it is a symlink or not a
/// folder. A missing vectors folder is left to the comparison.
fn plain_folders(root: &Path) -> Result<(), String> {
    let mut path = root.to_path_buf();
    let mut so_far = String::new();
    for part in VECTORS.split('/') {
        path.push(part);
        if !so_far.is_empty() {
            so_far.push('/');
        }
        so_far.push_str(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "`{so_far}` is a symlink; the vectors must be compared where git tracks them, \
                     so it must be a real folder"
                ));
            }
            Ok(meta) if !meta.is_dir() => return Err(format!("`{so_far}` is not a folder")),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound && so_far == VECTORS => {}
            Err(error) => return Err(format!("cannot read `{so_far}`: {error}")),
        }
    }
    Ok(())
}

/// The last commit's generator folder, path by path, after checking that
/// the working tree holds exactly the same: the step runs the committed
/// copy, and an edit that would not be run must not pass unnoticed.
fn committed_generator(
    root: &Path,
    git: &dyn Fn() -> Command,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let committed = git::head_tree(git, GENERATOR_DIR)?;
    if !committed.contains_key(GENERATOR) || !committed.contains_key(CHECKER) {
        return Err(format!(
            "the last commit has no `{GENERATOR}` or no `{CHECKER}`"
        ));
    }
    let mut problems: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut note = |path: &str, reason: &str| {
        problems
            .entry(path.to_owned())
            .or_default()
            .push(reason.to_owned());
    };
    for (path, entry) in &committed {
        if entry.kind != "blob" || !matches!(entry.mode.as_str(), "100644" | "100755") {
            note(path, "is not a plain file in the last commit");
        }
    }
    let ids: Vec<&str> = committed.values().map(|entry| entry.id.as_str()).collect();
    let bytes = git::blobs(git, &ids)?;
    let files: BTreeMap<String, Vec<u8>> = committed.keys().cloned().zip(bytes).collect();
    let index = git::index(git, GENERATOR_DIR)?;
    for (path, staged) in &index {
        match committed.get(path) {
            None => note(path, "is staged but not committed"),
            Some(entry)
                if staged
                    .iter()
                    .any(|s| s.id != entry.id || s.mode != entry.mode) =>
            {
                note(path, "has staged changes that are not committed");
            }
            Some(_) => {}
        }
    }
    for (path, bytes) in &files {
        if !index.contains_key(path) {
            note(path, "is removed from the index, and that is not committed");
        }
        match read_plain(root, path) {
            Ok(Some(found)) if found == *bytes => {}
            Ok(Some(_)) => note(path, "differs from the last commit"),
            Ok(None) => note(path, "is missing from the working tree"),
            Err(reason) => note(path, &reason),
        }
    }
    for path in git::untracked(git, GENERATOR_DIR)? {
        note(&path, "is not committed");
    }
    if problems.is_empty() {
        return Ok(files);
    }
    let mut text = String::from(
        "the generator in the working tree differs from the last commit. The step runs the \
         committed generator, so a change here would not be what is checked; commit it (or \
         undo it) and run the step again:",
    );
    list(&mut text, &problems);
    Err(text)
}

/// A fresh temporary folder outside the repository, removed when dropped.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// Creates a new folder in `temp`, which must not be inside `root`.
    fn new(temp: &Path, root: &Path) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let parent = fs::canonicalize(temp).map_err(|error| {
            format!(
                "cannot use the temporary folder `{}`: {error}",
                shown(&temp.display().to_string())
            )
        })?;
        if parent.starts_with(root) {
            return Err(format!(
                "the temporary folder `{}` is inside the repository; the step writes nothing \
                 there, so point TMPDIR (TEMP on Windows) at a folder outside it",
                shown(&parent.display().to_string())
            ));
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.subsec_nanos());
        for _ in 0..100 {
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(
                "obm-xtask-vectors-{}-{nanos}-{unique}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(format!(
                        "cannot create `{}`: {error}",
                        shown(&path.display().to_string())
                    ));
                }
            }
        }
        Err("cannot create a new temporary folder".to_owned())
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.path) {
            eprintln!(
                "warning: cannot remove the temporary folder `{}`: {error}",
                shown(&self.path.display().to_string())
            );
        }
    }
}

/// How the step runs the committed scripts.
struct Python<'a> {
    /// The interpreter.
    program: &'a str,
    /// The folder the committed generator was copied into.
    source: &'a Path,
    /// The folder Python runs in.
    work: &'a Path,
    /// The environment the step was started with.
    parent: &'a [(OsString, OsString)],
}

impl Python<'_> {
    /// Runs the committed copy of `script` over `out`: isolated from the
    /// environment and the user's site packages (`-I`), without writing
    /// compiled files (`-B`), and without any `PYTHON*` variable.
    fn run(&self, script: &str, out: &Path) -> Result<(), String> {
        let mut command = Command::new(self.program);
        env::set(&mut command, self.parent, env::strips_for_python);
        let status = command
            .args(["-I", "-B"])
            .arg(self.source.join(script))
            .arg(out)
            .current_dir(self.work)
            .status()
            .map_err(|error| start_failure(self.program, &error))?;
        if status.success() {
            return Ok(());
        }
        let code = status
            .code()
            .map_or("a signal".to_owned(), |code| format!("exit code {code}"));
        Err(format!(
            "`{} -I -B <temporary folder>/{script} <temporary folder>/vectors` ended with \
             {code}; nothing in the repository was changed",
            self.program
        ))
    }
}

/// Why the interpreter could not be started, with an install hint when it
/// is missing.
fn start_failure(python: &str, error: &std::io::Error) -> String {
    if error.kind() == ErrorKind::NotFound {
        format!("`{python}` was not found; install Python 3 and put it on the PATH")
    } else {
        format!("cannot start `{python}`: {error}")
    }
}

/// The files the generator wrote under `out`, by `/`-separated path from
/// the repository root, with their bytes and where they are.
fn generated_files(out: &Path) -> Result<BTreeMap<String, (Vec<u8>, PathBuf)>, String> {
    type Files = BTreeMap<String, (Vec<u8>, PathBuf)>;
    fn walk(dir: &Path, prefix: &str, files: &mut Files) -> Result<(), String> {
        let entries = fs::read_dir(dir).map_err(|error| format!("cannot list output: {error}"))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("cannot list output: {error}"))?;
            let name = entry.file_name().into_string().map_err(|name| {
                format!(
                    "the generator wrote a file name that is not UTF-8: {}",
                    shown(&name.to_string_lossy())
                )
            })?;
            let path = format!("{prefix}/{name}");
            if shown(&name) != name {
                return Err(format!(
                    "the generator wrote `{}`, a name with a control or invisible character",
                    shown(&path)
                ));
            }
            let kind = entry
                .file_type()
                .map_err(|error| format!("cannot read `{path}`: {error}"))?;
            if kind.is_dir() {
                walk(&entry.path(), &path, files)?;
            } else if kind.is_file() {
                let bytes = fs::read(entry.path())
                    .map_err(|error| format!("cannot read `{path}`: {error}"))?;
                files.insert(path, (bytes, entry.path()));
            } else {
                return Err(format!(
                    "the generator wrote `{path}`, which is not a plain file or folder"
                ));
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    match fs::symlink_metadata(out) {
        Ok(meta) if meta.is_dir() => walk(out, VECTORS, &mut files)?,
        Ok(_) => return Err("the generator's output is not a folder".to_owned()),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot read the generator's output: {error}")),
    }
    if files.is_empty() {
        return Err(
            "the generator ended successfully but wrote no file; nothing was compared".to_owned(),
        );
    }
    Ok(files)
}

/// Every difference between the generated files and the commit, the index
/// and the working tree, as path and reasons, sorted by path.
fn compare(
    root: &Path,
    generated: &BTreeMap<String, (Vec<u8>, PathBuf)>,
    git: &dyn Fn() -> Command,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let locations: Vec<PathBuf> = generated.values().map(|(_, at)| at.clone()).collect();
    let ids: BTreeMap<&String, String> =
        generated.keys().zip(git::hash(git, &locations)?).collect();
    let committed = git::head_tree(git, VECTORS)?;
    let index = git::index(git, VECTORS)?;
    let untracked = git::untracked(git, VECTORS)?;
    let hidden = git::hidden(git, VECTORS)?;
    let new: Vec<&String> = generated
        .keys()
        .filter(|path| !committed.contains_key(*path))
        .collect();
    let ignored = git::ignored(git, &new)?;
    let mut problems: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut note = |path: &str, reason: String| {
        problems.entry(path.to_owned()).or_default().push(reason);
    };
    for (path, entry) in &committed {
        match (entry.kind.as_str(), entry.mode.as_str()) {
            ("blob", "100644") => {}
            ("blob", "120000") => note(path, "is committed as a symlink, not a file".into()),
            ("commit", _) => note(path, "is committed as a submodule, not a file".into()),
            (_, mode) => note(
                path,
                format!("is committed with mode {mode}; vectors are plain files (100644)"),
            ),
        }
        match ids.get(path) {
            None => note(
                path,
                "is committed, but the generator does not write it".into(),
            ),
            Some(id) if *id != entry.id => note(
                path,
                "the committed bytes differ from what the generator writes".into(),
            ),
            Some(_) => {}
        }
        if !index.contains_key(path) {
            note(
                path,
                "is removed from the index, and that is not committed".into(),
            );
        }
    }
    for (path, staged) in &index {
        if staged.iter().any(|entry| entry.stage != "0") {
            note(path, "has an unresolved merge conflict".into());
        }
        match committed.get(path) {
            None => note(path, "is staged but not committed".into()),
            Some(entry)
                if staged
                    .iter()
                    .any(|s| s.id != entry.id || s.mode != entry.mode) =>
            {
                note(path, "has staged changes that are not committed".into());
            }
            Some(_) => {}
        }
    }
    for (path, (bytes, _)) in generated {
        if !committed.contains_key(path) {
            let because = if ignored.contains(path) {
                " (git ignores this name)"
            } else {
                ""
            };
            note(
                path,
                format!("is written by the generator but not committed{because}"),
            );
        }
        match read_plain(root, path) {
            Ok(Some(found)) if found == *bytes => {}
            Ok(Some(_)) => note(
                path,
                "the working-tree file differs from what the generator writes".into(),
            ),
            Ok(None) => note(path, "is missing from the working tree".into()),
            Err(reason) => note(path, reason),
        }
    }
    for path in &untracked {
        note(path, "is in the working tree but not committed".into());
    }
    // Only an explanation: why git itself may not have shown the change.
    for (path, mark) in &hidden {
        if let Some(reasons) = problems.get_mut(path) {
            reasons.push(format!(
                "the index marks it {mark}, which hides working-tree changes from git; \
                 `git update-index --no-{mark} -- <path>` clears that"
            ));
        }
    }
    Ok(problems)
}

/// The bytes of the working-tree file at `path`, `None` when it is missing,
/// or why it is not a plain file reached through plain folders.
fn read_plain(root: &Path, path: &str) -> Result<Option<Vec<u8>>, String> {
    let mut full = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        full.push(part);
        let last = index + 1 == parts.len();
        match fs::symlink_metadata(&full) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(if last {
                    "is a symlink in the working tree".to_owned()
                } else {
                    format!(
                        "is reached through a symlink, `{}`",
                        shown(&parts[..=index].join("/"))
                    )
                });
            }
            Ok(meta) if last && !meta.is_file() => {
                return Err("is not a plain file in the working tree".to_owned());
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("cannot be read: {error}")),
        }
    }
    fs::read(&full)
        .map(Some)
        .map_err(|error| format!("cannot be read: {error}"))
}

/// Appends `problems` to `text`, one path a line, at most [`SHOWN`] of them.
fn list(text: &mut String, problems: &BTreeMap<String, Vec<String>>) {
    for (path, reasons) in problems.iter().take(SHOWN) {
        text.push_str(&format!("\n  {}: {}", shown(path), reasons.join("; ")));
    }
    if problems.len() > SHOWN {
        text.push_str(&format!("\n  ... and {} more", problems.len() - SHOWN));
    }
}

/// The failure text for `problems`.
fn failure(problems: &BTreeMap<String, Vec<String>>) -> String {
    let mut text = format!(
        "{} path(s) under `{VECTORS}/` do not match what the committed generator writes:",
        problems.len()
    );
    list(&mut text, problems);
    text.push_str(&format!(
        "\nnothing in the repository was changed. To update the committed vectors, run \
         `{PYTHON} -B {GENERATOR} {VECTORS}` from the repository root, delete any file listed \
         as not written by the generator, and commit the folder"
    ));
    text
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod bypass_tests;

#[cfg(test)]
mod manifest_tests;
