//! Fixture tests of the `vectors` step. Each runs the step in a small git
//! repository and checks both its verdict and that it changed nothing.

use std::collections::BTreeMap;

use super::*;
pub(super) use crate::tree::fixture::{Fixture, isolated_git};

/// A generator that writes one vector, `{}`.
/// It also writes the manifest every real run writes, listing no vector.
pub(super) const WRITES_ONE: &str = "import os, sys\nout = sys.argv[1]\n\
                                     os.makedirs(out, exist_ok=True)\n\
                                     open(os.path.join(out, 'a.json'), 'w').write('{}')\n\
                                     open(os.path.join(out, 'manifest.json'), 'w')\
                                     .write('{\"vectors\": []}')\n";

/// The manifest the fixture generators write: an empty list of vectors.
pub(super) const EMPTY_MANIFEST: &str = "{\"vectors\": []}";
pub(super) const PASSES: &str = "import sys\nsys.exit(0)\n";
const UPDATE: &str = "nothing in the repository was changed. To update the committed vectors, \
                      run `python3 -B spec/evidence/generator/gen.py spec/evidence/vectors` from \
                      the repository root, delete any file listed as not written by the \
                      generator, and commit the folder";

/// The two scripts and one vector, not yet under git.
pub(super) fn files(generator: &str, checker: &str, vector: &str) -> Fixture {
    Fixture::new()
        .file("README.md", "a fixture\n")
        .file(GENERATOR, generator)
        .file(CHECKER, checker)
        .file("spec/evidence/vectors/a.json", vector)
        .file("spec/evidence/vectors/manifest.json", EMPTY_MANIFEST)
}

/// Commits everything in the fixture.
pub(super) fn commit(fixture: Fixture) -> Fixture {
    fixture.git(&["init", "--quiet"]);
    fixture.git(&["add", "."]);
    commit_staged(&fixture);
    fixture
}

/// Commits what is staged.
pub(super) fn commit_staged(fixture: &Fixture) {
    // Without the first two, a new git can start maintenance in the
    // background after the commit, which writes into `.git` while a test
    // compares it.
    fixture.git(&[
        "-c",
        "maintenance.auto=false",
        "-c",
        "gc.auto=0",
        "-c",
        "user.name=fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "--quiet",
        "--message",
        "fixture",
    ]);
}

/// A committed repository with the two scripts and one vector.
pub(super) fn repository(generator: &str, checker: &str, vector: &str) -> Fixture {
    commit(files(generator, checker, vector))
}

/// Every file under `dir`, `.git` included, with its bytes; a symlink is
/// recorded by its target.
pub(super) fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("list the fixture") {
            let path = entry.expect("an entry").path();
            let meta = fs::symlink_metadata(&path).expect("read an entry");
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&path).expect("read a link");
                out.insert(path, target.to_string_lossy().as_bytes().to_vec());
            } else if meta.is_dir() {
                out.insert(path.clone(), b"<folder>".to_vec());
                walk(&path, out);
            } else {
                out.insert(path.clone(), fs::read(&path).expect("read a file"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

/// Runs the step with `python`, `git` and `parent`, and checks that it left
/// the repository as it found it and removed its temporary folder.
pub(super) fn step_in(
    fixture: &Fixture,
    python: &str,
    git: &dyn Fn() -> Command,
    parent: &[(OsString, OsString)],
) -> Result<(), String> {
    let temp = Fixture::new();
    let before = snapshot(fixture.root());
    let result = run(fixture.root(), python, temp.root(), git, parent);
    assert_eq!(
        snapshot(fixture.root()),
        before,
        "the step changed the repository"
    );
    assert_eq!(
        fs::read_dir(temp.root()).expect("list temp").count(),
        0,
        "the temporary folder was left behind"
    );
    result
}

fn step_with(fixture: &Fixture, python: &str) -> Result<(), String> {
    step_in(
        fixture,
        python,
        &|| isolated_git(fixture.root()),
        &env::parent(),
    )
}

pub(super) fn step(fixture: &Fixture) -> Result<(), String> {
    step_with(fixture, PYTHON)
}

/// The error of a step that found these paths and reasons.
pub(super) fn differs(problems: &[&str]) -> String {
    let mut text = format!(
        "{} path(s) under `spec/evidence/vectors/` do not match what the committed generator \
         writes:",
        problems.len()
    );
    for problem in problems {
        text.push_str(&format!("\n  {problem}"));
    }
    format!("{text}\n{UPDATE}")
}

/// A generator that writes `a.json` and then runs `more`.
pub(super) fn generator(more: &str) -> String {
    format!("{WRITES_ONE}{more}\n")
}

const STALE: &str = "spec/evidence/vectors/a.json: the committed bytes differ from what the \
                     generator writes";
const STALE_TREE: &str = "the working-tree file differs from what the generator writes";

#[test]
fn vectors_that_match_the_generator_pass() {
    let fixture = repository(WRITES_ONE, PASSES, "{}");
    assert_eq!(step(&fixture), Ok(()));
}

#[test]
fn uncommitted_work_outside_the_vectors_and_generator_folders_is_not_this_steps_business() {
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
        differs(&[&format!("{STALE}; {STALE_TREE}")])
    );
}

#[test]
fn untracked_work_and_an_uncommitted_edit_survive_and_fail_the_step() {
    let fixture = repository(WRITES_ONE, PASSES, "{}")
        .file("spec/evidence/vectors/a.json", "{\"edited\": true}")
        .file(
            "spec/evidence/vectors/valid/new.json",
            "a new vector, not yet added",
        );
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            &format!("spec/evidence/vectors/a.json: {STALE_TREE}"),
            "spec/evidence/vectors/valid/new.json: is in the working tree but not committed",
        ])
    );
    // `step` checked that every byte is still there; say it plainly too.
    let root = fixture.root();
    assert_eq!(
        fs::read_to_string(root.join("spec/evidence/vectors/a.json")).unwrap(),
        "{\"edited\": true}"
    );
    assert!(root.join("spec/evidence/vectors/valid/new.json").is_file());
}

