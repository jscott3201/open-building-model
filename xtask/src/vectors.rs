//! The `vectors` step: the committed evidence test vectors are exactly what
//! the generator writes.
//!
//! It deletes the vectors folder, writes it again with the Python generator,
//! runs the independent RFC 8785 check over the result, and then asks git
//! whether anything in that folder differs from what is committed: a
//! changed, missing, untracked or ignored file fails the step. Because the
//! folder is written from nothing, a committed file the generator no longer
//! writes shows up as missing, wherever in the folder it is.
//!
//! The step overwrites and deletes files under `spec/evidence/vectors/`.
//! `git checkout -- spec/evidence/vectors` restores the committed ones. It
//! refuses to start when git tracks nothing there, which is how a checkout
//! looks from inside an outer repository that ignores it: git could then
//! neither compare nor restore.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use crate::repo::git_at;

/// The Python interpreter the step runs.
const PYTHON: &str = "python3";

/// The generator script, from the repository root.
const GENERATOR: &str = "spec/evidence/generator/gen.py";

/// The RFC 8785 check script, from the repository root.
const CHECKER: &str = "spec/evidence/generator/check_rfc8785.py";

/// The folder the generator writes, from the repository root. It must match
/// what is committed once the scripts have run.
const VECTORS: &str = "spec/evidence/vectors";

/// The commands of the step, for messages.
pub const COMMANDS: &[&str] = &[
    "git ls-files -- spec/evidence/vectors",
    "rm -r spec/evidence/vectors",
    "python3 -B spec/evidence/generator/gen.py spec/evidence/vectors",
    "python3 -B spec/evidence/generator/check_rfc8785.py spec/evidence/vectors",
    "git status --porcelain=v2 --untracked-files=all --ignored -- spec/evidence/vectors",
];

/// Runs the step in the repository at `root`.
pub fn check(root: &Path) -> Result<(), String> {
    run(root, PYTHON, &|| git_at(root))
}

/// Runs the step with the given interpreter and `git` command maker.
fn run(root: &Path, python: &str, git: &dyn Fn() -> Command) -> Result<(), String> {
    if git_lines(git(), &["ls-files", "--", VECTORS])?.is_empty() {
        return Err(format!(
            "git tracks no file under `{VECTORS}/` here, so the step cannot tell what is \
             committed and nothing was touched; run it in a checkout of the repository"
        ));
    }
    // Before anything is deleted: a missing interpreter could not write it
    // again.
    Command::new(python)
        .arg("--version")
        .output()
        .map_err(|error| start_failure(python, &error))?;
    match fs::remove_dir_all(root.join(VECTORS)) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot delete `{VECTORS}/`: {error}")),
    }
    run_script(root, python, GENERATOR)?;
    run_script(root, python, CHECKER)?;
    let status = git_lines(
        git(),
        &[
            "status",
            "--porcelain=v2",
            "--untracked-files=all",
            "--ignored",
            "--",
            VECTORS,
        ],
    )?;
    if status.is_empty() {
        return Ok(());
    }
    let changed: Vec<String> = status.iter().map(|line| describe(line)).collect();
    Err(format!(
        "after regenerating, {} path(s) under `{VECTORS}/` differ from what is committed:\n  {}\n\
         the step deleted that folder and wrote it again; `git checkout -- {VECTORS}` restores \
         the committed files. If the generator changed on purpose, commit what it now writes",
        changed.len(),
        changed.join("\n  ")
    ))
}

