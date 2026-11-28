//! The `vectors` step: the committed evidence test vectors are exactly what
//! the generator writes.
//!
//! It regenerates the vectors in place with the Python generator, runs the
//! independent RFC 8785 check over them, and then asks git whether anything
//! under `spec/evidence/` differs from what is committed: a changed, deleted
//! or untracked file fails the step. So it also fails while there are
//! uncommitted edits of one's own in that folder.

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

/// The folder the generator writes, from the repository root.
const VECTORS: &str = "spec/evidence/vectors";

/// The folder that must match what is committed once the scripts have run.
const WATCHED: &str = "spec/evidence/";

/// The commands of the step, for messages.
pub const COMMANDS: &[&str] = &[
    "python3 -B spec/evidence/generator/gen.py spec/evidence/vectors",
    "python3 -B spec/evidence/generator/check_rfc8785.py spec/evidence/vectors",
    "git status --porcelain --untracked-files=all -- spec/evidence/",
];

/// Runs the step in the repository at `root`.
pub fn check(root: &Path) -> Result<(), String> {
    run(root, PYTHON, &|| git_at(root))
}

/// Runs the step with the given interpreter and `git` command maker.
fn run(root: &Path, python: &str, git: &dyn Fn() -> Command) -> Result<(), String> {
    run_script(root, python, GENERATOR)?;
    run_script(root, python, CHECKER)?;
    let changed = changes(git())?;
    if changed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "after regenerating, {} path(s) under `{WATCHED}` differ from what is committed:\n  {}\n\
         commit the regenerated vectors, or commit or undo your own changes there",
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
        .map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                format!("`{python}` was not found; install Python 3 and put it on the PATH")
            } else {
                format!("cannot start `{python}`: {error}")
            }
        })?;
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

/// The lines `git status --porcelain` prints for the watched folder: one
/// per changed, deleted, staged or untracked path.
fn changes(mut git: Command) -> Result<Vec<String>, String> {
    let output = git
        .args([
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            WATCHED,
        ])
        .output()
        .map_err(|error| format!("cannot run git (is it installed?): {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git status failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect())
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

    /// A committed repository with the two scripts and one vector.
    fn repository(generator: &str, checker: &str, vector: &str) -> Fixture {
        let fixture = Fixture::new()
            .file("README.md", "a fixture\n")
            .file(GENERATOR, generator)
            .file(CHECKER, checker)
            .file("spec/evidence/vectors/a.json", vector);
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

    fn step(fixture: &Fixture) -> Result<(), String> {
        run(fixture.root(), PYTHON, &|| isolated_git(fixture.root()))
    }

    #[test]
    fn vectors_that_match_the_generator_pass() {
        let fixture = repository(WRITES_ONE, PASSES, "{}");
        assert_eq!(step(&fixture), Ok(()));
        // A change outside the watched folder is not this step's business.
        let fixture = fixture.file("README.md", "edited\n").file("new.txt", "x\n");
        assert_eq!(step(&fixture), Ok(()));
    }

    #[test]
    fn a_committed_vector_the_generator_writes_differently_fails() {
        let fixture = repository(WRITES_ONE, PASSES, "{ }");
        assert_eq!(
            step(&fixture).unwrap_err(),
            "after regenerating, 1 path(s) under `spec/evidence/` differ from what is \
             committed:\n   M spec/evidence/vectors/a.json\n\
             commit the regenerated vectors, or commit or undo your own changes there"
        );
    }

    #[test]
    fn a_vector_that_is_not_committed_fails() {
        let generator = format!(
            "{WRITES_ONE}open(os.path.join(out, 'b.json'), 'w').write('{{}}')\n\
             os.remove(os.path.join(out, 'a.json'))\n"
        );
        let fixture = repository(&generator, PASSES, "{}");
        let error = step(&fixture).unwrap_err();
        assert!(
            error.starts_with("after regenerating, 2 path(s)"),
            "{error}"
        );
        assert!(
            error.contains("\n   D spec/evidence/vectors/a.json\n"),
            "{error}"
        );
        assert!(
            error.contains("\n  ?? spec/evidence/vectors/b.json\n"),
            "{error}"
        );
    }

    #[test]
    fn an_uncommitted_edit_beside_the_vectors_fails() {
        let fixture = repository(WRITES_ONE, PASSES, "{}").file("spec/evidence/README.md", "x\n");
        let error = step(&fixture).unwrap_err();
        assert!(
            error.contains("\n  ?? spec/evidence/README.md\n"),
            "{error}"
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
    }

    #[test]
    fn the_commands_shown_are_the_ones_run() {
        assert_eq!(COMMANDS[0], format!("{PYTHON} -B {GENERATOR} {VECTORS}"));
        assert_eq!(COMMANDS[1], format!("{PYTHON} -B {CHECKER} {VECTORS}"));
        assert!(COMMANDS[2].ends_with(WATCHED));
    }
}
