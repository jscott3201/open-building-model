//! Repository tasks for open-building-model, run as `cargo xtask <task>`.
//!
//! - `gate` runs every check, locally and in CI, stopping at the first
//!   failure (`--keep-going` runs them all, `--profile <name>` picks the
//!   nextest profile). The steps are in [`steps::STEPS`].
//! - `check <step>` runs one step of the gate alone, and `list` prints them.
//! - `fetch-profile` downloads each pinned profile asset into the local,
//!   git-ignored cache and checks it against its SHA-256 pin.
//! - `check-repo` fails if git tracks an ontology or standards file, or if a
//!   crate manifest does not carry the repository's licence expression. It
//!   is also a step of the gate.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod cargo_meta;
mod checks;
mod env;
mod fetch;
mod lex;
mod repo;
mod steps;
mod text;
mod tree;
mod vectors;
#[cfg(test)]
mod workflow;

// The pin, the verify function and the cache layout are compiled in from the
// `obm-profile` sources instead of through a dependency on the crate. The
// crate's build script fails when a cached asset does not match its pin, and
// this tool is what repairs the cache, so it must build in that state.
#[allow(
    dead_code,
    reason = "shared with obm-profile; this tool uses part of it"
)]
#[path = "../../crates/obm-profile/src/cache.rs"]
mod cache;
#[allow(
    dead_code,
    reason = "shared with obm-profile; this tool uses part of it"
)]
#[path = "../../crates/obm-profile/src/pin.rs"]
mod pin;
#[allow(
    dead_code,
    reason = "shared with obm-profile; this tool uses part of it"
)]
#[path = "../../crates/obm-profile/src/verify.rs"]
mod verify;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use steps::{Options, STEPS, Step};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// Run every step of the gate.
    Gate(Options),
    /// Run one step of the gate.
    Check(&'static str, Options),
    /// Print the steps.
    List,
    /// Download and verify the profile assets.
    FetchProfile,
    /// Check what git tracks.
    CheckRepo,
    /// Print the usage.
    Help,
}

const USAGE: &str = "\
usage: cargo xtask <task>

tasks:
  gate [--profile <nextest profile>] [--keep-going]
                  run every step below, stopping at the first failure
  check <step> [--profile <nextest profile>]
                  run one step of the gate
  list            print the steps of the gate
  fetch-profile   download the pinned profile assets into the local cache and
                  verify each against its SHA-256 pin
  check-repo      fail if git tracks an ontology or standards file, or if a
                  crate manifest lacks the licence expression

steps of the gate:
";

/// The usage text, with the steps of the gate.
fn usage() -> String {
    let mut text = String::from(USAGE);
    for step in STEPS {
        text.push_str(&format!("  {:<15} {}\n", step.name, step.about));
    }
    text
}

/// Reads the command line (without the program name).
fn parse(args: &[String]) -> Result<Request, String> {
    let mut words = args.iter().map(String::as_str);
    let command = words.next().ok_or("a task is needed")?;
    let takes_profile = matches!(command, "gate" | "check");
    let mut options = Options::default();
    let mut step: Option<&'static str> = None;
    while let Some(word) = words.next() {
        match word {
            "--keep-going" if command == "gate" => options.keep_going = true,
            "--profile" if takes_profile => {
                let value = words
                    .next()
                    .ok_or("--profile needs a nextest profile name")?;
                options.profile = value.to_owned();
            }
            word if takes_profile && word.starts_with("--profile=") => {
                options.profile = word["--profile=".len()..].to_owned();
            }
            word if command == "check" && step.is_none() && !word.starts_with('-') => {
                let found = steps::find(word).ok_or_else(|| {
                    format!("no step called `{word}`; `cargo xtask list` shows them")
                })?;
                step = Some(found.name);
            }
            other => return Err(format!("unexpected argument `{other}` for `{command}`")),
        }
    }
    if options.profile.is_empty() || options.profile.starts_with('-') {
        return Err("--profile needs a nextest profile name".to_owned());
    }
    match command {
        "gate" => Ok(Request::Gate(options)),
        "check" => match step {
            Some(name) => Ok(Request::Check(name, options)),
            None => Err("`check` needs a step name; `cargo xtask list` shows them".to_owned()),
        },
        "list" => Ok(Request::List),
        "fetch-profile" => Ok(Request::FetchProfile),
        "check-repo" => Ok(Request::CheckRepo),
        "help" | "--help" | "-h" => Ok(Request::Help),
        other => Err(format!("unknown task `{other}`")),
    }
}

