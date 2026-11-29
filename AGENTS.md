# Rules for agents and contributors

`CLAUDE.md` is a symlink to this file.

## This repository is public

Everything committed here, and everything written in its issues and pull requests, is public. Put nothing private in it: no links to private documents or tools, no private plan or work-tracker identifiers, no names of private repositories, no customer or company planning detail. Explain decisions in plain words.

## Licence

- The code is licensed `MIT OR Apache-2.0`. The texts are `LICENSE-MIT` and `LICENSE-APACHE`.
- Every crate manifest says `license = "MIT OR Apache-2.0"` literally, not through workspace inheritance.
- Dependencies must be permissively licensed. No copyleft. `deny.toml` holds the allowed list; run `cargo deny check licenses` after adding or updating a dependency. Keep dependencies few. cargo-deny skips the licences of crates reached only through dev-dependencies unless told otherwise, so `deny.toml` sets `include-dev = true`: test and tool dependencies are held to the same list.

## No ontology or standards files in git

- Never commit an ontology or standards file: no Brick file, no ASHRAE 223 file, no RDF serialisation (`.ttl`, `.rdf`, `.owl`, `.nt`, `.nq`, `.n3`, `.trig` and the like), no archive or compressed file that could hold one, no standards PDF. This holds for tests and fixtures too.
- `.jsonld` and `.pdf` files are refused unless the exact path is listed, with a reason, in `EXCEPTIONS` in `xtask/src/repo.rs`. Adding a line there is a reviewed change; the list is empty.
- Do not copy text from those files into code, tests or documentation, and do not write their namespaces into code or tests.
- `cargo xtask check-repo` fails if git tracks such a file. The same check runs as a test.

## Assets by SHA-256 only

- Ontology assets belong to the profile. The pin in `crates/obm-profile/src/pin.rs` records, for each asset, its file name, the exact URL it was downloaded from and the SHA-256 of its bytes. An asset is identified by that hash, never by an upstream version name.
- `cargo xtask fetch-profile` downloads the assets into `.obm-cache/` and verifies each one. It exits non-zero on any mismatch.
- `.obm-cache/` is tracked only through its empty marker, `.obm-cache/.gitkeep`; everything else in it is git-ignored. Do not remove the marker: it makes the folder exist in every checkout, so the build script always has a folder to watch and never has to create one.
- The build script of `obm-profile` never touches the network. It fails the build when an asset in the cache does not match its pin. It does not check assets that have not been fetched, and it is not a run-time guarantee: code that loads an asset calls `verify` on the exact bytes it uses.
- `xtask` never depends on the `obm-profile` crate. It compiles the pin sources in with `#[path]`, because it is the tool that repairs a bad cache and must build when the `obm-profile` build fails. `check-repo` enforces this.
- To change a pin: download the asset from its official source into a folder outside the repository, compute the SHA-256 yourself, update the pin and the profile version, and say in the pull request where the bytes came from and when.

## Code

- Rust edition 2024.
- Toolchain and MSRV policy: `rust-toolchain.toml` pins the latest stable release, and `rust-version` in the workspace manifest is that release minus two (toolchain `1.100.1`, `rust-version = "1.98"`). The toolchain is bumped in a pull request of its own, with nothing else in it. CI builds the workspace and its tests on the MSRV; when `rust-version` changes, change `MSRV` in `.github/workflows/ci.yml` with it.
- Every crate starts with `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]`. No `unsafe`, anywhere.
- Lints come from `[workspace.lints]`; clippy warnings are errors.
- Library crates are named `obm-<name>` and live in `crates/`. `xtask` holds repository tasks and is not published.
- No source file (Rust, Python, shell, TOML, YAML) is longer than 700 lines, wherever it sits. Documents, data files such as the JSON test vectors, and lockfiles are exempt.

## Work