/// Runs one of the scripts over the vectors folder, without writing
/// compiled Python files.
fn run_script(root: &Path, python: &str, script: &str) -> Result<(), String> {
    let status = Command::new(python)
        .args(["-B", script, VECTORS])
        .current_dir(root)
        .status()
        .map_err(|error| start_failure(python, &error))?;
    if status.success() {
        return Ok(());
    }
    let code = status
        .code()
        .map_or("a signal".to_owned(), |code| format!("exit code {code}"));
    Err(format!(
        "`{python} -B {script} {VECTORS}` ended with {code}"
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

/// The non-empty lines a `git` command prints.
fn git_lines(mut git: Command, args: &[&str]) -> Result<Vec<String>, String> {
    let output = git
        .args(args)
        .output()
        .map_err(|error| format!("cannot run git (is it installed?): {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect())
}

/// One line of `git status --porcelain=v2` in plain words.
///
/// An ordinary changed entry is `1 <XY> <sub> <mH> <mI> <mW> <hH> <hI>
/// <path>`: `X` is the staged change, `Y` the change in the working tree,
/// and `mI` and `mW` the file modes in the index and the working tree.
fn describe(line: &str) -> String {
    if let Some(path) = line.strip_prefix("? ") {
        return format!("not committed: {path}");
    }
    if let Some(path) = line.strip_prefix("! ") {
        return format!("written by the generator but ignored by git: {path}");
    }
    let fields: Vec<&str> = line.splitn(9, ' ').collect();
    let ["1", state, _, _, index_mode, tree_mode, _, _, path] = fields[..] else {
        return line.to_owned();
    };
    match state.as_bytes() {
        [_, b'D'] => format!("committed, but the generator does not write it: {path}"),
        [_, b'M'] if index_mode != tree_mode => format!(
            "file mode changed from {index_mode} to {tree_mode} (the content may differ too): \
             {path}"
        ),
        [_, b'M'] => format!("content changed: {path}"),
        [_, b'.'] => format!("staged but not committed: {path}"),
        _ => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fixture::{Fixture, isolated_git};

    /// A generator that writes one vector, `{}`.
    const WRITES_ONE: &str = "import os, sys\nout = sys.argv[1]\n\
                              os.makedirs(out, exist_ok=True)\n\
                              open(os.path.join(out, 'a.json'), 'w').write('{}')\n";
    const PASSES: &str = "import sys\nsys.exit(0)\n";
    const RESTORE: &str = "the step deleted that folder and wrote it again; `git checkout -- \
                           spec/evidence/vectors` restores the committed files. If the generator \
                           changed on purpose, commit what it now writes";

    /// The two scripts and one vector, not yet under git.
    fn files(generator: &str, checker: &str, vector: &str) -> Fixture {
        Fixture::new()
            .file("README.md", "a fixture\n")
            .file(GENERATOR, generator)
            .file(CHECKER, checker)
            .file("spec/evidence/vectors/a.json", vector)
    }

    /// Commits everything in the fixture.
    fn commit(fixture: Fixture) -> Fixture {
        fixture.git(&["init", "--quiet"]);
        fixture.git(&["add", "."]);
        fixture.git(&[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--quiet",
            "--message",
            "fixture",
        ]);
        fixture
    }

    /// A committed repository with the two scripts and one vector.
    fn repository(generator: &str, checker: &str, vector: &str) -> Fixture {
        commit(files(generator, checker, vector))
    }

    fn step(fixture: &Fixture) -> Result<(), String> {
        run(fixture.root(), PYTHON, &|| isolated_git(fixture.root()))
    }

    /// The error of a step that found `changed` paths.
    fn differs(changed: &[&str]) -> String {
        format!(
            "after regenerating, {} path(s) under `spec/evidence/vectors/` differ from what is \
             committed:\n  {}\n{RESTORE}",
            changed.len(),
            changed.join("\n  ")
        )
    }

    #[test]
    fn vectors_that_match_the_generator_pass() {
        let fixture = repository(WRITES_ONE, PASSES, "{}");
        assert_eq!(step(&fixture), Ok(()));
    }

    #[test]
    fn uncommitted_work_outside_the_vectors_folder_is_not_this_steps_business() {
        let fixture = repository(WRITES_ONE, PASSES, "{}")
            .file("README.md", "edited\n")
            .file("new.txt", "x\n")
            .file("spec/evidence/README.md", "the spec text, being edited\n")
            .file("spec/evidence/vectors.md", "beside the folder, not in it\n");
        assert_eq!(step(&fixture), Ok(()));
    }

    #[test]
    fn a_committed_vector_the_generator_writes_differently_fails() {
        let fixture = repository(WRITES_ONE, PASSES, "{ }");
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&["content changed: spec/evidence/vectors/a.json"])
        );
    }

    #[test]
    fn a_vector_that_is_not_committed_fails() {
        let generator =
            format!("{WRITES_ONE}open(os.path.join(out, 'b.json'), 'w').write('{{}}')\n");
        let fixture = repository(&generator, PASSES, "{}");
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&["not committed: spec/evidence/vectors/b.json"])
        );
    }

    #[test]
    fn a_stray_committed_file_anywhere_in_the_folder_fails() {
        let fixture = commit(
            files(WRITES_ONE, PASSES, "{}")
                .file("spec/evidence/vectors/stray.json", "{}")
                .file("spec/evidence/vectors/valid/deep/stray.json", "{}"),
        );
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&[
                "committed, but the generator does not write it: \
                 spec/evidence/vectors/stray.json",
                "committed, but the generator does not write it: \
                 spec/evidence/vectors/valid/deep/stray.json",
            ])
        );
    }

    #[test]
    fn a_vector_git_ignores_fails() {
        let generator =
            format!("{WRITES_ONE}open(os.path.join(out, 'b.tmp'), 'w').write('{{}}')\n");
        let fixture = commit(files(&generator, PASSES, "{}").file(".gitignore", "*.tmp\n"));
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&["written by the generator but ignored by git: spec/evidence/vectors/b.tmp"])
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_changed_file_mode_is_named_as_such() {
        use std::os::unix::fs::PermissionsExt;

        let fixture = files(WRITES_ONE, PASSES, "{}");
        let vector = fixture.root().join("spec/evidence/vectors/a.json");
        fs::set_permissions(&vector, fs::Permissions::from_mode(0o755)).expect("set the mode");
        let fixture = commit(fixture);
        fixture.git(&["config", "core.fileMode", "true"]);
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&[
                "file mode changed from 100755 to 100644 (the content may differ too): \
                 spec/evidence/vectors/a.json"
            ])
        );
    }

    #[test]
    fn a_folder_git_does_not_track_fails_before_anything_is_deleted() {
        // As seen from inside an outer repository that ignores this one.
        let fixture = commit(
            files(WRITES_ONE, PASSES, "{ }").file(".gitignore", "/spec/evidence/vectors/\n"),
        );
        assert_eq!(
            step(&fixture).unwrap_err(),
            "git tracks no file under `spec/evidence/vectors/` here, so the step cannot tell \
             what is committed and nothing was touched; run it in a checkout of the repository"
        );
        let vector = fixture.root().join("spec/evidence/vectors/a.json");
        assert_eq!(
            fs::read_to_string(vector).expect("the vector is still there"),
            "{ }"
        );
    }

    #[test]
    fn a_failing_script_fails_the_step() {
        let fails = "import sys\nsys.exit(3)\n";
        let fixture = repository(WRITES_ONE, fails, "{}");
        assert_eq!(
            step(&fixture).unwrap_err(),
            "`python3 -B spec/evidence/generator/check_rfc8785.py spec/evidence/vectors` ended \
             with exit code 3"
        );
        let fixture = repository(fails, PASSES, "{}");
        assert_eq!(
            step(&fixture).unwrap_err(),
            "`python3 -B spec/evidence/generator/gen.py spec/evidence/vectors` ended with exit \
             code 3"
        );
    }

    #[test]
    fn a_missing_interpreter_fails_with_an_install_hint() {
        let fixture = repository(WRITES_ONE, PASSES, "{}");
        let git = || isolated_git(fixture.root());
        assert_eq!(
            run(fixture.root(), "obm-no-such-python", &git).unwrap_err(),
            "`obm-no-such-python` was not found; install Python 3 and put it on the PATH"
        );
        // Nothing was deleted.
        assert!(
            fixture
                .root()
                .join("spec/evidence/vectors/a.json")
                .is_file()
        );
    }

    #[test]
    fn other_status_lines_are_shown_as_git_printed_them() {
        assert_eq!(
            describe("1 M. N... 100644 100644 100644 1111 2222 spec/evidence/vectors/a b.json"),
            "staged but not committed: spec/evidence/vectors/a b.json"
        );
        let unmerged = "u UU N... 100644 100644 100644 100644 1 2 3 spec/evidence/vectors/a.json";
        assert_eq!(describe(unmerged), unmerged);
    }

    #[test]
    fn the_commands_shown_are_the_ones_run() {
        assert_eq!(COMMANDS[0], format!("git ls-files -- {VECTORS}"));
        assert_eq!(COMMANDS[2], format!("{PYTHON} -B {GENERATOR} {VECTORS}"));
        assert_eq!(COMMANDS[3], format!("{PYTHON} -B {CHECKER} {VECTORS}"));
        assert!(COMMANDS[4].ends_with(VECTORS));
    }
}
