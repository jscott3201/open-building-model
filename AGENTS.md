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

  It runs these steps in order and stops at the first that fails; `--keep-going` runs them all, and `cargo xtask check <step>` runs one alone.

  | Step | What it runs or checks |
  | --- | --- |
  | `fmt` | `cargo fmt --all --check` |
  | `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
  | `nextest` | `cargo nextest run --workspace --locked --profile <profile> --no-tests fail` (`--profile` on the gate picks it; the default is `default`) |
  | `doctest` | `cargo test --doc --workspace --locked` |
  | `deny` | `cargo deny --locked check`. It fetches the advisory database, so it needs the network. |
  | `check-repo` | The tracked-file, licence and `xtask` dependency rules above. |
  | `lints` | `[workspace.lints]` keeps `unsafe_code = "forbid"`, `missing_docs = "deny"` and clippy `all` at deny; every package inherits it; every crate root carries the two attributes and sits in its own package folder; every `Cargo.toml` is a member of the workspace. |
  | `lint-allows` | No `allow` or `expect` attribute names `missing_docs`, `unsafe_code`, `warnings` or a lint group. Allowing one specific other lint, with a reason, is fine. |
  | `cargo-config` | A committed `.cargo/config.toml` holds `[alias]` and nothing else, and the only alias is `xtask`: any other alias could replace a cargo command the gate runs. |
  | `file-size` | The 700-line limit. |
  | `vectors` | Runs `python3 -B spec/evidence/generator/gen.py <dir>` into a fresh temporary folder outside the repository, runs `check_rfc8785.py` over that folder, and compares it with `spec/evidence/vectors/`. It fails when the files git tracks there and the files the generator wrote are not the same set, when a tracked file is not a plain `100644` file or its bytes differ from the generated ones, when anything there is not committed (staged or not) or is an untracked file git does not ignore, and when the folder or one above it is a symlink. Ignored files there, such as `.DS_Store`, are left alone. The step never writes, deletes or renames anything in the repository, and it removes the temporary folder whether it passes or fails (only a process killed by a signal can leave it behind). It cannot stop a generator that writes outside its output folder: Python runs in a temporary folder, so relative paths land there, and a change under `spec/evidence/vectors/` is caught by the comparison, but a change elsewhere is not. To update the vectors, run `python3 -B spec/evidence/generator/gen.py spec/evidence/vectors`, delete any file the step lists as not written by the generator, and commit the folder. |

- The gate needs `cargo-nextest`, `cargo-deny` and `python3`. A missing tool fails its step; nothing is skipped.
- The gate cannot be loosened by the environment variables it knows or by committed configuration. It removes these from the environment of every cargo command it runs (the list is `REMOVED_ENV`, `REMOVED_PREFIXES` and `REMOVED_CARGO_ENDINGS` in `xtask/src/steps.rs`): `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUSTC`, `RUSTDOC`, `RUSTFMT`, the compiler wrapper variables and their `CARGO_*` forms; any `CARGO_*` variable ending in `_RUNNER` or `_LINKER`; every `CARGO_ALIAS_*` (an alias can replace `cargo deny` or `cargo nextest`), `CARGO_PROFILE_*` (which can switch off debug assertions and overflow checks), `CARGO_UNSTABLE_*` and `__CARGO_*`; `RUSTC_BOOTSTRAP`, `CLIPPY_CONF_DIR`, `CARGO_BUILD_TARGET`, `CARGO_BUILD_WARNINGS` and `CARGO_RESOLVER_LOCKFILE_PATH`; and the nextest overrides. Names are matched without regard to case. The `cargo-config` step limits what a committed cargo config can do. A cargo config outside the repository, such as one in your home folder, is out of its reach, and so is anything that changes how `cargo xtask` itself is built or started (a `CARGO_TARGET_<TRIPLE>_RUNNER` set in your shell replaces the tool before it runs). So a local pass is not proof: CI runs on a clean machine and is the authority.
- `cargo xtask` itself builds with `--locked`, so it fails when `Cargo.lock` is out of date. After adding or changing a dependency, run a plain `cargo check` first to refresh the lockfile, and commit it.
- CI (`.github/workflows/ci.yml`) runs on every pull request and on every push to `main`: the whole gate on x86-64 Linux, the tests and doctests again on arm64 Linux, and a build of the workspace and its tests on the MSRV. The job `CI OK` passes only when every other job passed. A new job must be added to the `needs` of `CI OK`. Actions are pinned by commit SHA, tools by version and runner images by release (never `-latest`); a test of `xtask` checks the runner images and that `CI OK` runs with exactly `if: ${{ always() }}`.
- Tests run under `cargo nextest`, configured in `.config/nextest.toml`: no retries, and a flaky, slow or leaking test fails. Nextest does not run doctests; those run with `cargo test --doc --workspace`.
- Tests that run `git` remove every `GIT_*` variable and ignore the global configuration, so that they cannot touch a real repository when run from a hook.
