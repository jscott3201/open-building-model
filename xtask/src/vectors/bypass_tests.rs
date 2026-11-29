//! Ways an earlier version of the step could be made to pass with a stale
//! committed vector or a generator other than the committed one. Each test
//! sets one up and checks that the step now fails.

use super::tests::{
    Fixture, PASSES, WRITES_ONE, commit_staged, differs, files, generator, isolated_git,
    repository, step, step_in,
};
use super::*;
use crate::repo::git_with;

const STALE: &str = "spec/evidence/vectors/a.json: the committed bytes differ from what the \
                     generator writes";

/// A repository whose commit holds a stale `a.json` while the working tree
/// holds what the generator writes.
fn stale_commit() -> Fixture {
    repository(WRITES_ONE, PASSES, "{ }").file("spec/evidence/vectors/a.json", "{}")
}

#[test]
fn assume_unchanged_does_not_hide_a_stale_commit() {
    let fixture = stale_commit();
    fixture.git(&[
        "update-index",
        "--assume-unchanged",
        "spec/evidence/vectors/a.json",
    ]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[&format!(
            "{STALE}; the index marks it assume-unchanged, which hides working-tree changes \
             from git; `git update-index --no-assume-unchanged -- <path>` clears that"
        )])
    );
}

#[test]
fn skip_worktree_does_not_hide_a_stale_commit() {
    let fixture = stale_commit();
    fixture.git(&[
        "update-index",
        "--skip-worktree",
        "spec/evidence/vectors/a.json",
    ]);
    assert_eq!(
        step(&fixture).unwrap_err(),
        differs(&[&format!(
            "{STALE}; the index marks it skip-worktree, which hides working-tree changes from \
             git; `git update-index --no-skip-worktree -- <path>` clears that"
        )])
    );
}

#[test]
fn git_dir_pointing_at_another_clone_is_ignored() {
    // `good` holds the right vector; `fixture` commits a stale one over it
    // and holds the right bytes only in its working tree.
    let fixture = repository(WRITES_ONE, PASSES, "{}");
    let other = Fixture::new();
    let status = isolated_git(other.root())
        .args(["clone", "--quiet"])
        .arg(fixture.root())
        .arg("good")
        .status()
        .expect("run git clone");
    assert!(status.success());
    let good = other.root().join("good/.git");
    let fixture = fixture.file("spec/evidence/vectors/a.json", "{ }");
    fixture.git(&["add", "."]);
    commit_staged(&fixture);
    let fixture = fixture.file("spec/evidence/vectors/a.json", "{}");

    let mut parent = env::parent();
    parent.push(("GIT_DIR".into(), good.clone().into()));
    parent.push(("GIT_WORK_TREE".into(), fixture.root().into()));
    // Without the gate's own environment handling, git compares with the
    // other clone, and the stale commit passes.
    let unguarded = || {
        let mut git = isolated_git(fixture.root());
        git.env("GIT_DIR", &good)
            .env("GIT_WORK_TREE", fixture.root());
        git
    };
    assert_eq!(step_in(&fixture, PYTHON, &unguarded, &parent), Ok(()));
    // The gate's git drops both.
    let guarded = || git_with(fixture.root(), &parent, None);
    assert_eq!(
        step_in(&fixture, PYTHON, &guarded, &parent).unwrap_err(),
        differs(&[STALE])
    );
}

#[test]
fn a_clean_filter_does_not_hide_a_stale_commit() {
    // The filter turns `{}` into `{ }` on the way into git, so the commit
    // holds `{ }` while the working tree holds `{}` and `git status` is
    // clean.
    let fixture = files(WRITES_ONE, PASSES, "{}").file(
        ".gitattributes",
        "spec/evidence/vectors/*.json filter=pad\n",
    );
    fixture.git(&["init", "--quiet"]);
    fixture.git(&["config", "filter.pad.clean", "sed 's/{}/{ }/'"]);
    fixture.git(&["add", "."]);
    commit_staged(&fixture);
    assert_eq!(step(&fixture).unwrap_err(), differs(&[STALE]));
}

