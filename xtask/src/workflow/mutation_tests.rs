//! Changes to the real `ci.yml` that would let CI pass without the gate
//! running, or with the gate loosened. Each must fail the workflow test.

use super::*;
use crate::steps::{STEPS, passed_line};

/// The repository's workflow files, with `ci.yml` changed by `change`.
fn mutated(change: &dyn Fn(&str) -> String) -> Vec<String> {
    let root = crate::tree::fixture::workspace_root();
    let (mut workflows, actions) = repository_files(&root);
    let main = workflows
        .iter_mut()
        .find(|(path, _)| path == MAIN)
        .expect("ci.yml is there");
    let changed = change(&main.1);
    assert_ne!(changed, main.1, "the change did not apply");
    main.1 = changed;
    repository_problems(&workflows, &actions).unwrap()
}

/// `text` with `old` replaced by `new` once; `old` must be there.
fn swap(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "`{old}` is not in ci.yml");
    text.replacen(old, new, 1)
}

const GATE_PINNED: &str = ".github/workflows/ci.yml: job `gate` differs from its pinned copy in \
                           xtask/src/workflow/pinned.rs; change both in the same pull request";

#[test]
fn the_workflow_checks_the_gates_exact_final_line() {
    let root = crate::tree::fixture::workspace_root();
    let text = std::fs::read_to_string(root.join(MAIN)).unwrap();
    let all: Vec<&str> = STEPS.iter().map(|step| step.name).collect();
    for line in [
        passed_line(&all),
        passed_line(&["nextest"]),
        passed_line(&["doctest"]),
    ] {
        let expected = format!("\" = \"{line}\"\n");
        assert!(text.contains(&expected), "ci.yml does not check `{line}`");
        assert!(
            pinned::WORKFLOW.contains(&expected),
            "pinned.rs does not check `{line}`"
        );
    }
    assert!(text.matches("set -euo pipefail").count() >= 3);
}

#[test]
fn a_runner_or_alias_in_the_workflow_env_fails() {
    for name in [
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
        "CARGO_ALIAS_XTASK",
        "RUSTUP_TOOLCHAIN",
        "BASH_ENV",
    ] {
        let found = mutated(&|text| {
            swap(
                text,
                "env:\n  CARGO_TERM_COLOR: always\n",
                &format!("env:\n  CARGO_TERM_COLOR: always\n  {name}: x\n"),
            )
        });
        assert_eq!(
            found,
            [
                format!(
                    ".github/workflows/ci.yml: sets `{name}` in its workflow `env`, which is not \
                     on the list in xtask/src/workflow/rules.rs"
                ),
                pinned_key("env"),
            ],
            "{name}"
        );
    }
}

/// The finding for a top-level key of `ci.yml` that differs from the
/// pinned copy.
fn pinned_key(key: &str) -> String {
    format!(
        ".github/workflows/ci.yml: `{key}` differs from the pinned copy in \
         xtask/src/workflow/pinned.rs; change both in the same pull request"
    )
}

#[test]
fn a_changed_tool_version_or_fallback_fails() {
    // A value is interpolated into the install action's `tool:` input, so
    // an extra name there would install another program.
    let found = mutated(&|text| {
        swap(
            text,
            "  CARGO_DENY_VERSION: \"0.20.2\"\n",
            "  CARGO_DENY_VERSION: \"0.20.2,some-crate\"\n",
        )
    });
    assert_eq!(found, [pinned_key("env")]);
    let found = mutated(&|text| {
        swap(
            text,
            "  CARGO_TERM_COLOR: always\n",
            "  CARGO_TERM_COLOR: never\n",
        )
    });
    assert_eq!(found, [pinned_key("env")]);
    let found = mutated(&|text| {
        swap(
            text,
            "          fallback: none\n",
            "          fallback: cargo-binstall\n",
        )
    });
    assert_eq!(found, [GATE_PINNED]);
    let found = mutated(&|text| {
        swap(
            text,
            "permissions:\n  contents: read\n",
            "permissions:\n  contents: none\n",
        )
    });
    assert_eq!(found, [pinned_key("permissions")]);
}

#[test]
fn an_alias_in_a_job_or_step_env_fails() {
    let found = mutated(&|text| {
        swap(
            text,
            "    name: gate\n",
            "    name: gate\n    env:\n      CARGO_ALIAS_XTASK: help\n",
        )
    });
    assert_eq!(
        found,
        [
            ".github/workflows/ci.yml: job `gate`: sets `CARGO_ALIAS_XTASK` in its job `env`, \
             which is not on the list in xtask/src/workflow/rules.rs"
                .to_owned(),
            GATE_PINNED.to_owned(),
        ]
    );
    let found = mutated(&|text| {
        swap(
            text,
            "      - name: Gate\n        shell: bash\n",
            "      - name: Gate\n        shell: bash\n        env:\n          CARGO_ALIAS_XTASK: help\n",
        )
    });
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].contains("sets `CARGO_ALIAS_XTASK` in its step `env`"),
        "{found:?}"
    );
    assert_eq!(found[1], GATE_PINNED);
}

#[test]
fn a_skipped_or_softened_gate_step_fails() {
    let changes: [&dyn Fn(&str) -> String; 4] = [
        &|text| {
            swap(
                text,
                "      - name: Gate\n",
                "      - name: Gate\n        if: github.event_name == 'push'\n",
            )
        },
        &|text| {
            swap(
                text,
                "gate --profile ci 2>&1",
                "gate --profile ci || true 2>&1",
            )
        },
        &|text| {
            swap(
                text,
                "          set -euo pipefail\n          cargo xtask gate",
                "          cargo xtask gate",
            )
        },
        &|text| {
            swap(
                text,
                "test \"$(tail -n 1 \"$RUNNER_TEMP/gate.log\")\"",
                "true",
            )
        },
    ];
    for change in changes {
        assert_eq!(mutated(change), [GATE_PINNED]);
    }
}

#[test]
fn workflow_defaults_fail() {
    let found = mutated(&|text| {
        swap(
            text,
            "\nenv:\n",
            "\ndefaults:\n  run:\n    shell: \"true {0}\"\nenv:\n",
        )
    });
    assert_eq!(
        found,
        [
            ".github/workflows/ci.yml: sets `defaults`, which can change the shell or folder of every \
             step; set them on the step instead"
                .to_owned(),
            pinned_key("defaults"),
        ]
    );
}

#[test]
fn another_trigger_fails() {
    let found = mutated(&|text| {
        swap(
            text,
            "on:\n  pull_request:\n",
            "on:\n  pull_request_target:\n  pull_request:\n",
        )
    });
    assert_eq!(
        found,
        [
            ".github/workflows/ci.yml: runs on `pull_request_target`, which runs with the base \
             repository's rights on code it did not check"
                .to_owned(),
            pinned_key("on"),
        ]
    );
    let found = mutated(&|text| {
        swap(
            text,
            "    branches: [main]\n",
            "    branches: [main, \"**\"]\n",
        )
    });
    assert_eq!(found, [pinned_key("on")]);
}

#[test]
fn an_unpinned_job_fails() {
    let found = mutated(&|text| {
        swap(
            text,
            "\njobs:\n",
            "\njobs:\n  extra:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: true\n",
        )
    });
    assert!(
        found.contains(
            &".github/workflows/ci.yml: job `extra` is not in xtask/src/workflow/pinned.rs; add it \
              there in the same pull request"
                .to_owned()
        ),
        "{found:?}"
    );
}
