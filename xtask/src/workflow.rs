//! Tests of the GitHub Actions files: the check `CI OK` is the one required
//! on `main`, so it must be produced by exactly one job, that job must wait
//! for every other job of its workflow and pass only when each of them
//! passed, and nothing may let a failing job count as passed.
//!
//! What they enforce, over every file in `.github/workflows/` and every
//! composite action (`action.yml`, `action.yaml`) the repository holds:
//!
//! - exactly one job, in `ci.yml`, is named `CI OK`, and no job name is an
//!   expression, which could evaluate to that name;
//! - no workflow grants `statuses: write`, `checks: write` or `write-all`,
//!   with which a job could post a status or check run named `CI OK`;
//! - no job and no step sets `continue-on-error`. On a step, it makes the
//!   step's conclusion `success` when it fails. On a job, GitHub documents
//!   that it "prevents a workflow run from failing when a job fails"
//!   (workflow syntax, `jobs.<job_id>.continue-on-error`); the `needs`
//!   context then documents only that `needs.<job_id>.result` is one of
//!   `success`, `failure`, `cancelled` or `skipped`, and a needed job
//!   with it set was seen to let `CI OK` pass while that job failed;
//! - every runner image is named by release: a plain name, without
//!   `latest` in any case (labels are not case-sensitive), and not an
//!   expression;
//! - the `CI OK` job runs with exactly `always()` (or `${{ always() }}`),
//!   needs every other job of its workflow, holds no other keys than its
//!   name, condition, needs, runner, timeout and steps, and its steps are
//!   exactly the pinned one below, which names its shell, so no default
//!   shell, container or earlier step can change what it runs;
//! - the workflow level `env` of that workflow sets only `CARGO_*` and
//!   `NEXTEST_*` names, so it cannot set what bash reads at start, such as
//!   `BASH_ENV` or `SHELLOPTS`.

use std::collections::BTreeSet;
use std::path::Path;

use yaml_rust2::yaml::Hash;
use yaml_rust2::{Yaml, YamlLoader};

use crate::text::shown;

/// The folder of workflow files, from the repository root.
const WORKFLOWS: &str = ".github/workflows";

/// The workflow that holds the fan-in job.
const MAIN: &str = ".github/workflows/ci.yml";

/// The display name of the fan-in job: the required check.
const FAN_IN: &str = "CI OK";

/// The conditions the fan-in job may run under, after trimming.
const ALWAYS: &[&str] = &["always()", "${{ always() }}"];

/// The keys the fan-in job may have.
const FAN_IN_KEYS: &[&str] = &["name", "if", "needs", "runs-on", "timeout-minutes", "steps"];

/// The one step of the fan-in job: its name, shell, environment and script.
const STEP_NAME: &str = "Every job passed";
const STEP_SHELL: &str = "bash";
const STEP_ENV: (&str, &str) = ("RESULTS", "${{ join(needs.*.result, ' ') }}");
const STEP_RUN: &str = "echo \"job results: $RESULTS\"\n[ -n \"$RESULTS\" ] || exit 1\n\
                        for result in $RESULTS; do\n  [ \"$result\" = \"success\" ] || exit 1\n\
                        done\n";

/// One file: its path from the repository root and its text.
type File = (String, String);

/// Parses `text`, the file at `path`, into its first document.
fn parse(path: &str, text: &str) -> Result<Yaml, String> {
    let mut documents = YamlLoader::load_from_str(text)
        .map_err(|error| format!("{path} cannot be parsed: {error}"))?;
    if documents.is_empty() {
        return Err(format!("{path} is empty"));
    }
    Ok(documents.swap_remove(0))
}

/// The `jobs` table of a workflow.
fn jobs<'a>(path: &str, workflow: &'a Yaml) -> Result<&'a Hash, String> {
    workflow["jobs"]
        .as_hash()
        .ok_or_else(|| format!("{path} has no `jobs` table"))
}