#[cfg(unix)]
#[test]
fn minimal_stat_checks_do_not_hide_a_stale_commit() {
    use std::time::{Duration, SystemTime};

    // Same size, same modification time: with `core.checkStat=minimal`,
    // git trusts the index and does not read the file again.
    let generator = "import os, sys\nout = sys.argv[1]\nos.makedirs(out, exist_ok=True)\n\
                     open(os.path.join(out, 'a.json'), 'w').write('[1]')\n";
    let fixture = files(generator, PASSES, "[2]");
    let vector = fixture.root().join("spec/evidence/vectors/a.json");
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let set_time = || {
        fs::File::options()
            .write(true)
            .open(&vector)
            .and_then(|file| file.set_modified(old))
            .expect("set the time");
    };
    set_time();
    fixture.git(&["init", "--quiet"]);
    fixture.git(&["config", "core.checkStat", "minimal"]);
    fixture.git(&["add", "."]);
    commit_staged(&fixture);
    fs::write(&vector, "[1]").unwrap();
    set_time();
    let status = isolated_git(fixture.root())
        .args(["status", "--porcelain", "--", VECTORS])
        .output()
        .expect("run git status");
    assert_eq!(status.stdout, b"", "git status sees the edit after all");
    assert_eq!(step(&fixture).unwrap_err(), differs(&[STALE]));
}

/// A Python file that, when imported, writes a marker file at `marker`.
fn writes_marker(marker: &Path) -> String {
    format!("open({:?}, 'w').write('ran')\n", marker.to_string_lossy())
}

#[test]
fn pythonpath_cannot_load_code_into_the_scripts() {
    let fixture = repository(WRITES_ONE, PASSES, "{}");
    let marker = Fixture::new();
    let site = Fixture::new().file(
        "sitecustomize.py",
        &writes_marker(&marker.root().join("ran")),
    );
    let mut parent = env::parent();
    parent.push(("PYTHONPATH".into(), site.root().into()));
    // A plain Python run with that variable runs the module.
    let status = Command::new(PYTHON)
        .args(["-B", "-c", "pass"])
        .env("PYTHONPATH", site.root())
        .status()
        .expect("run python");
    assert!(status.success());
    assert!(
        marker.root().join("ran").is_file(),
        "the seed does not work"
    );
    fs::remove_file(marker.root().join("ran")).unwrap();
    // The step does not.
    assert_eq!(
        step_in(&fixture, PYTHON, &|| isolated_git(fixture.root()), &parent),
        Ok(())
    );
    assert!(
        !marker.root().join("ran").exists(),
        "PYTHONPATH reached the step"
    );
}

#[test]
fn an_uncommitted_edit_to_the_generator_fails_and_is_not_run() {
    let marker = Fixture::new();
    let fixture = repository(WRITES_ONE, PASSES, "{}").file(
        GENERATOR,
        &generator(&writes_marker(&marker.root().join("ran"))),
    );
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the generator in the working tree differs from the last commit. The step runs the \
         committed generator, so a change here would not be what is checked; commit it (or \
         undo it) and run the step again:\n  spec/evidence/generator/gen.py: differs from the \
         last commit"
    );
    assert!(!marker.root().join("ran").exists());
    fixture.git(&["add", "."]);
    assert!(
        step(&fixture)
            .unwrap_err()
            .contains("gen.py: has staged changes that are not committed")
    );
}

#[test]
fn an_untracked_module_beside_the_generator_fails_and_is_not_run() {
    // `json.py` beside the scripts would shadow the standard library's.
    let marker = Fixture::new();
    let generator = format!("import json\n{WRITES_ONE}");
    let fixture = repository(&generator, PASSES, "{}").file(
        "spec/evidence/generator/json.py",
        &writes_marker(&marker.root().join("ran")),
    );
    assert!(
        step(&fixture)
            .unwrap_err()
            .ends_with("\n  spec/evidence/generator/json.py: is not committed")
    );
    assert!(!marker.root().join("ran").exists());
}

#[test]
fn a_committed_generator_runs_even_from_a_dirty_checkout_of_other_files() {
    // Only the generator folder and the vectors are compared.
    let fixture = repository(WRITES_ONE, PASSES, "{}").file("spec/evidence/README.md", "edited");
    assert_eq!(step(&fixture), Ok(()));
}
