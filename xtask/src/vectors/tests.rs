//! Fixture tests of the `vectors` step. Each runs the step in a small git
//! repository and checks both its verdict and that it changed nothing.

use std::collections::BTreeMap;

use super::*;
use crate::tree::fixture::{Fixture, isolated_git};

/// A generator that writes one vector, `{}`.
const WRITES_ONE: &str = "import os, sys\nout = sys.argv[1]\n\
                          os.makedirs(out, exist_ok=True)\n\
                          open(os.path.join(out, 'a.json'), 'w').write('{}')\n";
const PASSES: &str = "import sys\nsys.exit(0)\n";
const UPDATE: &str = "nothing in the repository was changed. To update the committed vectors, \
                      run `python3 -B spec/evidence/generator/gen.py spec/evidence/vectors` from \
                      the repository root, delete any file listed as not written by the \
                      generator, and commit the folder";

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
    // Without these, a new git can start maintenance in the background
    // after the commit, which writes into `.git` while a test compares it.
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
    fixture
}

/// A committed repository with the two scripts and one vector.
fn repository(generator: &str, checker: &str, vector: &str) -> Fixture {
    commit(files(generator, checker, vector))
}

/// Every file under `dir`, `.git` included, with its bytes; a symlink is
/// recorded by its target.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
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

/// Runs the step with `python` and checks that it left the repository as
/// it found it and removed its temporary folder.
fn step_with(fixture: &Fixture, python: &str) -> Result<(), String> {
    let temp = Fixture::new();
    let before = snapshot(fixture.root());
    let result = run(fixture.root(), python, temp.root(), &|| {
        isolated_git(fixture.root())
    });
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

fn step(fixture: &Fixture) -> Result<(), String> {
    step_with(fixture, PYTHON)
}

/// The error of a step that found these paths and reasons.
fn differs(problems: &[&str]) -> String {
    let mut text = format!(
        "{} path(s) under `spec/evidence/vectors/` do not match what the generator writes:",
        problems.len()
    );
    for problem in problems {
        text.push_str(&format!("\n  {problem}"));
    }
    format!("{text}\n{UPDATE}")
}

/// A generator that writes `a.json` and then runs `more`.
fn generator(more: &str) -> String {
    format!("{WRITES_ONE}{more}\n")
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
        differs(&["spec/evidence/vectors/a.json: differs from what the generator writes"])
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
            "spec/evidence/vectors/a.json: has changes in the working tree that are not \
             committed; differs from what the generator writes",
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
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            "spec/evidence/vectors/a.json: has changes in the working tree that are not committed"
        ])
    );
    fixture.git(&["add", "."]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&["spec/evidence/vectors/a.json: has staged changes that are not committed"])
    );
}

#[test]
fn a_deleted_vector_fails() {
    let fixture = repository(WRITES_ONE, PASSES, "{}");
    fs::remove_file(fixture.root().join("spec/evidence/vectors/a.json")).unwrap();
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[
            "spec/evidence/vectors/a.json: is deleted, and the deletion is not committed; is \
             missing from the working tree"
        ])
    );
    // With the whole folder gone.
    fs::remove_dir(fixture.root().join("spec/evidence/vectors")).unwrap();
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
            "spec/evidence/vectors/b.json: is written by the generator but not tracked by git"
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
            "spec/evidence/vectors/stray.json: is tracked, but the generator does not write it",
            "spec/evidence/vectors/valid/deep/stray.json: is tracked, but the generator does \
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
            "spec/evidence/vectors/b.tmp: is written by the generator but not tracked by git \
             (git ignores this name)"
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
    let generator = generator(
        "here = os.path.dirname(os.path.abspath(__file__))\n\
         open(os.path.join(here, '..', 'vectors', 'a.json'), 'w').write('[]')",
    );
    let fixture = repository(&generator, PASSES, "{}");
    let temp = Fixture::new();
    let error = run(fixture.root(), PYTHON, temp.root(), &|| {
        isolated_git(fixture.root())
    })
    .unwrap_err();
    assert!(
        error.contains("a.json: has changes in the working tree"),
        "{error}"
    );
}

