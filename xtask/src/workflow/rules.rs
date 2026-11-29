//! The rules every workflow file must keep, beyond the fan-in job: which
//! events start it, what its token may do, which environment variables it
//! sets, that no default changes how a step runs, and, for `ci.yml`, that
//! its jobs are exactly the pinned ones.

use yaml_rust2::{Yaml, YamlLoader};

use super::{MAIN, pinned};
use crate::text::shown;

/// Where an environment variable may be set in a workflow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    /// The workflow's own `env`.
    Workflow,
    /// A job's `env`.
    Job,
    /// A step's `env`.
    Step,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Level::Workflow => "workflow",
            Level::Job => "job",
            Level::Step => "step",
        }
    }
}

/// The environment variables a workflow may set, where, and why. Any other
/// name is refused: a variable such as `CARGO_TARGET_<TRIPLE>_RUNNER`,
/// `CARGO_ALIAS_XTASK`, `RUSTUP_TOOLCHAIN` or `BASH_ENV` set around the
/// gate would change what runs without changing a line the gate checks.
pub const ALLOWED_ENV: &[(&str, Level, &str)] = &[
    (
        "CARGO_TERM_COLOR",
        Level::Workflow,
        "colour in the logs; the gate keeps it for cargo",
    ),
    (
        "CARGO_INCREMENTAL",
        Level::Workflow,
        "no incremental build output in CI, which keeps the cache small; the gate keeps it",
    ),
    (
        "NEXTEST_VERSION",
        Level::Workflow,
        "the cargo-nextest version the install step installs; the gate removes it from cargo",
    ),
    (
        "CARGO_DENY_VERSION",
        Level::Workflow,
        "the cargo-deny version the install step installs; the gate removes it from cargo",
    ),
    (
        "MSRV",
        Level::Job,
        "the minimum supported Rust version the msrv job builds with",
    ),
    (
        "RUSTUP_TOOLCHAIN",
        Level::Job,
        "makes every rustc and cargo of the msrv job the MSRV one; ci.yml's pinned jobs keep \
         it out of the gate's job",
    ),
    (
        "RESULTS",
        Level::Step,
        "the results of the needed jobs, which the `CI OK` step reads",
    ),
];

/// The events a workflow may never run on: `pull_request_target` runs
/// code from a fork with the base repository's token and secrets, and
/// `workflow_run` runs after another workflow, with write access, on code
/// that workflow handed it.
const REFUSED_EVENTS: &[&str] = &["pull_request_target", "workflow_run"];

/// Workflows allowed a permission other than read, each with the scope and
/// the reason. Empty: no workflow needs one.
pub const WRITE_EXCEPTIONS: &[(&str, &str, &str)] = &[];

/// The rules on a workflow's own keys.
pub fn workflow(path: &str, workflow: &Yaml, found: &mut Vec<String>) {
    let at = shown(path);
    events(&at, &workflow["on"], found);
    if matches!(workflow["permissions"], Yaml::BadValue) {
        found.push(format!(
            "{at}: has no top-level `permissions`, so its token gets the repository's default, \
             which is set outside the repository; set `permissions: {{ contents: read }}`"
        ));
    }
    permissions(path, &at, "the workflow", &workflow["permissions"], found);
    if !matches!(workflow["defaults"], Yaml::BadValue) {
        found.push(format!(
            "{at}: sets `defaults`, which can change the shell or folder of every step; set \
             them on the step instead"
        ));
    }
    env(&at, Level::Workflow, &workflow["env"], found);
}

/// The rules on one job: its permissions, defaults and environment, and
/// the environment of its steps.
pub fn job(path: &str, at: &str, job: &Yaml, found: &mut Vec<String>) {
    permissions(path, at, "the job", &job["permissions"], found);
    if !matches!(job["defaults"], Yaml::BadValue) {
        found.push(format!(
            "{at}: sets `defaults`, which can change the shell or folder of every step; set \
             them on the step instead"
        ));
    }
    env(at, Level::Job, &job["env"], found);
    for (index, step) in job["steps"].as_vec().into_iter().flatten().enumerate() {
        env(
            &format!("{at}: step {}", index + 1),
            Level::Step,
            &step["env"],
            found,
        );
    }
}

