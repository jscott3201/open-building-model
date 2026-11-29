//! The steps of the gate, in order, and the runner that walks them.

use std::path::Path;
use std::process::Command;

use crate::checks;
use crate::repo;
use crate::tree::{Finding, Tree};
use crate::vectors;

/// A tree check: what it found wrong in the files of the repository.
pub type TreeCheck = fn(&Tree) -> Result<Vec<Finding>, String>;

/// A task that reports its own problems and returns why it failed.
pub type Task = fn(&Path) -> Result<(), String>;

/// What a step does.
#[derive(Clone, Copy)]
pub enum Action {
    /// Runs `cargo` once per argument list, in order; `{profile}` is the
    /// nextest profile.
    Cargo(&'static [&'static [&'static str]]),
    /// Runs a tree check written in this crate.
    Tree(TreeCheck),
    /// Runs a task written in this crate; the second part is the commands
    /// it stands for, for messages.
    Task(Task, &'static [&'static str]),
}

/// One step of the gate.
#[derive(Clone, Copy)]
pub struct Step {
    /// The name, as in `cargo xtask check <name>`.
    pub name: &'static str,
    /// One line on what it enforces.
    pub about: &'static str,
    /// What it runs.
    pub action: Action,
    /// What to tell someone when the step fails; may be empty.
    pub hint: &'static str,
    /// How to install the cargo subcommand the step needs, told when cargo
    /// itself fails (exit code 101, as for "no such command"); may be empty.
    pub install: &'static str,
}

/// Environment variables removed from every cargo child, by exact name:
/// the nextest overrides of the strict profile; every way to hand the
/// compiler flags or a wrapper, which could switch warnings and lints off;
/// every way to name another compiler, rustdoc or rustfmt, which could make
/// a failing step pass; `RUSTC_BOOTSTRAP`, which lets a stable toolchain
/// accept unstable features and cargo's `-Z` settings; `CLIPPY_CONF_DIR`,
/// which points clippy at a configuration that can relax its lints;
/// `CARGO_BUILD_TARGET`, which would lint and test another target than the
/// one CI checks; `CARGO_BUILD_WARNINGS`, which changes how cargo treats
/// warnings; and `CARGO_RESOLVER_LOCKFILE_PATH`, which swaps the committed
/// `Cargo.lock` that `--locked` and cargo-deny read for another file.
pub const REMOVED_ENV: &[&str] = &[
    "NEXTEST_RETRIES",
    "NEXTEST_FLAKY_RESULT",
    "NEXTEST_NO_TESTS",
    "NEXTEST_PROFILE",
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTDOCFLAGS",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC",
    "RUSTDOC",
    "RUSTFMT",
    "RUSTC_BOOTSTRAP",
    "CLIPPY_CONF_DIR",
    "CARGO_BUILD_RUSTC",
    "CARGO_BUILD_RUSTDOC",
    "CARGO_BUILD_TARGET",
    "CARGO_BUILD_WARNINGS",
    "CARGO_RESOLVER_LOCKFILE_PATH",
];

/// Beginnings that make a variable one to remove: `CARGO_ALIAS_<NAME>`
/// defines an alias, which replaces an external command such as `deny` or
/// `nextest`; `CARGO_PROFILE_<NAME>_*` changes a build profile, which can
/// switch debug assertions and overflow checks off in the tests;
/// `CARGO_UNSTABLE_*` sets cargo's `-Z` options; and `__CARGO_*` are cargo's
/// own test hooks, one of which makes a stable cargo act as a nightly one.
pub const REMOVED_PREFIXES: &[&str] = &[
    "CARGO_ALIAS_",
    "CARGO_PROFILE_",
    "CARGO_UNSTABLE_",
    "__CARGO_",
];

/// Endings that make any `CARGO_*` variable one to remove: cargo reads
/// `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_<TRIPLE>_RUSTFLAGS`,
/// `CARGO_BUILD_RUSTC_WRAPPER` and their like as configuration;
/// `CARGO_TARGET_<TRIPLE>_RUNNER` names a program to run tests and doctests
/// with instead of running them; and `CARGO_TARGET_<TRIPLE>_LINKER` names a
/// program that writes the test binaries, which could write ones that pass.
pub const REMOVED_CARGO_ENDINGS: &[&str] = &[
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "_RUNNER",
    "_LINKER",
];

/// Whether the environment variable `name` could loosen a cargo step. Names
/// are compared without regard to case, as Windows compares them.
pub fn loosens(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    REMOVED_ENV.contains(&name.as_str())
        || REMOVED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        || (name.starts_with("CARGO_")
            && REMOVED_CARGO_ENDINGS
                .iter()
                .any(|ending| name.ends_with(ending)))
}

/// A step with no hint and no tool to install.
const fn step(name: &'static str, about: &'static str, action: Action) -> Step {
    Step {
        name,
        about,
        action,
        hint: "",
        install: "",
    }
}

/// The gate: every step, in the order it runs. Every cargo command that
/// takes `--locked` has it.
pub const STEPS: &[Step] = &[
    Step {
        hint: "run `cargo fmt --all`",
        ..step(
            "fmt",
            "rustfmt leaves the code unchanged",
            Action::Cargo(&[&["fmt", "--all", "--check"]]),
        )
    },
    step(
        "clippy",
        "zero clippy warnings, which includes missing_docs",
        Action::Cargo(&[&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ]]),
    ),
    Step {
        install: "cargo-nextest 0.9.150 or later: `cargo install cargo-nextest --locked`",
        ..step(
            "nextest",
            "every test passes under cargo-nextest, and there is at least one",
            Action::Cargo(&[&[
                "nextest",
                "run",
                "--workspace",
                "--locked",
                "--profile",
                "{profile}",
                "--no-tests",
                "fail",
            ]]),
        )
    },
    step(
        "doctest",
        "every doctest passes; nextest does not run them",
        Action::Cargo(&[&["test", "--doc", "--workspace", "--locked"]]),
    ),
    Step {
        install: "cargo-deny: `cargo install cargo-deny --locked`",
        ..step(
            "deny",
            "cargo-deny: advisories, bans, licences and sources (deny.toml)",
            Action::Cargo(&[&["deny", "--locked", "check"]]),
        )
    },
    step(
        "check-repo",
        "git tracks no ontology or standards file, and every crate carries the licence",
        Action::Task(repo::check_repo, &["cargo xtask check-repo"]),
    ),
    step(
        "lints",
        "the workspace lints stay strict, every package inherits them, every crate root \
         carries the two attributes",
        Action::Tree(checks::lints::check),
    ),
    step(
        "lint-allows",
        "no allow or expect attribute switches off a lint the gate relies on",
        Action::Tree(checks::lint_allows::check),
    ),
    step(
        "cargo-config",
        "committed cargo config holds the `xtask` alias only: no compiler flags, no replaced command",
        Action::Tree(checks::cargo_config::check),
    ),
    step(
        "file-size",
        "no source file over 700 lines",
        Action::Tree(checks::file_size::check),
    ),
    step(
        "vectors",
        "the committed evidence test vectors are what the generator writes",
        Action::Task(vectors::check, vectors::COMMANDS),
    ),
];

