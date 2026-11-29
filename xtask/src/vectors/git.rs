//! What the `vectors` step reads from git. Every command here only reads:
//! no command writes the index, an object or a ref.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use crate::text::shown;

/// One entry of the last commit's tree: its mode, its type (`blob`, or
/// `commit` for a submodule) and its object id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Committed {
    /// The file mode, such as `100644`.
    pub mode: String,
    /// The object type.
    pub kind: String,
    /// The object id.
    pub id: String,
}

/// One index entry: its mode, its object id and its merge stage (0 when
/// there is no conflict).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    /// The file mode, such as `100644`.
    pub mode: String,
    /// The object id.
    pub id: String,
    /// The merge stage.
    pub stage: String,
}

/// Whether the repository has a commit to compare with.
pub fn has_head(git: &dyn Fn() -> Command) -> Result<bool, String> {
    let output = run(
        git(),
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
    )?;
    Ok(output.status.success())
}

/// The top folder of the checkout, as git prints it.
pub fn top_folder(git: &dyn Fn() -> Command) -> Result<String, String> {
    let bytes = output(git(), &["rev-parse", "--show-toplevel"])?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_end_matches(['\n', '\r'])
        .to_owned())
}

/// Every file of the last commit under `prefix`, by path.
pub fn head_tree(
    git: &dyn Fn() -> Command,
    prefix: &str,
) -> Result<BTreeMap<String, Committed>, String> {
    let listing = output(
        git(),
        &["ls-tree", "-r", "-z", "--full-tree", "HEAD", "--", prefix],
    )?;
    let mut entries = BTreeMap::new();
    for entry in nul_split(&listing)? {
        // `<mode> <type> <object>\t<path>`
        let parsed = entry.split_once('\t').and_then(|(info, path)| {
            let mut fields = info.split(' ');
            let entry = Committed {
                mode: fields.next()?.to_owned(),
                kind: fields.next()?.to_owned(),
                id: fields.next()?.to_owned(),
            };
            fields.next().is_none().then(|| (path.to_owned(), entry))
        });
        let (path, entry) =
            parsed.ok_or_else(|| format!("git ls-tree printed `{}`", shown(&entry)))?;
        safe_path(&path)?;
        entries.insert(path, entry);
    }
    Ok(entries)
}

/// Fails unless `path` is relative and every component of it is a plain
/// name, so that joining it to a folder cannot leave that folder, on any
/// system:
///
/// - no empty component, no `.` or `..`;
/// - no backslash, colon or control character, which some systems read as
///   a separator, a drive or worse;
/// - no trailing space or dot, which Windows drops (`.git.` is `.git`);
/// - no character that macOS ignores in names (zero-width and direction
///   marks: U+200C to U+200F, U+202A to U+202E, U+206A to U+206F, U+FEFF,
///   and, because they look the same, the zero-width space U+200B and the
///   bidirectional isolates U+2066 to U+2069),
///   so `.git` cannot hide behind one;
/// - no `.git` in any case, and no `git~<digits>`, the short name Windows
///   can give `.git`.
///
/// Git never writes such a tree, but one can be built by hand
/// (`git mktree`).
pub fn safe_path(path: &str) -> Result<(), String> {
    let ignored_by_macos = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
    let short_name_of_git = |part: &str| {
        let lower = part.to_ascii_lowercase();
        lower
            .strip_prefix("git~")
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    };
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.ends_with([' ', '.'])
            && !part.eq_ignore_ascii_case(".git")
            && !short_name_of_git(part)
            && !part.contains(['\\', ':'])
            && !part.chars().any(|c| c.is_control() || ignored_by_macos(c))
    };
    if !path.starts_with('/') && path.split('/').all(plain) {
        return Ok(());
    }
    Err(format!(
        "the last commit holds the path `{}`, which is not a plain relative path; nothing was \
         written",
        shown(path)
    ))
}

/// Every index entry under `prefix`, by path; a path in conflict has more
/// than one.
pub fn index(
    git: &dyn Fn() -> Command,
    prefix: &str,
) -> Result<BTreeMap<String, Vec<Staged>>, String> {
    let listing = output(git(), &["ls-files", "-z", "--stage", "--", prefix])?;
    let mut entries: BTreeMap<String, Vec<Staged>> = BTreeMap::new();
    for entry in nul_split(&listing)? {
        // `<mode> <object> <stage>\t<path>`
        let parsed = entry.split_once('\t').and_then(|(info, path)| {
            let mut fields = info.split(' ');
            let entry = Staged {
                mode: fields.next()?.to_owned(),
                id: fields.next()?.to_owned(),
                stage: fields.next()?.to_owned(),
            };
            fields.next().is_none().then(|| (path.to_owned(), entry))
        });
        let (path, entry) =
            parsed.ok_or_else(|| format!("git ls-files printed `{}`", shown(&entry)))?;
        entries.entry(path).or_default().push(entry);
    }
    Ok(entries)
}

/// The files under `prefix` that git does not track and does not ignore.
pub fn untracked(git: &dyn Fn() -> Command, prefix: &str) -> Result<BTreeSet<String>, String> {
    let listing = output(
        git(),
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            prefix,
        ],
    )?;
    Ok(nul_split(&listing)?.into_iter().collect())
}

