//! Fixture tests of the workflow rules.

use super::*;

const NONE: [&str; 0] = [];

/// The pinned fan-in step, as YAML under `steps:`.
const STEP: &str = "      - name: Every job passed\n        shell: bash\n        env:\n          \
                    RESULTS: ${{ join(needs.*.result, ' ') }}\n        run: |\n          \
                    echo \"job results: $RESULTS\"\n          [ -n \"$RESULTS\" ] || exit 1\n          \
                    for result in $RESULTS; do\n            [ \"$result\" = \"success\" ] || exit 1\n          \
                    done\n";

/// A main workflow with jobs `a`, `b` and a fan-in job whose body is
/// `fan_in` followed by the pinned step, unless `fan_in` has its own.
fn main(fan_in: &str) -> File {
    let steps = if fan_in.contains("steps:") {
        String::new()
    } else {
        format!("    steps:\n{STEP}")
    };
    let text = format!(
        "name: CI\non:\n  pull_request:\npermissions:\n  contents: read\nenv:\n  \
         CARGO_TERM_COLOR: always\njobs:\n  a:\n    runs-on: ubuntu-24.04\n  b:\n    \
         name: bee\n    runs-on: ubuntu-24.04\n  done:\n    name: CI OK\n    \
         runs-on: ubuntu-24.04\n{fan_in}{steps}"
    );
    (MAIN.to_owned(), text)
}

const GOOD: &str = "    if: ${{ always() }}\n    needs: [a, b]\n";

fn check(workflows: &[File]) -> Vec<String> {
    problems(workflows, &[]).unwrap()
}

#[test]
fn the_workflows_of_this_repository_pass() {
    let root = crate::tree::fixture::workspace_root();
    let (workflows, actions) = repository_files(&root);
    assert!(workflows.iter().any(|(path, _)| path == MAIN));
    assert_eq!(repository_problems(&workflows, &actions).unwrap(), NONE);
}

#[test]
fn a_fan_in_job_that_needs_every_other_job_passes() {
    assert_eq!(check(&[main(GOOD)]), NONE);
    let text = main("    if: always()\n    needs:\n      - b\n      - a\n");
    assert_eq!(check(&[text]), NONE);
}

#[test]
fn a_job_left_out_of_needs_fails() {
    assert_eq!(
        check(&[main("    if: ${{ always() }}\n    needs: [a]\n")]),
        ["job `b` is not in the `needs` of `CI OK`, so its failure would not block a merge"]
    );
    assert_eq!(
        check(&[main("    if: ${{ always() }}\n    needs: b\n")]),
        ["job `a` is not in the `needs` of `CI OK`, so its failure would not block a merge"]
    );
    assert_eq!(check(&[main("    if: ${{ always() }}\n")]).len(), 2);
    assert_eq!(
        check(&[main("    if: ${{ always() }}\n    needs: [a, b, c]\n")]),
        ["`CI OK` needs `c`, which is not a job"]
    );
}

#[test]
fn a_fan_in_condition_other_than_always_fails() {
    const MUST: &str = ".github/workflows/ci.yml: `CI OK` must run with exactly `if: always()` or `if: ${{ always() }}`";
    for condition in [
        "always() && github.event_name == 'push'",
        "${{ always() && github.event_name == 'push' }}",
        "${{ always() }} && false",
        "!always()",
        "success() || always()",
        "${{ failure() }}",
        "''",
        "true",
    ] {
        let text = main(&format!("    if: {condition}\n    needs: [a, b]\n"));
        assert_eq!(check(&[text]), [MUST], "{condition}");
    }
    assert_eq!(check(&[main("    needs: [a, b]\n")]), [MUST]);
    // Surrounding blanks, as a block scalar leaves them, are fine.
    let text = main("    if: |\n      ${{ always() }}\n    needs: [a, b]\n");
    assert_eq!(check(&[text]), NONE);
}

#[test]
fn the_fan_in_steps_are_pinned() {
    const PINNED: &str = ".github/workflows/ci.yml: `CI OK` must have exactly one step, `Every \
                          job passed`, with `shell: bash`, the `RESULTS` variable and the script \
                          pinned in xtask/src/workflow.rs";
    let skipped_step = STEP.replace(
        "        shell: bash\n",
        "        shell: bash\n        if: false\n",
    );
    let other_shell = STEP.replace("shell: bash", "shell: sh");
    let no_shell = STEP.replace("        shell: bash\n", "");
    let other_script = STEP.replace("|| exit 1\n          done", "|| true\n          done");
    let more_env = STEP.replace("        env:\n", "        env:\n          BASH_ENV: x\n");
    let two_steps = format!("{STEP}      - run: true\n");
    let first_step = format!("      - run: exit 0\n{STEP}");
    for steps in [
        skipped_step,
        other_shell,
        no_shell,
        other_script,
        more_env,
        two_steps,
        first_step,
        String::new(),
    ] {
        let text = main(&format!("{GOOD}    steps:\n{steps}"));
        let found = check(&[text]);
        assert_eq!(found.last().map(String::as_str), Some(PINNED), "{steps}");
    }
}