- One work item per pull request. Do not add crates or features a work item does not need.
- Before opening a pull request, the gate passes:

  ```sh
  cargo xtask gate
  ```

  It runs these steps in order and stops at the first that fails; `--keep-going` runs them all, and `cargo xtask check <step>` runs one alone. When every step it ran passed, its last line is `gate: all <n> step(s) passed: <the step names>` (for the whole gate: `gate: all 12 step(s) passed: fmt, clippy, nextest, doctest, deny, check-repo, lints, lint-allows, cargo-config, tool-config, file-size, vectors`); CI checks for that exact line. The gate has no option that skips a check.

  | Step | What it runs or checks |
  | --- | --- |
  | `fmt` | `cargo fmt --all --check` |
  | `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
  | `nextest` | `cargo nextest run --workspace --locked --profile <profile> --no-tests fail` (`--profile` on the gate picks it; the default is `default`) |
  | `doctest` | `cargo test --doc --workspace --locked` |
  | `deny` | `cargo deny --locked check` against `deny.toml`, where every kind of finding is an error, not a warning: advisories (including unmaintained, unsound and yanked crates anywhere in the graph), bans (duplicate versions, dev-dependencies included, and wildcard requirements), licences (dev-dependencies included) and sources (crates.io only, no git dependency). It fetches the advisory database, so it needs the network. |
  | `check-repo` | The tracked-file, licence and `xtask` dependency rules above. |
  | `lints` | `[workspace.lints]` keeps `unsafe_code = "forbid"`, `missing_docs = "deny"` and clippy `all` at deny; every package inherits it; every crate root carries the two attributes and sits in its own package folder; every `Cargo.toml` is a member of the workspace, and no member is a package git ignores. |
  | `lint-allows` | No `allow` or `expect` attribute names `missing_docs`, `unsafe_code`, `warnings` or a lint group. Allowing one specific other lint, with a reason, is fine. No attribute uses `clippy::msrv` (which makes clippy skip lints), `rustfmt::skip` or its legacy spelling `rustfmt_skip` (which leave code unformatted), whether outer, inner or inside `cfg_attr`, and no `allow` or `expect` names `clippy::deprecated_cfg_attr`, the lint that flags the legacy spelling. |
  | `cargo-config` | A committed `.cargo/config.toml` holds `[alias]` and nothing else, and the only alias is `xtask`: any other alias could replace a cargo command the gate runs. A `.cargo/config` or `.cargo/config.toml` that git ignores fails too, since cargo reads it anyway. Names are compared without regard to ASCII case, as the file systems of macOS and Windows compare them. |
  | `tool-config` | `clippy.toml` and `rustfmt.toml` exist at the root and hold no settings (comments only), and no other `clippy.toml`, `.clippy.toml`, `rustfmt.toml` or `.rustfmt.toml` exists anywhere in the repository. Both tools use the first such file they find in the code's folder or a folder above it; the empty root files stop that search at the root, so a file above the repository cannot change the lints or the formatting. The only toolchain file is `rust-toolchain.toml` at the root (no `rust-toolchain` anywhere), and it holds only `[toolchain]` with a `channel` that is an exact release (`1.100.1`, not `stable` or a custom toolchain), plus `components`, `targets` or `profile`: a `path` would make rustup run any program as cargo. A file of any of these names that git ignores fails too, since the tools read it anyway. Names are compared without regard to ASCII case. |
  | `file-size` | The 700-line limit. |
  | `vectors` | The committed test vectors are exactly what the committed generator writes; see below. |

- **The `vectors` step** never writes, deletes or renames anything in the repository.
  1. It checks that the repository root is the top of its git checkout and has a commit, and that `spec/evidence/vectors` and the folders above it are real folders, not symlinks.
  2. It copies the last commit's `spec/evidence/generator/` out of git into a fresh temporary folder outside the repository and runs that copy as `python3 -I -B <tmp>/spec/evidence/generator/gen.py <tmp>/vectors`, then `check_rfc8785.py` over the result, with no `PYTHON*` variable and in a second temporary folder. So an edit in the working tree, a stray module beside the scripts or `PYTHONPATH` cannot change what runs. If the generator folder in the working tree differs from the last commit (an edit, a staged change, an untracked file), the step fails first and says so: commit the change, then run it again.
  3. It hashes each generated file as git would store it unchanged (`git hash-object --no-filters`) and compares with the last commit (`git ls-tree HEAD`), the index (`git ls-files --stage`) and the working tree of `spec/evidence/vectors/`. The sets of files must be equal, the object ids and the bytes on disk the same, every entry a plain `100644` file, and there may be no untracked file that git does not ignore. Because the committed bytes are compared themselves, `assume-unchanged`, `skip-worktree`, a clean filter or stale stat data cannot hide a difference. Ignored files there, such as `.DS_Store`, are left alone, and the crate's tests read only the files `manifest.json` lists, so such a file changes no result. That every committed vector is in the manifest is checked here, in two parts: in the generator's own output (in the temporary folder, so the working tree plays no part), the files under `valid/` and `invalid/` must be exactly the ones the generated `manifest.json` lists, each once and in the folder its verdict names; and the committed files must be exactly what the generator writes.

  The temporary folder is removed whether the step passes or fails; only a process killed by a signal can leave it behind. The step cannot stop the committed generator from writing outside its output folder: a relative path lands in the temporary folder and a change under `spec/evidence/vectors/` is caught by the comparison, but a change elsewhere is not. To update the vectors, commit the generator change, run `python3 -B spec/evidence/generator/gen.py spec/evidence/vectors`, delete any file the step lists as not written by the generator, and commit the folder.

- The gate needs `cargo-nextest`, `cargo-deny`, `python3` and `git`. A missing tool fails its step; nothing is skipped.
- **The environment.** Every program the gate starts gets the gate's own environment minus the variables that could change its verdict (`xtask/src/env.rs`; names are compared without regard to case):
  - cargo and the Rust tools lose every variable of their families: names that start with `CARGO`, `RUSTC`, `RUSTDOC`, `RUSTFLAGS`, `RUSTFMT`, `CLIPPY`, `NEXTEST`, `__CARGO` or `__NEXTEST`. That covers, among others, `CARGO_ALIAS_*` (an alias can replace `cargo deny`), `CARGO_PROFILE_*` (which can switch off debug assertions), `CARGO_BUILD_TARGET`, `CARGO_BUILD_WARNINGS`, `CARGO_RESOLVER_LOCKFILE_PATH`, `CARGO_UNSTABLE_*`, every `RUSTFLAGS` form, the compiler wrappers, linkers and runners, `RUSTC_BOOTSTRAP`, `RUSTFMT`, `CLIPPY_CONF_DIR`, and nextest's `NEXTEST_RETRIES`, `NEXTEST_FLAKY_RESULT`, `NEXTEST_NO_TESTS` and `NEXTEST_PROFILE`. A variable a future cargo adds is removed by default. Only these are kept:

    | Kept | Why |
    | --- | --- |
    | `CARGO` | the cargo that started the gate; the gate and nextest start cargo through it |
    | `CARGO_HOME` | where cargo keeps the registry cache and installed tools such as cargo-deny |
    | `CARGO_TARGET_DIR` | where build output goes; it changes no result |
    | `CARGO_BUILD_JOBS` | how many compiler processes run at once, which a shared machine limits |
    | `CARGO_INCREMENTAL` | whether build output is reused between runs; CI switches it off |
    | `CARGO_TERM_*` | colour, progress and verbosity of cargo's output |
    | `CARGO_NET_*` | network retries, offline mode and git fetching; the lockfile and its checksums fix what is built |
    | `CARGO_HTTP_*` | proxy, timeouts and certificates for downloads; the lockfile's checksums fix what is built |
    | `NEXTEST_TEST_THREADS` | how many tests run at once, which a shared machine limits |
    | `NEXTEST_HIDE_PROGRESS_BAR`, `NEXTEST_SHOW_PROGRESS` | display only |
    | `NEXTEST_NO_INPUT_HANDLER` | stops nextest reading the keyboard, for runs without a terminal |

  - git loses every `GIT_*` variable, reads neither the system nor the global configuration, ignores replacement objects, and runs with the file system monitor and the untracked cache off. What is carried over is your global ignore file, so files you ignore everywhere are ignored here too, as `git status` does: the global `core.excludesFile` when it is set, otherwise git's default `$XDG_CONFIG_HOME/git/ignore` or `~/.config/git/ignore`. Ignoring hides only untracked files, and the checks that a hidden file could fool (`cargo-config`, `tool-config`, `lints`) look at ignored files too. The repository's own `.git/config` is still read: it is part of the checkout.
  - Python loses every `PYTHON*` variable and runs with `-I -B`.
  - The rest of the environment, such as `PATH`, `HOME`, `RUSTUP_*` and `RUST_TEST_THREADS`, is passed on. Cargo still sets its own variables for the compilers, build scripts and tests it starts.
- **Accepting a `deny` finding.** Never by changing a level away from "deny" or switching a check off. An advisory is accepted only as an entry `[advisories] ignore = [{ id = "RUSTSEC-…", reason = "…" }]`, and a duplicate version only as `[bans] skip = [{ crate = "name@version", reason = "…" }]`. Each entry has a reason that says why it is safe and when to look again (the release or date that should remove it), and arrives in a pull request of its own whose title names it, so the owner sees it. Remove the entry as soon as it is no longer needed; `unused-ignored-advisory = "deny"` fails the gate on an ignore that matches nothing.
- **What committed configuration can do.** The `cargo-config` step limits a committed cargo config to the `xtask` alias, and the `tool-config` step keeps clippy and rustfmt on their defaults. `deny.toml`, `.config/nextest.toml` and `.github/workflows/` are reviewed like code: loosening one is a change to the gate.
- **What is out of reach.** A cargo config outside the repository, such as `~/.cargo/config.toml` or one in `CARGO_HOME`, can still pass flags to a local run, and anything on `PATH` (a different `git`, `python3`, `cargo-nextest` or `cargo-deny`) or that changes how `cargo xtask` itself is built or started (a `CARGO_TARGET_<TRIPLE>_RUNNER` or `RUSTUP_TOOLCHAIN` set in your shell) is too. So a local pass is not proof: CI runs on a clean machine and is the authority.
- `cargo xtask` itself builds with `--locked`, so it fails when `Cargo.lock` is out of date. After adding or changing a dependency, run a plain `cargo check` first to refresh the lockfile, and commit it.
- CI (`.github/workflows/ci.yml`) runs on every pull request and on every push to `main`: the whole gate on x86-64 Linux, the tests and doctests again on arm64 Linux, and a build of the workspace and its tests on the MSRV. The job `CI OK` passes only when every other job passed. A new job must be added to the `needs` of `CI OK`. Actions are pinned by commit SHA, tools by version and runner images by release. The steps that run the gate pass only when its last line is the exact final line above for the steps they ran, under `set -euo pipefail`. That line shows the gate ran to the end, provided the pinned files chose the real cargo; it does not show who printed it: a program put in place of cargo could print it. So the first step after the checkout in every job that runs cargo (`gate`, `test-arm64`, `msrv`), before any toolchain install or cargo command, is a plain bash step that checks `rust-toolchain.toml` and `.cargo/config.toml` against SHA-256 digests written in the workflow, and fails if any other `rust-toolchain`, `rust-toolchain.toml`, `.cargo/config` or `.cargo/config.toml` exists in the checkout (in any case), in a folder above it, or as a cargo config in `CARGO_HOME`. A test checks that the digests match the files, so changing either file means changing the workflow in the same pull request. What this does not cover, and review alone protects: the workflow file and its pinned copy, the workspace `Cargo.toml` and `Cargo.lock` (new dependencies, `[patch]`, profiles), xtask's own source, and the build scripts, procedural macros and ordinary code of xtask's dependencies (the build scripts and macros run while `cargo xtask` is built, before the gate's first line). A test of `xtask` (`xtask/src/workflow.rs`) reads every workflow file and composite action and checks that:
  - `ci.yml`, all of it but its `name`, is exactly the copy pinned in `xtask/src/workflow/pinned.rs`: its events, permissions, concurrency, the workflow `env` with its values, and every job step by step. A change to what CI runs, or with which tool versions, changes that copy in the same pull request. The tool installs run with `fallback: none`, so a tool name the install action does not know fails instead of being built from crates.io;
  - `ci.yml` runs on exactly `pull_request` and `push` to `main`, and no workflow runs on `pull_request_target` or `workflow_run`;
  - every workflow has a top-level `permissions` with read scopes only, and so does every job that sets its own (exceptions would be listed, with reasons, in `xtask/src/workflow/rules.rs`; there are none);
  - no workflow or job sets `defaults`, and each `env` sets only these names, at this level:

    | Name | Level | Value in `ci.yml` (pinned) | Why |
    | --- | --- | --- | --- |
    | `CARGO_TERM_COLOR` | workflow | `always` | colour in the logs |
    | `CARGO_INCREMENTAL` | workflow | `"0"` | no incremental build output in CI, which keeps the cache small |
    | `NEXTEST_VERSION` | workflow | `"0.9.152"` | the cargo-nextest version the install step installs |
    | `CARGO_DENY_VERSION` | workflow | `"0.20.2"` | the cargo-deny version the install step installs |
    | `MSRV` | job (`msrv`) | `"1.98"` | the minimum supported Rust version the `msrv` job builds with |
    | `RUSTUP_TOOLCHAIN` | job (`msrv`) | `"1.98"` | makes every rustc and cargo of the `msrv` job the MSRV one |
    | `RESULTS` | step (`CI OK`) | `${{ join(needs.*.result, ' ') }}` | the results of the needed jobs, which the `CI OK` step reads |

  - exactly one job, in `ci.yml`, is named `CI OK`, and no job name is an expression;
  - no job or step sets `continue-on-error`;
  - every runner image is a plain release name without `latest` in any case;
  - `CI OK` runs with `if: always()` or `if: ${{ always() }}`, needs every other job and holds only its one step, which names its shell.
- Tests run under `cargo nextest`, configured in `.config/nextest.toml`: no retries, and a flaky, slow or leaking test fails. Nextest does not run doctests; those run with `cargo test --doc --workspace`.
- Tests that run `git` use the same git setup as the gate, but with no global ignore file at all, not even git's default one (`core.excludesFile` is set to the null device). So they cannot touch a real repository when run from a hook, and neither your git configuration nor your ignore files change their result.