/// Fails an `on` that names a refused event.
fn events(at: &str, on: &Yaml, found: &mut Vec<String>) {
    let names: Vec<&str> = match on {
        Yaml::String(one) => vec![one.as_str()],
        Yaml::Array(many) => many.iter().filter_map(Yaml::as_str).collect(),
        Yaml::Hash(table) => table.keys().filter_map(Yaml::as_str).collect(),
        _ => Vec::new(),
    };
    for name in names.iter().filter(|name| REFUSED_EVENTS.contains(name)) {
        found.push(format!(
            "{at}: runs on `{name}`, which runs with the base repository's rights on code it \
             did not check"
        ));
    }
}

/// Fails a `permissions` value that grants more than read, unless listed in
/// [`WRITE_EXCEPTIONS`].
fn permissions(path: &str, at: &str, what: &str, value: &Yaml, found: &mut Vec<String>) {
    let excepted = |scope: &str| {
        WRITE_EXCEPTIONS
            .iter()
            .any(|(file, allowed, _)| *file == path && *allowed == scope)
    };
    let mut refuse = |scope: &str| {
        if !excepted(scope) {
            found.push(format!(
                "{at}: {what} grants more than read (`{}`); only read scopes are allowed unless \
                 xtask/src/workflow/rules.rs lists an exception with its reason",
                shown(scope)
            ));
        }
    };
    match value {
        Yaml::BadValue => {}
        Yaml::String(all) if all.trim() == "read-all" => {}
        Yaml::String(all) => refuse(all),
        Yaml::Hash(table) => {
            for (scope, level) in table {
                let scope = scope.as_str().unwrap_or("?");
                if !matches!(level.as_str(), Some("read" | "none")) {
                    refuse(scope);
                }
            }
        }
        _ => refuse("?"),
    }
}

/// Fails an `env` that sets a name not allowed at `level`.
fn env(at: &str, level: Level, value: &Yaml, found: &mut Vec<String>) {
    let Some(table) = value.as_hash() else {
        if !matches!(value, Yaml::BadValue) {
            found.push(format!("{at}: its `env` is not a table of names"));
        }
        return;
    };
    for name in table.keys() {
        let name = name.as_str().unwrap_or("");
        let allowed = ALLOWED_ENV
            .iter()
            .any(|(allowed, at_level, _)| *allowed == name && *at_level == level);
        if !allowed {
            found.push(format!(
                "{at}: sets `{}` in its {} `env`, which is not on the list in \
                 xtask/src/workflow/rules.rs",
                shown(name),
                level.name()
            ));
        }
    }
}

/// Fails `ci.yml` when it is not exactly the pinned copy, its `name`
/// aside: every other top-level key (events, permissions, concurrency, the
/// `env` table with its values) and every job.
pub fn pinned(workflow: &Yaml, found: &mut Vec<String>) {
    let expected = YamlLoader::load_from_str(pinned::WORKFLOW).expect("the pinned copy parses");
    let expected = &expected[0];
    let (Some(actual_keys), Some(pinned_keys)) = (workflow.as_hash(), expected.as_hash()) else {
        found.push(format!("{MAIN}: is not a table"));
        return;
    };
    let mut keys: Vec<&Yaml> = actual_keys.keys().chain(pinned_keys.keys()).collect();
    keys.dedup();
    let mut seen = Vec::new();
    for key in keys {
        let name = key.as_str().unwrap_or("?");
        if name == "name" || name == "jobs" || seen.contains(&name) {
            continue;
        }
        seen.push(name);
        if workflow[name] != expected[name] {
            found.push(format!(
                "{MAIN}: `{}` differs from the pinned copy in xtask/src/workflow/pinned.rs; \
                 change both in the same pull request",
                shown(name)
            ));
        }
    }
    let (Some(actual), Some(pinned)) = (workflow["jobs"].as_hash(), expected["jobs"].as_hash())
    else {
        return;
    };
    for (key, job) in actual {
        let name = key.as_str().unwrap_or("?");
        match pinned.get(key) {
            Some(want) if want == job => {}
            Some(_) => found.push(format!(
                "{MAIN}: job `{}` differs from its pinned copy in xtask/src/workflow/pinned.rs; \
                 change both in the same pull request",
                shown(name)
            )),
            None => found.push(format!(
                "{MAIN}: job `{}` is not in xtask/src/workflow/pinned.rs; add it there in the \
                 same pull request",
                shown(name)
            )),
        }
    }
    for key in pinned.keys().filter(|key| !actual.contains_key(*key)) {
        found.push(format!(
            "{MAIN}: job `{}` is pinned in xtask/src/workflow/pinned.rs but missing here",
            shown(key.as_str().unwrap_or("?"))
        ));
    }
}