/// The index entries under `prefix` marked so that git stops looking at the
/// working-tree file: `assume-unchanged` or `skip-worktree`.
pub fn hidden(
    git: &dyn Fn() -> Command,
    prefix: &str,
) -> Result<BTreeMap<String, &'static str>, String> {
    let listing = output(git(), &["ls-files", "-z", "-v", "--", prefix])?;
    let mut marked = BTreeMap::new();
    for entry in nul_split(&listing)? {
        let Some((tag, path)) = entry.split_once(' ') else {
            return Err(format!("git ls-files printed `{}`", shown(&entry)));
        };
        if tag == "S" {
            marked.insert(path.to_owned(), "skip-worktree");
        } else if tag.chars().all(|c| c.is_ascii_lowercase()) {
            marked.insert(path.to_owned(), "assume-unchanged");
        }
    }
    Ok(marked)
}

/// The blob id of each file in `files`, as git would store its bytes
/// unchanged (`--no-filters`). Nothing is written to the object store.
pub fn hash(git: &dyn Fn() -> Command, files: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut input = Vec::new();
    for file in files {
        let path = file
            .to_str()
            .filter(|path| !path.contains(['\n', '\r']))
            .ok_or_else(|| format!("cannot hash `{}`", shown(&file.to_string_lossy())))?;
        input.extend_from_slice(path.as_bytes());
        input.push(b'\n');
    }
    let mut command = git();
    command.args(["hash-object", "--no-filters", "--stdin-paths"]);
    let output = piped(command, input, "hash-object")?;
    if !output.status.success() {
        return Err(failed("hash-object", &output));
    }
    let ids: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    if ids.len() != files.len() {
        return Err("git hash-object printed the wrong number of ids".to_owned());
    }
    Ok(ids)
}

/// The bytes of each blob in `ids`, exactly as stored.
pub fn blobs(git: &dyn Fn() -> Command, ids: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    let mut input = Vec::new();
    for id in ids {
        input.extend_from_slice(id.as_bytes());
        input.push(b'\n');
    }
    let mut command = git();
    command.args(["cat-file", "--batch"]);
    let output = piped(command, input, "cat-file")?;
    if !output.status.success() {
        return Err(failed("cat-file", &output));
    }
    let mut rest = output.stdout.as_slice();
    let mut found = Vec::new();
    for id in ids {
        // `<id> <type> <size>\n<bytes>\n`
        let bad = || format!("git cat-file printed something unexpected for {id}");
        let end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or_else(bad)?;
        let header = std::str::from_utf8(&rest[..end]).map_err(|_| bad())?;
        let size: usize = match header.split(' ').collect::<Vec<_>>()[..] {
            [object, "blob", size] if object == *id => size.parse().map_err(|_| bad())?,
            _ => return Err(format!("{}: `{}`", bad(), shown(header))),
        };
        let body = rest.get(end + 1..end + 1 + size).ok_or_else(bad)?;
        found.push(body.to_vec());
        rest = rest.get(end + 2 + size..).ok_or_else(bad)?;
    }
    Ok(found)
}

/// The paths among `paths` that git's ignore rules match.
pub fn ignored(git: &dyn Fn() -> Command, paths: &[&String]) -> Result<BTreeSet<String>, String> {
    if paths.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut input = Vec::new();
    for path in paths {
        input.extend_from_slice(path.as_bytes());
        input.push(0);
    }
    let mut command = git();
    command.args(["check-ignore", "--no-index", "-z", "--stdin"]);
    let output = piped(command, input, "check-ignore")?;
    // Exit code 1: none of them is ignored.
    if !output.status.success() && output.status.code() != Some(1) {
        return Err(failed("check-ignore", &output));
    }
    Ok(nul_split(&output.stdout)?.into_iter().collect())
}

/// Runs `command` with `input` on its standard input, written from a second
/// thread while this one reads, so that neither side can block on a full
/// pipe.
fn piped(mut command: Command, input: Vec<u8>, name: &str) -> Result<Output, String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git (is it installed?): {error}"))?;
    let stdin = child.stdin.take();
    let (written, output) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.map(|mut stdin| stdin.write_all(&input)));
        let output = child.wait_with_output();
        (writer.join(), output)
    });
    let output = output.map_err(|error| format!("git {name} failed: {error}"))?;
    match written {
        Ok(Some(Err(error))) => Err(format!("cannot write to git {name}: {error}")),
        Err(_) => Err(format!("the thread writing to git {name} panicked")),
        Ok(_) => Ok(output),
    }
}

/// Runs a `git` command and returns what it did.
fn run(mut git: Command, args: &[&str]) -> Result<Output, String> {
    git.args(args)
        .output()
        .map_err(|error| format!("cannot run git (is it installed?): {error}"))
}

/// What a `git` command prints, or why it failed.
pub fn output(git: Command, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = run(git, args)?;
    if !output.status.success() {
        return Err(failed(args[0], &output));
    }
    Ok(output.stdout)
}

/// Why a `git` command failed.
fn failed(name: &str, output: &Output) -> String {
    format!(
        "git {name} failed: {}",
        shown(String::from_utf8_lossy(&output.stderr).trim())
    )
}

/// The NUL-separated, non-empty parts of `bytes`, which must be UTF-8.
pub fn nul_split(bytes: &[u8]) -> Result<Vec<String>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "git printed a path that is not UTF-8".to_owned())?;
    Ok(text
        .split('\0')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect())
}