#[test]
fn a_correct_vector_that_is_not_committed_fails() {
    // The working tree holds what the generator writes; the commit does not.
    let fixture = repository(WRITES_ONE, PASSES, "{ }").file("spec/evidence/vectors/a.json", "{}");
    assert_eq!(step(&fixture).unwrap_err(), differs(&[STALE]));
    fixture.git(&["add", "."]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[&format!(
            "{STALE}; has staged changes that are not committed"
        )])
    );
}

#[test]
fn a_deleted_vector_fails() {
    let fixture = repository(WRITES_ONE, PASSES, "{}");
    fs::remove_file(fixture.root().join("spec/evidence/vectors/a.json")).unwrap();
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&["spec/evidence/vectors/a.json: is missing from the working tree"])
    );
    fixture.git(&["rm", "--quiet", "--cached", "spec/evidence/vectors/a.json"]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            "spec/evidence/vectors/a.json: is removed from the index, and that is not \
             committed; is missing from the working tree"
        ])
    );
    // With the whole folder gone.
    fs::remove_dir_all(fixture.root().join("spec/evidence/vectors")).unwrap();
    assert!(
        step(&fixture)
            .unwrap_err()
            .contains("is missing from the working tree")
    );
}

#[test]
fn a_vector_that_is_not_committed_fails() {
    let generator = generator("open(os.path.join(out, 'b.json'), 'w').write('{}')");
    let fixture = repository(&generator, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            "spec/evidence/vectors/b.json: is written by the generator but not committed; is \
             missing from the working tree"
        ])
    );
    // Written into the working tree and staged, but still not committed.
    let fixture = fixture.file("spec/evidence/vectors/b.json", "{}");
    fixture.git(&["add", "."]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            "spec/evidence/vectors/b.json: is staged but not committed; is written by the \
             generator but not committed"
        ])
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
            "spec/evidence/vectors/stray.json: is committed, but the generator does not write it",
            "spec/evidence/vectors/valid/deep/stray.json: is committed, but the generator does \
             not write it",
        ])
    );
}

#[test]
fn a_generated_name_git_ignores_fails() {
    let generator = generator("open(os.path.join(out, 'b.tmp'), 'w').write('{}')");
    let fixture = commit(files(&generator, PASSES, "{}").file(".gitignore", "*.tmp\n"));
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            "spec/evidence/vectors/b.tmp: is written by the generator but not committed (git \
             ignores this name); is missing from the working tree"
        ])
    );
}

#[test]
fn an_ignored_file_in_the_working_tree_is_left_alone() {
    let fixture = commit(files(WRITES_ONE, PASSES, "{}").file(".gitignore", ".DS_Store\n"))
        .file("spec/evidence/vectors/.DS_Store", "finder")
        .file("spec/evidence/vectors/valid/.DS_Store", "finder");
    assert_eq!(step(&fixture), Ok(()));
}

#[test]
fn a_generator_that_writes_nothing_fails() {
    let fixture = repository(PASSES, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the generator ended successfully but wrote no file; nothing was compared"
    );
    let empty_folder = "import os, sys\nos.makedirs(os.path.join(sys.argv[1], 'valid'))\n";
    let fixture = repository(empty_folder, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the generator ended successfully but wrote no file; nothing was compared"
    );
}