#[test]
fn a_failing_script_fails_the_step_and_touches_nothing() {
    let fails = "import sys\nsys.exit(3)\n";
    let fixture = repository(WRITES_ONE, fails, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "`python3 -B spec/evidence/generator/check_rfc8785.py <temporary folder>/vectors` ended \
         with exit code 3; nothing in the repository was changed"
    );
    let fixture = repository(fails, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "`python3 -B spec/evidence/generator/gen.py <temporary folder>/vectors` ended with exit \
         code 3; nothing in the repository was changed"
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
    let error = run(fixture.root(), PYTHON, &inside, &|| {
        isolated_git(fixture.root())
    })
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
    let error = run(&inner, PYTHON, temp.root(), &|| isolated_git(&inner)).unwrap_err();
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
fn many_problems_are_listed_up_to_a_bound() {
    let generator = generator(
        "for i in range(30):\n    open(os.path.join(out, 'x%02d.json' % i), 'w').write('{}')",
    );
    let fixture = repository(&generator, PASSES, "{}");
    let error = step(&fixture).unwrap_err();
    assert!(error.starts_with("30 path(s) under"), "{error}");
    assert_eq!(error.matches("not tracked by git").count(), SHOWN);
    assert!(error.contains("x19.json"));
    assert!(!error.contains("x20.json"));
    assert!(error.contains("\n  ... and 10 more\n"));
    assert!(error.ends_with(UPDATE));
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
                "spec/evidence/vectors/a.json: is tracked as a symlink, not a file; is a \
                 symlink in the working tree"
            ])
        );
        // A tracked file reached through an untracked symlinked folder.
        let fixture =
            repository(WRITES_ONE, PASSES, "{}").file("spec/evidence/vectors/valid/b.json", "{}");
        let generator = generator(
            "os.makedirs(os.path.join(out, 'valid'))\nopen(os.path.join(out, 'valid', 'b.json'), 'w').write('{}')",
        );
        let fixture = commit(fixture.file(GENERATOR, &generator));
        let elsewhere = Fixture::new().file("b.json", "{}");
        let valid = fixture.root().join("spec/evidence/vectors/valid");
        fs::remove_dir_all(&valid).unwrap();
        symlink(elsewhere.root(), &valid).unwrap();
        let error = step(&fixture).unwrap_err();
        assert!(
            error.contains("is reached through a symlink, `spec/evidence/vectors/valid`"),
            "{error}"
        );
    }

    #[test]
    fn an_executable_vector_fails() {
        let fixture = files(WRITES_ONE, PASSES, "{}");
        let vector = fixture.root().join("spec/evidence/vectors/a.json");
        fs::set_permissions(&vector, fs::Permissions::from_mode(0o755)).unwrap();
        let fixture = commit(fixture);
        assert_eq!(
            step(&fixture).unwrap_err(),
            differs(&[
                "spec/evidence/vectors/a.json: is tracked with mode 100755; vectors are plain \
                 files (100644)"
            ])
        );
    }
}

#[test]
fn status_lines_are_read_whole() {
    let line = b"1 .M N... 100644 100644 100644 1111 2222 spec/evidence/vectors/a b.json\0\
                 2 R. N... 100644 100644 100644 1111 2222 R100 spec/evidence/vectors/new.json\0\
                 spec/evidence/vectors/old.json\0\
                 u UU N... 100644 100644 100644 100644 1 2 3 spec/evidence/vectors/c.json\0";
    assert_eq!(
        status_entries(line).unwrap(),
        [
            (
                "spec/evidence/vectors/a b.json".to_owned(),
                "has changes in the working tree that are not committed".to_owned()
            ),
            (
                "spec/evidence/vectors/new.json".to_owned(),
                "is renamed but not committed".to_owned()
            ),
            (
                "spec/evidence/vectors/c.json".to_owned(),
                "has an unresolved merge conflict".to_owned()
            ),
        ]
    );
    assert!(status_entries(b"? x\0").is_err());
}

#[test]
fn the_commands_shown_are_the_ones_run() {
    assert_eq!(
        COMMANDS[0],
        format!("{PYTHON} -B {GENERATOR} <temporary folder>/vectors")
    );
    assert_eq!(
        COMMANDS[1],
        format!("{PYTHON} -B {CHECKER} <temporary folder>/vectors")
    );
    assert!(COMMANDS[2].contains(VECTORS));
}
