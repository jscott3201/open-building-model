//! The environment the gate hands to the programs it starts.
//!
//! Every program the gate starts gets the gate's own environment minus the
//! variables that could change its verdict. For the Rust tools that is
//! every variable of their families ([`TOOL_FAMILIES`]) except a short
//! keep-list ([`KEPT`], [`KEPT_PREFIXES`]): an unknown `CARGO_FOO` added by
//! a future cargo is removed by default. Git loses every `GIT_*` variable
//! and Python every `PYTHON*` one. The rest of the environment, such as
//! `PATH`, `HOME` and `RUSTUP_*`, is passed on untouched.
//!
//! This applies to what the gate passes to the programs it starts. Cargo
//! still sets its own variables (`CARGO_PKG_NAME`, `CARGO_MANIFEST_DIR` and
//! the like) for the compilers, build scripts and tests it runs in turn.

use std::ffi::OsString;
use std::process::Command;

/// The families of variables the Rust tools read, by the start of the
/// name, compared without regard to case. `CARGO` covers `CARGO_*` and
/// cargo's own `CARGO`; `RUSTC` covers the compiler, its wrappers and
/// `RUSTC_BOOTSTRAP`; `RUSTDOC` covers `RUSTDOCFLAGS`; `CLIPPY` covers
/// `CLIPPY_CONF_DIR` and `CLIPPY_ARGS`; `__CARGO` and `__NEXTEST` are the
/// tools' internal hooks.
pub const TOOL_FAMILIES: &[&str] = &[
    "CARGO",
    "RUSTC",
    "RUSTDOC",
    "RUSTFLAGS",
    "RUSTFMT",
    "CLIPPY",
    "NEXTEST",
    "__CARGO",
    "__NEXTEST",
];

/// Variables of the tool families that are kept, each with its reason.
/// None of them can change whether a step passes.
pub const KEPT: &[(&str, &str)] = &[
    (
        "CARGO",
        "the cargo that started the gate; the gate and nextest start cargo through it",
    ),
    (
        "CARGO_HOME",
        "where cargo keeps the registry cache and installed tools such as cargo-deny",
    ),
    (
        "CARGO_TARGET_DIR",
        "where build output goes; it changes no result",
    ),
    (
        "CARGO_BUILD_JOBS",
        "how many compiler processes run at once, which a shared machine limits",
    ),
    (
        "CARGO_INCREMENTAL",
        "whether build output is reused between runs; CI switches it off",
    ),
    (
        "NEXTEST_TEST_THREADS",
        "how many tests run at once, which a shared machine limits",
    ),
    ("NEXTEST_HIDE_PROGRESS_BAR", "display only"),
    ("NEXTEST_SHOW_PROGRESS", "display only"),
    (
        "NEXTEST_NO_INPUT_HANDLER",
        "stops nextest reading the keyboard, for runs without a terminal",
    ),
];

/// Beginnings of names in the tool families that are kept, each with its
/// reason.
pub const KEPT_PREFIXES: &[(&str, &str)] = &[
    (
        "CARGO_TERM_",
        "colour, progress and verbosity of cargo's output",
    ),
    (
        "CARGO_NET_",
        "network retries, offline mode and git fetching; the lockfile and its checksums fix what is built",
    ),
    (
        "CARGO_HTTP_",
        "proxy, timeouts and certificates for downloads; the checksums in the lockfile fix what is built",
    ),
];

/// Whether `name` is removed from the environment of a Rust tool.
pub fn strips_for_tools(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let in_family = TOOL_FAMILIES.iter().any(|family| name.starts_with(family));
    let kept = KEPT.iter().any(|(kept, _)| name == *kept)
        || KEPT_PREFIXES
            .iter()
            .any(|(prefix, _)| name.starts_with(prefix));
    in_family && !kept
}

/// Whether `name` is removed from the environment of `git`: every `GIT_*`
/// variable, any of which can point git at another repository, index or
/// configuration.
pub fn strips_for_git(name: &str) -> bool {
    name.to_ascii_uppercase().starts_with("GIT_")
}

/// Whether `name` is removed from the environment of Python: every
/// `PYTHON*` variable, such as `PYTHONPATH`, which can load other code.
pub fn strips_for_python(name: &str) -> bool {
    name.to_ascii_uppercase().starts_with("PYTHON")
}

/// The environment of this process.
pub fn parent() -> Vec<(OsString, OsString)> {
    std::env::vars_os().collect()
}