#[test]
fn a_generated_name_with_a_line_break_is_refused() {
    let generator = generator("open(os.path.join(out, 'b\\nc.json'), 'w').write('{}')");
    let fixture = repository(&generator, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the generator wrote `spec/evidence/vectors/b\\nc.json`, a name with a control or \
         invisible character"
    );
}

#[test]
fn a_relative_path_the_generator_writes_lands_outside_the_repository() {
    let generator = generator("open('stray.txt', 'w').write('x')");
    let fixture = repository(&generator, PASSES, "{}");
    // `step` checks that the repository is unchanged.
    assert_eq!(step(&fixture), Ok(()));
}

#[test]
fn a_generator_that_writes_into_the_repository_is_caught_there() {
    // The comparison runs after the scripts, so a write into the committed
    // folder shows up as a difference.
    let fixture = Fixture::new();
    let target = fs::canonicalize(fixture.root())
        .unwrap()
        .join("spec/evidence/vectors/a.json");
    let generator = generator(&format!(
        "open({:?}, 'w').write('[]')",
        target.to_string_lossy()
    ));
    let fixture = commit(
        fixture
            .file(GENERATOR, &generator)
            .file(CHECKER, PASSES)
            .file("spec/evidence/vectors/a.json", "{}"),
    );
    let temp = Fixture::new();
    let error = run(
        fixture.root(),
        PYTHON,
        temp.root(),
        &|| isolated_git(fixture.root()),
        &env::parent(),
    )
    .unwrap_err();
    assert!(error.contains(STALE_TREE), "{error}");
}

#[test]
fn a_failing_script_fails_the_step_and_touches_nothing() {
    let fails = "import sys\nsys.exit(3)\n";
    let fixture = repository(WRITES_ONE, fails, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "`python3 -I -B <temporary folder>/spec/evidence/generator/check_rfc8785.py <temporary \
         folder>/vectors` ended with exit code 3; nothing in the repository was changed"
    );
    let fixture = repository(fails, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "`python3 -I -B <temporary folder>/spec/evidence/generator/gen.py <temporary \
         folder>/vectors` ended with exit code 3; nothing in the repository was changed"
    );
}

#[test]
fn a_missing_interpreter_fails_with_an_install_hint() {
    let fixture = repository(WRITES_ONE, PASSES, "{}");
    assert_eq!(
        step_with(&fixture, "obm-no-such-python").unwrap_err(),
        "`obm-no-such-python` was not found; install Python 3 and put it on the PATH"
    );
}

#[test]
fn a_temporary_folder_inside_the_repository_is_refused() {
    let fixture = repository(WRITES_ONE, PASSES, "{}").file("target/tmp/.keep", "");
    let inside = fixture.root().join("target/tmp");
    let error = run(
        fixture.root(),
        PYTHON,
        &inside,
        &|| isolated_git(fixture.root()),
        &env::parent(),
    )
    .unwrap_err();
    assert!(error.contains("is inside the repository"), "{error}");
    assert_eq!(fs::read_dir(&inside).unwrap().count(), 1);
}