/// Returns the workspace root, the parent of this crate's folder.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Runs the selected steps of the gate and says what failed.
fn run(selected: &[&Step], options: &Options) -> ExitCode {
    let root = workspace_root();
    let failed = steps::run_steps(selected, options, &mut |step| {
        steps::execute(step, options, &root)
    });
    if failed.is_empty() {
        let names: Vec<&str> = selected.iter().map(|step| step.name).collect();
        eprintln!("{}", steps::passed_line(&names));
        return ExitCode::SUCCESS;
    }
    eprintln!("gate: FAILED at {}", failed.join(", "));
    for name in &failed {
        eprintln!("  rerun alone: cargo xtask check {name}");
    }
    ExitCode::FAILURE
}

/// Ends a task that is not a step of the gate.
fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        Ok(Request::Gate(options)) => run(&STEPS.iter().collect::<Vec<_>>(), &options),
        Ok(Request::Check(name, options)) => match steps::find(name) {
            Some(step) => run(&[step], &options),
            None => ExitCode::from(2),
        },
        Ok(Request::List) => {
            for step in STEPS {
                println!("{:<15} {}", step.name, step.about);
            }
            ExitCode::SUCCESS
        }
        Ok(Request::FetchProfile) => finish(fetch::fetch_profile(&workspace_root())),
        Ok(Request::CheckRepo) => finish(repo::check_repo(&workspace_root())),
        Ok(Request::Help) => {
            print!("{}", usage());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}\n\n{}", usage());
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Request, String> {
        parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
    }

    fn options(profile: &str, keep_going: bool) -> Options {
        Options {
            profile: profile.to_owned(),
            keep_going,
        }
    }

    #[test]
    fn gate_defaults_to_the_default_profile_and_stops_on_failure() {
        assert_eq!(
            parsed(&["gate"]),
            Ok(Request::Gate(options("default", false)))
        );
    }

    #[test]
    fn gate_takes_a_profile_and_keep_going() {
        assert_eq!(
            parsed(&["gate", "--profile", "ci", "--keep-going"]),
            Ok(Request::Gate(options("ci", true)))
        );
        assert_eq!(
            parsed(&["gate", "--profile=ci"]),
            Ok(Request::Gate(options("ci", false)))
        );
    }

    #[test]
    fn check_takes_one_known_step() {
        assert_eq!(
            parsed(&["check", "vectors"]),
            Ok(Request::Check("vectors", options("default", false)))
        );
        assert_eq!(
            parsed(&["check", "nextest", "--profile", "ci"]),
            Ok(Request::Check("nextest", options("ci", false)))
        );
        assert!(parsed(&["check"]).is_err());
        assert!(parsed(&["check", "nope"]).is_err());
        assert!(parsed(&["check", "fmt", "clippy"]).is_err());
    }

    #[test]
    fn every_step_can_be_run_alone() {
        for step in STEPS {
            assert_eq!(
                parsed(&["check", step.name]),
                Ok(Request::Check(step.name, Options::default()))
            );
        }
    }

    #[test]
    fn the_older_tasks_still_take_no_arguments() {
        assert_eq!(parsed(&["fetch-profile"]), Ok(Request::FetchProfile));
        assert_eq!(parsed(&["check-repo"]), Ok(Request::CheckRepo));
        assert!(parsed(&["fetch-profile", "now"]).is_err());
        assert!(parsed(&["check-repo", "--profile", "ci"]).is_err());
        assert!(parsed(&["list", "--keep-going"]).is_err());
    }

    #[test]
    fn bad_command_lines_are_errors() {
        assert!(parsed(&["gate", "--profile"]).is_err());
        assert!(parsed(&["gate", "--profile="]).is_err());
        assert!(parsed(&["gate", "--profile", "--keep-going"]).is_err());
        assert!(parsed(&["gate", "--fast"]).is_err());
        assert!(parsed(&["check", "fmt", "--keep-going"]).is_err());
        assert!(parsed(&["ship"]).is_err());
    }

    #[test]
    fn no_arguments_is_an_error_and_help_prints_the_usage() {
        assert_eq!(parsed(&[]), Err("a task is needed".to_owned()));
        assert_eq!(parsed(&["help"]), Ok(Request::Help));
        assert_eq!(parsed(&["--help"]), Ok(Request::Help));
        assert_eq!(parsed(&["list"]), Ok(Request::List));
        let usage = usage();
        for step in STEPS {
            assert!(usage.contains(step.name), "{}", step.name);
        }
        assert!(usage.contains("fetch-profile"));
    }

    #[test]
    fn the_workspace_root_holds_the_workspace_manifest() {
        assert!(workspace_root().join("Cargo.toml").is_file());
        assert!(workspace_root().join("xtask/Cargo.toml").is_file());
    }
}