/// The step called `name`.
pub fn find(name: &str) -> Option<&'static Step> {
    STEPS.iter().find(|step| step.name == name)
}

/// Settings for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The nextest profile.
    pub profile: String,
    /// Run every step even after one fails.
    pub keep_going: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            profile: "default".to_owned(),
            keep_going: false,
        }
    }
}

/// The arguments of a cargo command, with the profile filled in.
pub fn cargo_args(template: &[&str], options: &Options) -> Vec<String> {
    template
        .iter()
        .map(|arg| arg.replace("{profile}", &options.profile))
        .collect()
}

/// The command lines of a step, for messages.
pub fn describe(step: &Step, options: &Options) -> Vec<String> {
    match step.action {
        Action::Cargo(commands) => commands
            .iter()
            .map(|template| format!("cargo {}", cargo_args(template, options).join(" ")))
            .collect(),
        Action::Tree(_) => vec![format!("cargo xtask check {}", step.name)],
        Action::Task(_, commands) => commands.iter().map(|line| (*line).to_owned()).collect(),
    }
}

/// The cargo child for one command of a step, in `root`, with every
/// environment variable that [`loosens`] a step taken out: the fixed names,
/// and whatever in `environment` (the names set for this process) matches
/// the `CARGO_*` endings.
pub fn cargo_command(args: &[String], root: &Path, environment: &[String]) -> Command {
    // Under `cargo xtask`, CARGO is the cargo that started this tool.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command.args(args).current_dir(root);
    for name in REMOVED_ENV {
        command.env_remove(name);
    }
    for name in environment.iter().filter(|name| loosens(name)) {
        command.env_remove(name);
    }
    command
}

