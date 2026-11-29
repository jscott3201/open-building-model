//! The `vectors` step: the committed evidence test vectors are exactly what
//! the generator writes.
//!
//! The step never writes, deletes or renames anything in the repository. It
//! runs the Python generator into a fresh temporary folder outside the
//! repository, runs the independent RFC 8785 check over that folder, and
//! then compares it with `spec/evidence/vectors/`:
//!
//! - the files the generator wrote and the files git tracks there are the
//!   same set, every one a plain file (mode `100644`, no conflict);
//! - every tracked file in the working tree holds exactly the bytes the
//!   generator wrote;
//! - nothing there differs from the last commit (`git status`, staged or
//!   not), and the working tree holds no untracked file there that git does
//!   not ignore. Ignored files, such as `.DS_Store`, are left alone.
//!
//! The vectors folder and the folders above it must be real folders, not
//! symlinks, and the repository root must be the top of its git checkout.
//! The temporary folder is removed when the step ends, pass or fail; only a
//! process killed by a signal can leave it behind, in the system's
//! temporary folder.
//!
//! What it cannot prevent: the generator is a program, and one that writes
//! outside the folder it is given could change files anywhere. Python runs
//! in a second temporary folder, so a relative path lands there, and a
//! change it made under `spec/evidence/vectors/` is caught by the
//! comparison, which runs after it; a change elsewhere is not.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::repo::git_at;

/// The Python interpreter the step runs.
const PYTHON: &str = "python3";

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
    "python3 -B spec/evidence/generator/gen.py <temporary folder>/vectors",
    "python3 -B spec/evidence/generator/check_rfc8785.py <temporary folder>/vectors",
    "compare <temporary folder>/vectors with spec/evidence/vectors, git ls-files and git status",
];

/// Runs the step in the repository at `root`.
pub fn check(root: &Path) -> Result<(), String> {
    run(root, PYTHON, &std::env::temp_dir(), &|| git_at(root))
}

/// Runs the step with the given interpreter, parent of the temporary folder
/// and `git` command maker.
fn run(root: &Path, python: &str, temp: &Path, git: &dyn Fn() -> Command) -> Result<(), String> {
    let root = fs::canonicalize(root)
        .map_err(|error| format!("cannot resolve `{}`: {error}", root.display()))?;
    is_top_of_checkout(&root, git)?;
    plain_folders(&root)?;
    let scratch = Scratch::new(temp, &root)?;
    let out = scratch.path().join("vectors");
    let work = scratch.path().join("work");
    fs::create_dir(&work)
        .map_err(|error| format!("cannot create `{}`: {error}", work.display()))?;
    run_script(&root, &work, python, GENERATOR, &out)?;
    run_script(&root, &work, python, CHECKER, &out)?;
    let generated = generated_files(&out)?;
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
    let top = git_output(git(), &["rev-parse", "--show-toplevel"])?;
    let top = String::from_utf8_lossy(&top);
    let top = Path::new(top.trim_end_matches(['\n', '\r']));
    let top = fs::canonicalize(top).unwrap_or_else(|_| top.to_path_buf());
    if top == root {
        return Ok(());
    }
    Err(format!(
        "`{}` is not the top folder of its git checkout (git's is `{}`), so git cannot say \
         what is committed under `{VECTORS}/`; run the step in a checkout of this repository",
        root.display(),
        top.display()
    ))
}

/// Fails when the vectors folder or a folder above it is a symlink or not a
/// folder. A missing vectors folder is left to the comparison.
fn plain_folders(root: &Path) -> Result<(), String> {
    let mut path = root.to_path_buf();
    let mut shown = String::new();
    for part in VECTORS.split('/') {
        path.push(part);
        if !shown.is_empty() {
            shown.push('/');
        }
        shown.push_str(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "`{shown}` is a symlink; the vectors must be compared where git tracks them, \
                     so it must be a real folder"
                ));
            }
            Ok(meta) if !meta.is_dir() => return Err(format!("`{shown}` is not a folder")),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound && shown == VECTORS => {}
            Err(error) => return Err(format!("cannot read `{shown}`: {error}")),
        }
    }
    Ok(())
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
                temp.display()
            )
        })?;
        if parent.starts_with(root) {
            return Err(format!(
                "the temporary folder `{}` is inside the repository; the step writes nothing \
                 there, so point TMPDIR (TEMP on Windows) at a folder outside it",
                parent.display()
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
                    return Err(format!("cannot create `{}`: {error}", path.display()));
                }
            }
        }
        Err(format!(
            "cannot create a new folder in `{}`",
            parent.display()
        ))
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
                self.path.display()
            );
        }
    }
}