#[test]
fn the_fan_in_job_holds_no_other_keys() {
    for (extra, key) in [
        ("    container: alpine\n", "container"),
        ("    continue-on-error: true\n", "continue-on-error"),
        ("    defaults:\n      run:\n        shell: sh\n", "defaults"),
        ("    env:\n      X: y\n", "env"),
        ("    strategy:\n      matrix:\n        x: [1]\n", "strategy"),
    ] {
        let found = check(&[main(&format!("{GOOD}{extra}"))]);
        assert!(
            found.contains(&format!(
                ".github/workflows/ci.yml: `CI OK` may not set `{key}`; it holds only name, if, \
                 needs, runs-on, timeout-minutes, steps"
            )),
            "{found:?}"
        );
    }
}

#[test]
fn the_workflow_env_cannot_reach_the_fan_in_shell() {
    let (path, text) = main(GOOD);
    let text = text.replace(
        "  CARGO_TERM_COLOR: always\n",
        "  CARGO_TERM_COLOR: always\n  BASH_ENV: ./x\n",
    );
    assert_eq!(
        check(&[(path, text)]),
        [
            ".github/workflows/ci.yml: sets `BASH_ENV` in its workflow `env`, which is not on the \
             list in xtask/src/workflow/rules.rs"
        ]
    );
}

#[test]
fn continue_on_error_is_refused_on_every_job_and_step() {
    let (path, text) = main(GOOD);
    let text = text.replace(
        "  a:\n    runs-on: ubuntu-24.04\n",
        "  a:\n    runs-on: ubuntu-24.04\n    continue-on-error: true\n    steps:\n      \
         - run: true\n      - run: false\n        continue-on-error: ${{ true }}\n",
    );
    assert_eq!(
        check(&[(path, text)]),
        [
            ".github/workflows/ci.yml: job `a`: sets `continue-on-error`, which lets the job \
             fail without failing the run",
            ".github/workflows/ci.yml: job `a`: step 2 sets `continue-on-error`, which makes a \
             failing step count as passed",
        ]
    );
    let other = (
        ".github/workflows/other.yml".to_owned(),
        "on: push\npermissions: {}\njobs:\n  x:\n    runs-on: ubuntu-24.04\n    \
         continue-on-error: false\n"
            .to_owned(),
    );
    assert_eq!(
        check(&[main(GOOD), other]),
        [
            ".github/workflows/other.yml: job `x`: sets `continue-on-error`, which lets the job \
          fail without failing the run"
        ]
    );
    let action = (
        ".github/actions/setup/action.yml".to_owned(),
        "name: setup\nruns:\n  using: composite\n  steps:\n    - run: false\n      \
         shell: bash\n      continue-on-error: true\n"
            .to_owned(),
    );
    assert_eq!(
        problems(&[main(GOOD)], &[action]).unwrap(),
        [
            ".github/actions/setup/action.yml: step 1 sets `continue-on-error`, which makes a \
          failing step count as passed"
        ]
    );
}

#[test]
fn only_one_job_anywhere_may_produce_the_required_check() {
    let (path, text) = main(GOOD);
    let twin = text.replace("    name: bee\n", "    name: ci ok\n");
    assert_eq!(
        check(&[(path.clone(), twin)]),
        [
            "exactly one job, in `.github/workflows/ci.yml`, may be named `CI OK`; these are: \
          .github/workflows/ci.yml `b`, .github/workflows/ci.yml `done`"
        ]
    );
    let expression = text.replace("    name: bee\n", "    name: ${{ 'CI OK' }}\n");
    assert_eq!(
        check(&[(path, expression)]),
        [
            ".github/workflows/ci.yml: job `b`: its name is an expression, which could evaluate to \
          `CI OK`"
        ]
    );
    let other = (
        ".github/workflows/other.yml".to_owned(),
        "on: pull_request\npermissions: {}\njobs:\n  x:\n    name: CI OK\n    \
         runs-on: ubuntu-24.04\n"
            .to_owned(),
    );
    assert_eq!(
        check(&[main(GOOD), other.clone()]),
        [
            "exactly one job, in `.github/workflows/ci.yml`, may be named `CI OK`; these are: \
          .github/workflows/ci.yml `done`, .github/workflows/other.yml `x`"
        ]
    );
    assert_eq!(
        check(&[other]),
        [
            "exactly one job, in `.github/workflows/ci.yml`, may be named `CI OK`; these are: \
          .github/workflows/other.yml `x`"
        ]
    );
    assert_eq!(
        check(&[]),
        ["no job in `.github/workflows/ci.yml` is named `CI OK`"]
    );
}

