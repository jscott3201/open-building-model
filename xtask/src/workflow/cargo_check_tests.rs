//! Tests of the first step of every job that runs cargo: it pins, by
//! SHA-256, the files that choose which program `rustup` and `cargo xtask`
//! start, before any of them runs.

use sha2::{Digest, Sha256};

use super::*;

/// The name of the step.
const CHECK: &str = "Check the files that choose cargo";

/// The jobs that run cargo.
const CARGO_JOBS: &[&str] = &["gate", "test-arm64", "msrv"];

/// The files the step pins.
const PINNED_FILES: &[&str] = &["rust-toolchain.toml", ".cargo/config.toml"];

/// What is wrong with the check step in the workflow `text`, given the
/// repository at `root`: it must be the step right after the checkout in
/// every job that runs cargo, and its digests must be those of the files.
fn check_step_problems(text: &str, root: &Path) -> Vec<String> {
    let workflow = parse(MAIN, text).expect("ci.yml parses");
    let mut found = Vec::new();
    for job in CARGO_JOBS {
        let steps = workflow["jobs"][*job]["steps"]
            .as_vec()
            .cloned()
            .unwrap_or_default();
        let checkout = steps
            .first()
            .and_then(|step| step["uses"].as_str())
            .is_some_and(|uses| uses.starts_with("actions/checkout@"));
        let Some(check) = steps
            .get(1)
            .filter(|step| step["name"].as_str() == Some(CHECK))
        else {
            found.push(format!("job `{job}`: step 2 is not `{CHECK}`"));
            continue;
        };
        if !checkout {
            found.push(format!("job `{job}`: step 1 is not the checkout"));
        }
        let script = check["run"].as_str().unwrap_or("");
        for file in PINNED_FILES {
            let bytes = std::fs::read(root.join(file)).expect("read a pinned file");
            let digest: String = Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if !script
                .lines()
                .any(|line| line == format!("{digest}  {file}"))
            {
                found.push(format!(
                    "job `{job}`: `{CHECK}` does not pin {file} as it is now ({digest}); change \
                     the digest in ci.yml and pinned.rs in the same pull request"
                ));
            }
        }
    }
    found
}

fn root() -> std::path::PathBuf {
    crate::tree::fixture::workspace_root()
}

fn real() -> String {
    std::fs::read_to_string(root().join(MAIN)).expect("read ci.yml")
}

#[test]
fn every_cargo_job_starts_by_pinning_the_files_that_choose_cargo() {
    assert_eq!(check_step_problems(&real(), &root()), Vec::<String>::new());
    assert_eq!(
        check_step_problems(pinned::WORKFLOW, &root()),
        Vec::<String>::new()
    );
}

#[test]
fn a_changed_file_without_a_changed_digest_fails() {
    // As if `rust-toolchain.toml` had changed: compare against other bytes.
    let other = crate::tree::fixture::Fixture::new()
        .file("rust-toolchain.toml", "[toolchain]\npath = \"/tmp/fake\"\n")
        .file(
            ".cargo/config.toml",
            &std::fs::read_to_string(root().join(".cargo/config.toml")).unwrap(),
        );
    let found = check_step_problems(&real(), other.root());
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found
            .iter()
            .all(|line| line.contains("does not pin rust-toolchain.toml"))
    );
}

/// The repository's workflow problems with `ci.yml` changed by `change`,
/// and the check step's problems in the changed text.
fn mutated(change: &dyn Fn(&str) -> String) -> (Vec<String>, Vec<String>) {
    let text = real();
    let changed = change(&text);
    assert_ne!(changed, text, "the change did not apply");
    let (mut workflows, actions) = repository_files(&root());
    for (path, body) in &mut workflows {
        if path == MAIN {
            body.clone_from(&changed);
        }
    }
    (
        repository_problems(&workflows, &actions).unwrap(),
        check_step_problems(&changed, &root()),
    )
}

/// A change to the text of `ci.yml`.
type Change<'a> = dyn Fn(&str) -> String + 'a;

const DIFFERS: &str = "differs from its pinned copy in xtask/src/workflow/pinned.rs";

#[test]
fn removing_moving_or_softening_the_step_fails() {
    let text = real();
    let start = text
        .find("      # Before any toolchain install")
        .expect("the step's comment");
    let end = start
        + text[start..]
            .find("      - name: Install the pinned toolchain")
            .expect("next step");
    let step = text[start..end].to_owned();
    let without = |text: &str| text.replacen(&step, "", 1);
    let moved = |text: &str| {
        without(text).replacen(
            "        run: rustup toolchain install\n",
            &format!("        run: rustup toolchain install\n{step}"),
            1,
        )
    };
    let digest = |text: &str| text.replacen("9f98bb638d9c5aa0", "0000000000000000", 1);
    let soft = |text: &str| {
        text.replacen(
            "|| fail \"rust-toolchain.toml or .cargo/config.toml is not the pinned file\"",
            "|| true",
            1,
        )
    };
    let narrow = |text: &str| text.replacen("-iname rust-toolchain -o ", "", 1);
    let changes: [(&str, &Change<'_>); 5] = [
        ("removed", &without),
        ("moved", &moved),
        ("digest", &digest),
        ("soft", &soft),
        ("narrow", &narrow),
    ];
    for (what, change) in changes {
        let (problems, check) = mutated(change);
        assert!(
            problems
                .iter()
                .any(|line| line.contains("job `gate`") && line.contains(DIFFERS)),
            "{what}: {problems:?}"
        );
        if matches!(what, "removed" | "moved") {
            assert!(
                check.iter().any(|line| line.contains("step 2 is not")),
                "{what}: {check:?}"
            );
        }
        if what == "digest" {
            assert!(
                check.iter().any(|line| line.contains("does not pin")),
                "{what}: {check:?}"
            );
        }
    }
}