/// The names of the environment variables set for this process.
fn environment_names() -> Vec<String> {
    std::env::vars_os()
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect()
}

/// What to say when a cargo command of `step` ended with `code`.
pub fn cargo_failure(step: &Step, line: &str, code: Option<i32>) -> String {
    let ended = code.map_or("a signal".to_owned(), |code| format!("exit code {code}"));
    let hint = if code == Some(101) && !step.install.is_empty() {
        format!(
            " (if cargo found no such command, install {})",
            step.install
        )
    } else if step.hint.is_empty() {
        String::new()
    } else {
        format!(" ({})", step.hint)
    };
    format!("`{line}` ended with {ended}{hint}")
}

/// Runs one step for real in `root`. `Err` holds why it failed; the details
/// are already on the terminal.
pub fn execute(step: &Step, options: &Options, root: &Path) -> Result<(), String> {
    match step.action {
        Action::Cargo(commands) => {
            for template in commands {
                let args = cargo_args(template, options);
                let status = cargo_command(&args, root, &environment_names())
                    .status()
                    .map_err(|e| format!("cannot start cargo: {e}"))?;
                if !status.success() {
                    let line = format!("cargo {}", args.join(" "));
                    return Err(cargo_failure(step, &line, status.code()));
                }
            }
            Ok(())
        }
        Action::Tree(check) => {
            let tree = Tree::from_git(root, &|| repo::git_at(root))?;
            let findings = check(&tree)?;
            for finding in &findings {
                eprintln!("  {finding}");
            }
            match findings.len() {
                0 => Ok(()),
                1 => Err("1 problem, listed above".to_owned()),
                count => Err(format!("{count} problems, listed above")),
            }
        }
        Action::Task(task, _) => task(root),
    }
}