/// Runs one of the scripts over `out`, in `work`, without writing compiled
/// Python files.
fn run_script(
    root: &Path,
    work: &Path,
    python: &str,
    script: &str,
    out: &Path,
) -> Result<(), String> {
    let status = Command::new(python)
        .arg("-B")
        .arg(root.join(script))
        .arg(out)
        .current_dir(work)
        .status()
        .map_err(|error| start_failure(python, &error))?;
    if status.success() {
        return Ok(());
    }
    let code = status
        .code()
        .map_or("a signal".to_owned(), |code| format!("exit code {code}"));
    Err(format!(
        "`{python} -B {script} <temporary folder>/vectors` ended with {code}; nothing in the \
         repository was changed"
    ))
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

/// The files the generator wrote under `out`, as `/`-separated paths from
/// the repository root, with their bytes.
fn generated_files(out: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    fn walk(dir: &Path, prefix: &str, files: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
        let entries = fs::read_dir(dir).map_err(|error| format!("cannot list output: {error}"))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("cannot list output: {error}"))?;
            let name = entry.file_name().into_string().map_err(|name| {
                format!("the generator wrote a file name that is not UTF-8: {name:?}")
            })?;
            let path = format!("{prefix}/{name}");
            let kind = entry
                .file_type()
                .map_err(|error| format!("cannot read `{path}`: {error}"))?;
            if kind.is_dir() {
                walk(&entry.path(), &path, files)?;
            } else if kind.is_file() {
                let bytes = fs::read(entry.path())
                    .map_err(|error| format!("cannot read `{path}`: {error}"))?;
                files.insert(path, bytes);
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

/// Every difference between the generated files and the repository, as
/// path and reasons, sorted by path.
fn compare(
    root: &Path,
    generated: &BTreeMap<String, Vec<u8>>,
    git: &dyn Fn() -> Command,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut problems: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut note = |path: &str, reason: String| {
        problems.entry(path.to_owned()).or_default().push(reason);
    };
    // `<mode> <object> <stage>\t<path>`, one per index entry.
    let staged = nul_split(&git_output(
        git(),
        &["ls-files", "-z", "--stage", "--", VECTORS],
    )?)?;
    let mut tracked = BTreeSet::new();
    for entry in &staged {
        let (info, path) = entry
            .split_once('\t')
            .ok_or_else(|| format!("git ls-files printed `{entry}`"))?;
        let fields: Vec<&str> = info.split(' ').collect();
        match fields[..] {
            ["100644", _, "0"] => {}
            [_, _, stage] if stage != "0" => note(path, "has an unresolved merge conflict".into()),
            ["120000", ..] => note(path, "is tracked as a symlink, not a file".into()),
            ["160000", ..] => note(path, "is tracked as a submodule, not a file".into()),
            [mode, _, _] => note(
                path,
                format!("is tracked with mode {mode}; vectors are plain files (100644)"),
            ),
            _ => return Err(format!("git ls-files printed `{entry}`")),
        }
        tracked.insert(path.to_owned());
    }
    let untracked: BTreeSet<String> = nul_split(&git_output(
        git(),
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            VECTORS,
        ],
    )?)?
    .into_iter()
    .collect();
    let status = git_output(
        git(),
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=no",
            "--",
            VECTORS,
        ],
    )?;
    for (path, reason) in status_entries(&status)? {
        note(&path, reason);
    }
    for path in &untracked {
        note(path, "is in the working tree but not committed".into());
    }
    let ignored = ignored(
        git,
        generated.keys().filter(|path| !tracked.contains(*path)),
    )?;
    for (path, bytes) in generated {
        if !tracked.contains(path) {
            let because = if ignored.contains(path) {
                " (git ignores this name)"
            } else {
                ""
            };
            note(
                path,
                format!("is written by the generator but not tracked by git{because}"),
            );
            continue;
        }
        match read_plain(root, path) {
            Ok(Some(found)) if found == *bytes => {}
            Ok(Some(_)) => note(path, "differs from what the generator writes".into()),
            Ok(None) => note(path, "is missing from the working tree".into()),
            Err(reason) => note(path, reason),
        }
    }
    for path in tracked.difference(&generated.keys().cloned().collect()) {
        note(
            path,
            "is tracked, but the generator does not write it".into(),
        );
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
                        parts[..=index].join("/")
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

/// The paths among `paths` that git's ignore rules match.
fn ignored<'a>(
    git: &dyn Fn() -> Command,
    paths: impl Iterator<Item = &'a String>,
) -> Result<BTreeSet<String>, String> {
    let paths: Vec<&String> = paths.collect();
    if paths.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut input = Vec::new();
    for path in paths {
        input.extend_from_slice(path.as_bytes());
        input.push(0);
    }
    let mut child = git()
        .args(["check-ignore", "--no-index", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git (is it installed?): {error}"))?;
    // Written from a second thread while this one reads, so that neither
    // side can block on a full pipe.
    let stdin = child.stdin.take();
    let (written, output) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.map(|mut stdin| stdin.write_all(&input)));
        let output = child.wait_with_output();
        (writer.join(), output)
    });
    let output = output.map_err(|error| format!("git check-ignore failed: {error}"))?;
    match written {
        Ok(Some(Err(error))) => {
            return Err(format!("cannot write to git check-ignore: {error}"));
        }
        Err(_) => return Err("the thread writing to git check-ignore panicked".to_owned()),
        Ok(_) => {}
    }
    // Exit code 1: none of them is ignored.
    if !output.status.success() && output.status.code() != Some(1) {
        return Err(format!(
            "git check-ignore failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(nul_split(&output.stdout)?.into_iter().collect())
}

/// The entries of `git status --porcelain=v2 -z`, each as path and reason.
fn status_entries(output: &[u8]) -> Result<Vec<(String, String)>, String> {
    let fields = nul_split(output)?;
    let mut entries = Vec::new();
    let mut fields = fields.iter();
    while let Some(entry) = fields.next() {
        // The path is the last field and may hold spaces.
        let (kind, rest) = entry.split_once(' ').unwrap_or((entry.as_str(), ""));
        let count = match kind {
            "1" => 8,
            "2" => 9,
            _ => 10,
        };
        let parts: Vec<&str> = rest.splitn(count, ' ').collect();
        let (state, path) = match kind {
            // `1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>`
            "1" if parts.len() == 8 => (parts[0], parts[7]),
            // `2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <X><score> <path>`, then
            // the original path as a field of its own.
            "2" if parts.len() == 9 => {
                fields.next();
                (parts[0], parts[8])
            }
            "u" if parts.len() == 10 => {
                entries.push((
                    parts[9].to_owned(),
                    "has an unresolved merge conflict".into(),
                ));
                continue;
            }
            _ => return Err(format!("git status printed `{entry}`")),
        };
        let reason = match state.as_bytes() {
            [_, b'D'] | [b'D', _] => "is deleted, and the deletion is not committed",
            [b'A', _] => "is added but not committed",
            [b'R', _] => "is renamed but not committed",
            [_, b'T'] | [b'T', _] => "changed its type, and that is not committed",
            [b'.', _] => "has changes in the working tree that are not committed",
            _ => "has staged changes that are not committed",
        };
        entries.push((path.to_owned(), reason.to_owned()));
    }
    Ok(entries)
}

/// The NUL-separated, non-empty parts of `bytes`, which must be UTF-8.
fn nul_split(bytes: &[u8]) -> Result<Vec<String>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "git printed a path that is not UTF-8".to_owned())?;
    Ok(text
        .split('\0')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect())
}

/// What a `git` command prints, or why it failed.
fn git_output(mut git: Command, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = git
        .args(args)
        .output()
        .map_err(|error| format!("cannot run git (is it installed?): {error}"))?;
    if !output.status.success() {
        let name = args.iter().find(|arg| !arg.starts_with('-')).unwrap_or(&"");
        return Err(format!(
            "git {name} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// The failure text for `problems`, listing at most [`SHOWN`] paths.
fn failure(problems: &BTreeMap<String, Vec<String>>) -> String {
    let mut text = format!(
        "{} path(s) under `{VECTORS}/` do not match what the generator writes:",
        problems.len()
    );
    for (path, reasons) in problems.iter().take(SHOWN) {
        text.push_str(&format!("\n  {path}: {}", reasons.join("; ")));
    }
    if problems.len() > SHOWN {
        text.push_str(&format!("\n  ... and {} more", problems.len() - SHOWN));
    }
    text.push_str(&format!(
        "\nnothing in the repository was changed. To update the committed vectors, run \
         `{PYTHON} -B {GENERATOR} {VECTORS}` from the repository root, delete any file listed \
         as not written by the generator, and commit the folder"
    ));
    text
}

#[cfg(test)]
mod tests;