/// What is wrong with the workflows and composite actions given.
fn problems(workflows: &[File], actions: &[File]) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let mut fan_ins = Vec::new();
    for (path, text) in workflows {
        let workflow = parse(path, text)?;
        permissions(path, "the workflow", &workflow["permissions"], &mut found);
        for (key, job) in jobs(path, &workflow)? {
            let key = key
                .as_str()
                .ok_or_else(|| format!("{path}: a job key is not a string"))?;
            let shown_key = shown(key);
            let at = format!("{path}: job `{shown_key}`");
            let name = match &job["name"] {
                Yaml::BadValue => key.to_owned(),
                Yaml::String(name) => name.clone(),
                _ => {
                    found.push(format!("{at}: its name is not a string"));
                    continue;
                }
            };
            if name.contains("${{") {
                found.push(format!(
                    "{at}: its name is an expression, which could evaluate to `{FAN_IN}`"
                ));
            }
            if name.trim().eq_ignore_ascii_case(FAN_IN) {
                fan_ins.push((path.clone(), key.to_owned()));
            }
            permissions(
                path,
                &format!("job `{shown_key}`"),
                &job["permissions"],
                &mut found,
            );
            if !matches!(job["continue-on-error"], Yaml::BadValue) {
                found.push(format!(
                    "{at}: sets `continue-on-error`, which lets the job fail without failing \
                     the run"
                ));
            }
            steps_without_continue(&at, &job["steps"], &mut found);
            runner(&at, &job["runs-on"], &mut found);
        }
    }
    for (path, text) in actions {
        let action = parse(path, text)?;
        steps_without_continue(path, &action["runs"]["steps"], &mut found);
    }
    match &fan_ins[..] {
        [(path, key)] if path == MAIN => {
            let (_, text) = workflows
                .iter()
                .find(|(path, _)| path == MAIN)
                .ok_or("the main workflow is missing")?;
            fan_in(&parse(MAIN, text)?, key, &mut found)?;
        }
        [] => found.push(format!("no job in `{MAIN}` is named `{FAN_IN}`")),
        many => found.push(format!(
            "exactly one job, in `{MAIN}`, may be named `{FAN_IN}`; these are: {}",
            many.iter()
                .map(|(path, key)| format!("{path} `{}`", shown(key)))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
    Ok(found)
}

/// Fails a `permissions` value that lets a job write statuses or checks.
fn permissions(path: &str, what: &str, value: &Yaml, found: &mut Vec<String>) {
    let bad = match value {
        Yaml::String(all) => all.trim() == "write-all",
        Yaml::Hash(table) => ["statuses", "checks"].iter().any(|scope| {
            table
                .get(&Yaml::String((*scope).to_owned()))
                .is_some_and(|level| {
                    level.as_str() != Some("read") && level.as_str() != Some("none")
                })
        }),
        _ => false,
    };
    if bad {
        found.push(format!(
            "{path}: {what} may write statuses or checks, so a job could post `{FAN_IN}` itself"
        ));
    }
}

/// Fails any step in `steps` that sets `continue-on-error`.
fn steps_without_continue(at: &str, steps: &Yaml, found: &mut Vec<String>) {
    let Some(steps) = steps.as_vec() else {
        return;
    };
    for (index, step) in steps.iter().enumerate() {
        if !matches!(step["continue-on-error"], Yaml::BadValue) {
            found.push(format!(
                "{at}: step {} sets `continue-on-error`, which makes a failing step count as \
                 passed",
                index + 1
            ));
        }
    }
}

/// Fails a runner image that is not a plain name by release.
fn runner(at: &str, runs_on: &Yaml, found: &mut Vec<String>) {
    match runs_on.as_str() {
        Some(image) if image.to_ascii_lowercase().contains("latest") => found.push(format!(
            "{at}: runs on `{}`; name the image by release instead",
            shown(image)
        )),
        Some(image) if image.contains("${{") => found.push(format!(
            "{at}: names its runner with an expression; name the image by release"
        )),
        Some(_) => {}
        None => found.push(format!(
            "{at}: has no plain `runs-on` image name; name the image by release"
        )),
    }
}

/// What is wrong with the fan-in job `key` of the main workflow.
fn fan_in(workflow: &Yaml, key: &str, found: &mut Vec<String>) -> Result<(), String> {
    let jobs = jobs(MAIN, workflow)?;
    let job = &workflow["jobs"][key];
    let at = format!("{MAIN}: `{FAN_IN}`");
    if let Some(table) = job.as_hash() {
        for extra in table.keys().filter_map(Yaml::as_str) {
            if !FAN_IN_KEYS.contains(&extra) {
                found.push(format!(
                    "{at} may not set `{}`; it holds only {}",
                    shown(extra),
                    FAN_IN_KEYS.join(", ")
                ));
            }
        }
    }
    let others: BTreeSet<&str> = jobs
        .keys()
        .filter_map(Yaml::as_str)
        .filter(|other| *other != key)
        .collect();
    let needs: BTreeSet<&str> = match &job["needs"] {
        Yaml::String(one) => BTreeSet::from([one.as_str()]),
        Yaml::Array(many) => many.iter().filter_map(Yaml::as_str).collect(),
        _ => BTreeSet::new(),
    };
    for other in others.difference(&needs) {
        found.push(format!(
            "job `{}` is not in the `needs` of `{FAN_IN}`, so its failure would not block a \
             merge",
            shown(other)
        ));
    }
    for name in needs.difference(&others) {
        found.push(format!(
            "`{FAN_IN}` needs `{}`, which is not a job",
            shown(name)
        ));
    }
    // Without it, a failed job skips the fan-in job, and a skipped required
    // check does not block a merge. Exactly that: any other condition, such
    // as `always() && ..`, can skip it on some events.
    if !job["if"]
        .as_str()
        .is_some_and(|condition| ALWAYS.contains(&condition.trim()))
    {
        found.push(format!(
            "{at} must run with exactly `if: always()` or `if: ${{{{ always() }}}}`"
        ));
    }
    if !pinned_steps(&job["steps"]) {
        found.push(format!(
            "{at} must have exactly one step, `{STEP_NAME}`, with `shell: {STEP_SHELL}`, the \
             `RESULTS` variable and the script pinned in xtask/src/workflow.rs"
        ));
    }
    if let Some(env) = workflow["env"].as_hash() {
        for name in env.keys() {
            let name = name.as_str().unwrap_or("");
            if !(name.starts_with("CARGO_") || name.starts_with("NEXTEST_")) {
                found.push(format!(
                    "{MAIN}: the workflow `env` sets `{}`; only `CARGO_*` and `NEXTEST_*` names \
                     are allowed there, so nothing can change how `{FAN_IN}` runs its shell",
                    shown(name)
                ));
            }
        }
    }
    Ok(())
}

/// Whether `steps` is exactly the pinned step of the fan-in job.
fn pinned_steps(steps: &Yaml) -> bool {
    let Some([step]) = steps.as_vec().map(Vec::as_slice) else {
        return false;
    };
    let Some(table) = step.as_hash() else {
        return false;
    };
    let env = step["env"].as_hash();
    table.len() == 4
        && step["name"].as_str() == Some(STEP_NAME)
        && step["shell"].as_str() == Some(STEP_SHELL)
        && step["run"].as_str() == Some(STEP_RUN)
        && env.is_some_and(|env| env.len() == 1)
        && step["env"][STEP_ENV.0].as_str() == Some(STEP_ENV.1)
}

/// The workflow files and composite actions of the repository at `root`.
fn repository_files(root: &Path) -> (Vec<File>, Vec<File>) {
    let read = |path: &str| {
        let text = std::fs::read_to_string(root.join(path)).expect("read a workflow file");
        (path.to_owned(), text)
    };
    let mut workflows: Vec<File> = std::fs::read_dir(root.join(WORKFLOWS))
        .expect("list the workflows")
        .map(|entry| {
            let name = entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("UTF-8");
            format!("{WORKFLOWS}/{name}")
        })
        .filter(|path| path.ends_with(".yml") || path.ends_with(".yaml"))
        .map(|path| read(&path))
        .collect();
    workflows.sort();
    let actions = crate::tree::fixture::this_repository()
        .files()
        .iter()
        .filter(|path| {
            let name = crate::tree::file_name(path);
            name == "action.yml" || name == "action.yaml"
        })
        .map(|path| read(path))
        .collect();
    (workflows, actions)
}

#[cfg(test)]
mod tests;