/// Walks `steps` with `run`, stopping at the first failure unless
/// `keep_going`. Returns the names of the steps that failed.
pub fn run_steps(
    steps: &[&Step],
    options: &Options,
    run: &mut dyn FnMut(&Step) -> Result<(), String>,
) -> Vec<&'static str> {
    let mut failed = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        eprintln!(
            "==> [{}/{}] {}: {}",
            index + 1,
            steps.len(),
            step.name,
            step.about
        );
        for line in describe(step, options) {
            eprintln!("  $ {line}");
        }
        if let Err(reason) = run(step) {
            eprintln!("FAILED {}: {reason}", step.name);
            failed.push(step.name);
            if !options.keep_going {
                let left = steps.len() - index - 1;
                if left > 0 {
                    eprintln!("{left} later step(s) not run; pass --keep-going to run them all.");
                }
                break;
            }
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<&'static str> {
        STEPS.iter().map(|step| step.name).collect()
    }

    #[test]
    fn the_gate_runs_these_steps_in_this_order() {
        assert_eq!(
            names(),
            [
                "fmt",
                "clippy",
                "nextest",
                "doctest",
                "deny",
                "check-repo",
                "lints",
                "lint-allows",
                "cargo-config",
                "file-size",
                "vectors"
            ]
        );
    }

    #[test]
    fn the_commands_are_the_agreed_ones() {
        let options = Options {
            profile: "ci".to_owned(),
            keep_going: false,
        };
        let lines: Vec<String> = STEPS
            .iter()
            .flat_map(|step| describe(step, &options))
            .collect();
        assert_eq!(
            lines,
            [
                "cargo fmt --all --check",
                "cargo clippy --workspace --all-targets --locked -- -D warnings",
                "cargo nextest run --workspace --locked --profile ci --no-tests fail",
                "cargo test --doc --workspace --locked",
                "cargo deny --locked check",
                "cargo xtask check-repo",
                "cargo xtask check lints",
                "cargo xtask check lint-allows",
                "cargo xtask check cargo-config",
                "cargo xtask check file-size",
                "python3 -B spec/evidence/generator/gen.py <temporary folder>/vectors",
                "python3 -B spec/evidence/generator/check_rfc8785.py <temporary folder>/vectors",
                "compare <temporary folder>/vectors with spec/evidence/vectors, git ls-files and \
                 git status",
            ]
        );
        assert_eq!(
            describe(find("nextest").unwrap(), &Options::default())[0],
            "cargo nextest run --workspace --locked --profile default --no-tests fail"
        );
    }

    #[test]
    fn every_cargo_command_but_fmt_is_locked() {
        for step in STEPS {
            let Action::Cargo(commands) = step.action else {
                continue;
            };
            for command in commands {
                assert!(
                    command[0] == "fmt" || command.contains(&"--locked"),
                    "{command:?}"
                );
            }
        }
    }

    #[test]
    fn the_environment_cannot_loosen_a_cargo_step() {
        let set = [
            "PATH",
            "CARGO_HOME",
            "CARGO_INCREMENTAL",
            "CARGO_BUILD_RUSTFLAGS",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTDOCFLAGS",
            "CARGO_BUILD_RUSTDOCFLAGS",
            "CARGO_BUILD_RUSTC_WRAPPER",
            "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
            "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER",
            "CARGO_ALIAS_DENY",
            "CARGO_ALIAS_NEXTEST",
            "cargo_alias_fmt",
            "CARGO_PROFILE_TEST_DEBUG_ASSERTIONS",
            "CARGO_PROFILE_DEV_OVERFLOW_CHECKS",
            "CARGO_UNSTABLE_BUILD_STD",
            "__CARGO_TEST_CHANNEL_OVERRIDE_DO_NOT_USE_THIS",
            "CARGO_BUILD_TARGET",
            "CARGO_BUILD_WARNINGS",
            "CARGO_RESOLVER_LOCKFILE_PATH",
            "RUSTFMT",
            "RUSTC_BOOTSTRAP",
            "CLIPPY_CONF_DIR",
            "CARGO_BUILD_JOBS",
            "CARGO_TARGET_DIR",
            "CARGO_TERM_COLOR",
            "NEXTEST_TEST_THREADS",
        ];
        let environment: Vec<String> = set.iter().map(|name| (*name).to_owned()).collect();
        let command = cargo_command(&["nextest".to_owned()], Path::new("."), &environment);
        let mut removed: Vec<String> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        removed.sort();
        assert_eq!(
            removed,
            [
                "CARGO_ALIAS_DENY",
                "CARGO_ALIAS_NEXTEST",
                "CARGO_BUILD_RUSTC",
                "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
                "CARGO_BUILD_RUSTC_WRAPPER",
                "CARGO_BUILD_RUSTDOC",
                "CARGO_BUILD_RUSTDOCFLAGS",
                "CARGO_BUILD_RUSTFLAGS",
                "CARGO_BUILD_TARGET",
                "CARGO_BUILD_WARNINGS",
                "CARGO_ENCODED_RUSTDOCFLAGS",
                "CARGO_ENCODED_RUSTFLAGS",
                "CARGO_PROFILE_DEV_OVERFLOW_CHECKS",
                "CARGO_PROFILE_TEST_DEBUG_ASSERTIONS",
                "CARGO_RESOLVER_LOCKFILE_PATH",
                "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER",
                "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
                "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER",
                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTDOCFLAGS",
                "CARGO_UNSTABLE_BUILD_STD",
                "CLIPPY_CONF_DIR",
                "NEXTEST_FLAKY_RESULT",
                "NEXTEST_NO_TESTS",
                "NEXTEST_PROFILE",
                "NEXTEST_RETRIES",
                "RUSTC",
                "RUSTC_BOOTSTRAP",
                "RUSTC_WORKSPACE_WRAPPER",
                "RUSTC_WRAPPER",
                "RUSTDOC",
                "RUSTDOCFLAGS",
                "RUSTFLAGS",
                "RUSTFMT",
                "__CARGO_TEST_CHANNEL_OVERRIDE_DO_NOT_USE_THIS",
                "cargo_alias_fmt",
            ]
        );
        for kept in [
            "PATH",
            "CARGO_HOME",
            "CARGO_INCREMENTAL",
            "CARGO",
            "RUSTUP_TOOLCHAIN",
            "CARGO_BUILD_JOBS",
            "CARGO_BUILD_TARGET_DIR",
            "CARGO_TARGET_DIR",
            "CARGO_TERM_COLOR",
            "CARGO_NET_OFFLINE",
            "CARGO_HTTP_TIMEOUT",
            "NEXTEST_TEST_THREADS",
            "RUST_TEST_THREADS",
            "TEST_RUNNER",
            "MY_LINKER",
            "ALIAS_DENY",
        ] {
            assert!(!loosens(kept), "{kept} must stay");
        }
    }

    #[test]
    fn a_missing_tool_fails_with_an_install_hint() {
        let nextest = find("nextest").unwrap();
        assert_eq!(
            cargo_failure(nextest, "cargo nextest run", Some(101)),
            "`cargo nextest run` ended with exit code 101 (if cargo found no such command, \
             install cargo-nextest 0.9.150 or later: `cargo install cargo-nextest --locked`)"
        );
        // A test failure is not a missing tool.
        assert_eq!(
            cargo_failure(nextest, "cargo nextest run", Some(100)),
            "`cargo nextest run` ended with exit code 100"
        );
        let deny = find("deny").unwrap();
        assert!(
            cargo_failure(deny, "cargo deny", Some(101))
                .ends_with("install cargo-deny: `cargo install cargo-deny --locked`)")
        );
        assert_eq!(
            cargo_failure(find("fmt").unwrap(), "cargo fmt", Some(1)),
            "`cargo fmt` ended with exit code 1 (run `cargo fmt --all`)"
        );
        assert_eq!(
            cargo_failure(find("clippy").unwrap(), "cargo clippy", None),
            "`cargo clippy` ended with a signal"
        );
    }

    #[test]
    fn a_step_is_found_by_name() {
        assert_eq!(find("vectors").map(|step| step.name), Some("vectors"));
        assert!(find("nope").is_none());
    }

    /// Runs the whole gate with steps that fail when named in `bad`.
    fn walk(bad: &[&str], keep_going: bool) -> (Vec<&'static str>, Vec<&'static str>) {
        let steps: Vec<&Step> = STEPS.iter().collect();
        let options = Options {
            keep_going,
            ..Options::default()
        };
        let mut ran = Vec::new();
        let failed = run_steps(&steps, &options, &mut |step| {
            ran.push(step.name);
            if bad.contains(&step.name) {
                Err("seeded".to_owned())
            } else {
                Ok(())
            }
        });
        (ran, failed)
    }

    #[test]
    fn a_clean_gate_runs_every_step() {
        let (ran, failed) = walk(&[], false);
        assert_eq!(ran, names());
        assert!(failed.is_empty());
    }

    #[test]
    fn the_gate_stops_at_the_first_failure() {
        let (ran, failed) = walk(&["clippy", "deny"], false);
        assert_eq!(ran, ["fmt", "clippy"]);
        assert_eq!(failed, ["clippy"]);
    }

    #[test]
    fn keep_going_runs_every_step_and_reports_each_failure() {
        let (ran, failed) = walk(&["clippy", "vectors"], true);
        assert_eq!(ran, names());
        assert_eq!(failed, ["clippy", "vectors"]);
    }

    #[test]
    fn every_step_fails_the_gate_when_it_fails() {
        for step in STEPS {
            let (_, failed) = walk(&[step.name], false);
            assert_eq!(failed, [step.name]);
        }
    }
}