#[test]
fn a_workflow_whose_token_may_write_fails() {
    let refused = |scope: &str| {
        format!(
            ".github/workflows/other.yml: the workflow grants more than read (`{scope}`); only \
             read scopes are allowed unless xtask/src/workflow/rules.rs lists an exception \
             with its reason"
        )
    };
    for (grant, scope) in [
        ("permissions: write-all\n", "write-all"),
        ("permissions:\n  statuses: write\n", "statuses"),
        ("permissions:\n  checks: write\n", "checks"),
        ("permissions:\n  contents: write\n", "contents"),
        (
            "permissions:\n  contents: read\n  pull-requests: write\n",
            "pull-requests",
        ),
    ] {
        let other = (
            ".github/workflows/other.yml".to_owned(),
            format!("on: push\n{grant}jobs:\n  x:\n    runs-on: ubuntu-24.04\n"),
        );
        assert_eq!(check(&[main(GOOD), other]), [refused(scope)], "{grant}");
    }
    for grant in [
        "permissions: read-all\n",
        "permissions: {}\n",
        "permissions:\n  contents: none\n",
    ] {
        let other = (
            ".github/workflows/other.yml".to_owned(),
            format!("on: push\n{grant}jobs:\n  x:\n    runs-on: ubuntu-24.04\n"),
        );
        assert_eq!(check(&[main(GOOD), other]), NONE, "{grant}");
    }
    let (path, text) = main(GOOD);
    let text = text.replace(
        "  a:\n    runs-on: ubuntu-24.04\n",
        "  a:\n    runs-on: ubuntu-24.04\n    permissions:\n      statuses: write\n",
    );
    assert_eq!(
        check(&[(path, text)]),
        [
            ".github/workflows/ci.yml: job `a`: the job grants more than read (`statuses`); only \
          read scopes are allowed unless xtask/src/workflow/rules.rs lists an exception with its \
          reason"
        ]
    );
}

#[test]
fn a_workflow_without_top_level_permissions_fails() {
    let other = (
        ".github/workflows/other.yml".to_owned(),
        "on: push\njobs:\n  x:\n    runs-on: ubuntu-24.04\n".to_owned(),
    );
    assert_eq!(
        check(&[main(GOOD), other]),
        [
            ".github/workflows/other.yml: has no top-level `permissions`, so its token gets the \
          repository's default, which is set outside the repository; set `permissions: { \
          contents: read }`"
        ]
    );
}

#[test]
fn a_workflow_file_name_is_shown_escaped() {
    let other = (
        ".github/workflows/x\ngate: all passed.yml".to_owned(),
        "on: push\njobs:\n  x:\n    runs-on: ubuntu-latest\n".to_owned(),
    );
    let found = check(&[main(GOOD), other]);
    assert!(found.iter().all(|line| !line.contains('\n')), "{found:?}");
    assert!(
        found
            .iter()
            .any(|line| line.starts_with(".github/workflows/x\\ngate")),
        "{found:?}"
    );
}

#[test]
fn runner_images_named_by_release_pass() {
    let (path, text) = main(GOOD);
    let text = text.replacen("ubuntu-24.04", "ubuntu-24.04-arm", 1);
    assert_eq!(check(&[(path, text)]), NONE);
}

#[test]
fn a_latest_or_hidden_runner_image_fails() {
    let (path, text) = main(GOOD);
    let text = text.replace(
        "  a:\n    runs-on: ubuntu-24.04\n",
        "  a:\n    runs-on: Ubuntu-Latest\n  c:\n    runs-on: ${{ matrix.os }}\n  d:\n    \
         runs-on: [self-hosted, linux]\n  e:\n    steps: []\n  f:\n    runs-on: macos-LATEST-xlarge\n",
    )
    .replace("needs: [a, b]", "needs: [a, b, c, d, e, f]");
    assert_eq!(
        check(&[(path, text)]),
        [
            ".github/workflows/ci.yml: job `a`: runs on `Ubuntu-Latest`; name the image by \
             release instead",
            ".github/workflows/ci.yml: job `c`: names its runner with an expression; name the \
             image by release",
            ".github/workflows/ci.yml: job `d`: has no plain `runs-on` image name; name the \
             image by release",
            ".github/workflows/ci.yml: job `e`: has no plain `runs-on` image name; name the \
             image by release",
            ".github/workflows/ci.yml: job `f`: runs on `macos-LATEST-xlarge`; name the image \
             by release instead",
        ]
    );
}

#[test]
fn files_that_cannot_be_read_are_errors() {
    let bad = |text: &str| problems(&[(MAIN.to_owned(), text.to_owned())], &[]).unwrap_err();
    assert_eq!(
        bad("name: CI\n"),
        ".github/workflows/ci.yml has no `jobs` table"
    );
    assert_eq!(bad(""), ".github/workflows/ci.yml is empty");
    assert!(bad("jobs: [\n").starts_with(".github/workflows/ci.yml cannot be parsed:"));
}
