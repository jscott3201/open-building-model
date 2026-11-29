//! The steps of the gate, in order, and the runner that walks them.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::checks;
use crate::env;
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
        "tool-config",
        "clippy and rustfmt run with their defaults: empty `clippy.toml` and `rustfmt.toml` at \
         the root, no other configuration of either",
        Action::Tree(checks::tool_config::check),
    ),
    step(
        "file-size",
        "no source file over 700 lines",
        Action::Tree(checks::file_size::check),
    ),
    step(
        "vectors",
        "the committed evidence test vectors are what the committed generator writes",
        Action::Task(vectors::check, vectors::COMMANDS),
    ),
];

/// The last line the gate prints when every selected step passed, naming
/// them, so that CI can check that this exact run finished and passed: a
/// generic "passed" printed by anything else does not match it. The gate has
/// no option that skips a check, so the line never needs to say one was
/// skipped.
pub fn passed_line(names: &[&str]) -> String {
    format!(
        "gate: all {} step(s) passed: {}",
        names.len(),
        names.join(", ")
    )
}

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

/// The cargo child for one command of a step, in `root`. It gets the
/// variables of `parent` that [`env::strips_for_tools`] does not remove.
pub fn cargo_command(args: &[String], root: &Path, parent: &[(OsString, OsString)]) -> Command {
    // Under `cargo xtask`, CARGO is the cargo that started this tool.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command.args(args).current_dir(root);
    env::set(&mut command, parent, env::strips_for_tools);
    command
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
                let status = cargo_command(&args, root, &env::parent())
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
    use crate::tree::fixture::Fixture;

    /// A one-crate workspace with its lockfile, whose code has a warning.
    fn seed_crate() -> Fixture {
        Fixture::new()
            .file(
                "Cargo.toml",
                "[package]\nname = \"seed\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
                 [workspace]\n",
            )
            .file(
                "Cargo.lock",
                "version = 4\n\n[[package]]\nname = \"seed\"\nversion = \"0.0.0\"\n",
            )
            .file(
                "src/lib.rs",
                "//! A seed.\npub fn f() {\n    let x = 1;\n}\n",
            )
    }

    /// Whether `cargo check` passes in `fixture` with `seeded` added to this
    /// process's environment, started by the gate or, for `gate == false`,
    /// plainly.
    fn check_passes(fixture: &Fixture, seeded: &[(&str, &str)], gate: bool) -> bool {
        let args: Vec<String> = ["check", "--quiet", "--locked", "--offline"]
            .iter()
            .map(|arg| (*arg).to_owned())
            .collect();
        let mut parent = env::parent();
        for (name, value) in seeded {
            parent.push(((*name).into(), (*value).into()));
        }
        let mut command = if gate {
            cargo_command(&args, fixture.root(), &parent)
        } else {
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let mut command = Command::new(cargo);
            command.args(&args).current_dir(fixture.root());
            command.envs(parent);
            command
        };
        command
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .expect("start cargo")
            .success()
    }

    #[test]
    fn seeded_cargo_variables_do_not_reach_the_cargo_the_gate_starts() {
        let fixture = seed_crate();
        let missing_lock = fixture.root().join("elsewhere/Cargo.lock");
        let missing_lock = missing_lock.to_string_lossy();
        let seeds: [&[(&str, &str)]; 4] = [
            // Would turn the warning in the seed into an error.
            &[("CARGO_BUILD_WARNINGS", "deny")],
            // Would build for a target that does not exist.
            &[("CARGO_BUILD_TARGET", "obm-no-such-target")],
            // Would make `--locked` read a lockfile that does not exist.
            &[("CARGO_RESOLVER_LOCKFILE_PATH", &missing_lock)],
            // Would build a standard library crate that does not exist.
            &[
                ("RUSTC_BOOTSTRAP", "1"),
                ("CARGO_UNSTABLE_BUILD_STD", "obm-no-such-crate"),
            ],
        ];
        assert!(
            check_passes(&fixture, &[], true),
            "the seed crate must build"
        );
        for seed in seeds {
            // The seed works on a plain cargo, so the test means something.
            assert!(
                !check_passes(&fixture, seed, false),
                "{seed:?} has no effect"
            );
            assert!(check_passes(&fixture, seed, true), "{seed:?} reached cargo");
        }
    }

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
                "tool-config",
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
                "cargo xtask check tool-config",
                "cargo xtask check file-size",
                "git cat-file --batch: HEAD's spec/evidence/generator into <temporary folder>",
                "python3 -I -B <temporary folder>/spec/evidence/generator/gen.py <temporary \
                 folder>/vectors",
                "python3 -I -B <temporary folder>/spec/evidence/generator/check_rfc8785.py \
                 <temporary folder>/vectors",
                "compare <temporary folder>/vectors with HEAD, the index and the working tree of \
                 spec/evidence/vectors",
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