#[test]
fn a_folder_that_is_not_the_top_of_its_checkout_fails() {
    // As seen from inside an outer repository that ignores this one.
    let outer = Fixture::new().file(".gitignore", "/inner/\n");
    outer.git(&["init", "--quiet"]);
    let inner = outer.root().join("inner");
    for (path, text) in [
        (GENERATOR, WRITES_ONE),
        (CHECKER, PASSES),
        ("spec/evidence/vectors/a.json", "{}"),
    ] {
        let full = inner.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    let temp = Fixture::new();
    let error = run(
        &inner,
        PYTHON,
        temp.root(),
        &|| isolated_git(&inner),
        &env::parent(),
    )
    .unwrap_err();
    assert!(
        error.contains("is not the top folder of its git checkout"),
        "{error}"
    );
    assert_eq!(
        fs::read_to_string(inner.join("spec/evidence/vectors/a.json")).unwrap(),
        "{}"
    );
}

#[test]
fn a_repository_without_a_commit_fails() {
    let fixture = files(WRITES_ONE, PASSES, "{}");
    fixture.git(&["init", "--quiet"]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the repository has no commit yet, so there is nothing to compare with"
    );
}

#[test]
fn many_problems_are_listed_up_to_a_bound() {
    let generator = generator(
        "for i in range(30):\n    open(os.path.join(out, 'x%02d.json' % i), 'w').write('{}')",
    );
    let fixture = repository(&generator, PASSES, "{}");
    let error = step(&fixture).unwrap_err();
    assert!(error.starts_with("30 path(s) under"), "{error}");
    assert_eq!(error.matches("not committed").count(), SHOWN);
    assert!(error.contains("x19.json"));
    assert!(!error.contains("x20.json"));
    assert!(error.contains("\n  ... and 10 more\n"));
    assert!(error.ends_with(UPDATE));
}

#[test]
fn a_path_git_lists_is_shown_escaped() {
    let fixture = repository(WRITES_ONE, PASSES, "{}")
        .file("spec/evidence/vectors/x\ngate: all 12 step(s) passed", "");
    let error = step(&fixture).unwrap_err();
    assert!(
        error.contains("vectors/x\\ngate: all 12 step(s) passed: is in the working tree"),
        "{error}"
    );
    assert!(!error.contains("\ngate:"), "{error}");
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn a_symlinked_vectors_folder_fails() {
        let fixture = repository(WRITES_ONE, PASSES, "{}");
        let elsewhere = Fixture::new().file("a.json", "{}");
        let folder = fixture.root().join(VECTORS);
        fs::remove_dir_all(&folder).unwrap();
        symlink(elsewhere.root(), &folder).unwrap();
        assert_eq!(
            step(&fixture).unwrap_err(),
            "`spec/evidence/vectors` is a symlink; the vectors must be compared where git \
             tracks them, so it must be a real folder"
        );
    }

    #[test]
    fn a_symlinked_folder_above_the_vectors_fails() {
        let fixture = repository(WRITES_ONE, PASSES, "{}");
        let elsewhere = Fixture::new();
        let evidence = fixture.root().join("spec/evidence");
        fs::rename(&evidence, elsewhere.root().join("evidence")).unwrap();
        symlink(elsewhere.root().join("evidence"), &evidence).unwrap();
        assert_eq!(
            step(&fixture).unwrap_err(),
            "`spec/evidence` is a symlink; the vectors must be compared where git tracks them, \
             so it must be a real folder"
        );
    }

    #[test]
    fn a_symlink_inside_the_folder_fails() {
        let fixture = files(WRITES_ONE, PASSES, "{}");
        let vector = fixture.root().join("spec/evidence/vectors/a.json");
        fs::remove_file(&vector).unwrap();
        fs::write(fixture.root().join("a.json"), "{}").unwrap();
        symlink("../../../a.json", &vector).unwrap();
        let fixture = commit(fixture);
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&[
                "spec/evidence/vectors/a.json: is committed as a symlink, not a file; the \
                 committed bytes differ from what the generator writes; is a symlink in the \
                 working tree"
            ])
        );
        // A committed file reached through an untracked symlinked folder.
        let generator = generator(
            "os.makedirs(os.path.join(out, 'deep'))\n\
             open(os.path.join(out, 'deep', 'b.json'), 'w').write('{}')",
        );
        let fixture =
            repository(&generator, PASSES, "{}").file("spec/evidence/vectors/deep/b.json", "{}");
        fixture.git(&["add", "."]);
        commit_staged(&fixture);
        let elsewhere = Fixture::new().file("b.json", "{}");
        let valid = fixture.root().join("spec/evidence/vectors/deep");
        fs::remove_dir_all(&valid).unwrap();
        symlink(elsewhere.root(), &valid).unwrap();
        let error = step(&fixture).unwrap_err();
        assert!(
            error.contains("is reached through a symlink, `spec/evidence/vectors/deep`"),
            "{error}"
        );
    }

    #[test]
    fn an_executable_vector_fails() {
        let fixture = files(WRITES_ONE, PASSES, "{}");
        let vector = fixture.root().join("spec/evidence/vectors/a.json");
        fs::set_permissions(&vector, fs::Permissions::from_mode(0o755)).unwrap();
        let fixture = commit(fixture);
        fixture.git(&["config", "core.fileMode", "true"]);
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&[
                "spec/evidence/vectors/a.json: is committed with mode 100755; vectors are plain \
                 files (100644)"
            ])
        );
    }
}

#[test]
fn the_commands_shown_are_the_ones_run() {
    assert_eq!(
        COMMANDS[1],
        format!("{PYTHON} -I -B <temporary folder>/{GENERATOR} <temporary folder>/vectors")
    );
    assert_eq!(
        COMMANDS[2],
        format!("{PYTHON} -I -B <temporary folder>/{CHECKER} <temporary folder>/vectors")
    );
    assert!(COMMANDS[0].contains(GENERATOR_DIR));
    assert!(COMMANDS[3].contains(VECTORS));
}