/// Gives `command` exactly the variables of `parent` that `strips` does not
/// name, and nothing else.
pub fn set(command: &mut Command, parent: &[(OsString, OsString)], strips: fn(&str) -> bool) {
    command.env_clear();
    for (name, value) in parent {
        if !strips(&name.to_string_lossy()) {
            command.env(name, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names `set` passes on from `names`, each with the value `x`.
    fn passed(names: &[&str], strips: fn(&str) -> bool) -> Vec<String> {
        let parent: Vec<(OsString, OsString)> = names
            .iter()
            .map(|name| (OsString::from(name), OsString::from("x")))
            .collect();
        let mut command = Command::new("true");
        set(&mut command, &parent, strips);
        let mut names: Vec<String> = command
            .get_envs()
            .filter(|(_, value)| value.is_some())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn the_tool_families_are_removed_but_for_the_keep_list() {
        let removed = [
            "CARGO_ALIAS_DENY",
            "cargo_alias_fmt",
            "CARGO_BUILD_TARGET",
            "CARGO_BUILD_WARNINGS",
            "CARGO_BUILD_RUSTFLAGS",
            "CARGO_BUILD_TARGET_DIR",
            "CARGO_RESOLVER_LOCKFILE_PATH",
            "CARGO_PROFILE_TEST_DEBUG_ASSERTIONS",
            "CARGO_UNSTABLE_BUILD_STD",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER",
            "CARGO_ENCODED_RUSTFLAGS",
            "CARGO_REGISTRIES_CRATES_IO_PROTOCOL",
            "CARGO_MANIFEST_DIR",
            "CARGO_PKG_NAME",
            // A variable a future cargo might add.
            "CARGO_FOO",
            "RUSTFLAGS",
            "RUSTDOCFLAGS",
            "RUSTC",
            "RUSTC_WRAPPER",
            "RUSTC_WORKSPACE_WRAPPER",
            "RUSTC_BOOTSTRAP",
            "RUSTDOC",
            "RUSTFMT",
            "CLIPPY_CONF_DIR",
            "CLIPPY_ARGS",
            "NEXTEST_RETRIES",
            "NEXTEST_PROFILE",
            "NEXTEST_FLAKY_RESULT",
            "NEXTEST_NO_TESTS",
            "NEXTEST_USER_CONFIG_FILE",
            "NEXTEST_VERSION",
            "__CARGO_TEST_CHANNEL_OVERRIDE_DO_NOT_USE_THIS",
            "__NEXTEST_ALT_TARGET_DIR",
        ];
        let kept = [
            "CARGO",
            "CARGO_HOME",
            "cargo_home",
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_JOBS",
            "CARGO_INCREMENTAL",
            "CARGO_TERM_COLOR",
            "CARGO_NET_OFFLINE",
            "CARGO_HTTP_TIMEOUT",
            "NEXTEST_TEST_THREADS",
            "NEXTEST_HIDE_PROGRESS_BAR",
            "NEXTEST_SHOW_PROGRESS",
            "NEXTEST_NO_INPUT_HANDLER",
            // Not a tool family: the rest of the environment.
            "PATH",
            "HOME",
            "RUSTUP_TOOLCHAIN",
            "RUSTUP_HOME",
            "RUST_TEST_THREADS",
            "RUST_BACKTRACE",
            "GIT_DIR",
            "PYTHONPATH",
            "TEST_RUNNER",
            "MY_CARGO_ALIAS",
        ];
        for name in removed {
            assert!(strips_for_tools(name), "{name} must be removed");
        }
        for name in kept {
            assert!(!strips_for_tools(name), "{name} must stay");
        }
        let all: Vec<&str> = removed.iter().chain(kept.iter()).copied().collect();
        assert_eq!(passed(&all, strips_for_tools), sorted(&kept));
    }

    #[test]
    fn every_kept_name_is_in_a_family_and_has_a_reason() {
        for (name, reason) in KEPT.iter().chain(KEPT_PREFIXES) {
            assert!(
                TOOL_FAMILIES.iter().any(|family| name.starts_with(family)),
                "{name} is kept but in no family"
            );
            assert!(!reason.is_empty(), "{name} has no reason");
        }
    }

    #[test]
    fn git_and_python_lose_their_own_families() {
        let names = [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_CONFIG_PARAMETERS",
            "git_dir",
            "PATH",
            "PYTHONPATH",
        ];
        assert_eq!(passed(&names, strips_for_git), ["PATH", "PYTHONPATH"]);
        let names = [
            "PYTHONPATH",
            "PYTHONHOME",
            "PYTHONSTARTUP",
            "PATH",
            "GIT_DIR",
        ];
        assert_eq!(passed(&names, strips_for_python), ["GIT_DIR", "PATH"]);
    }
}
