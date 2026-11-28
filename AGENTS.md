# Rules for agents and contributors

`CLAUDE.md` is a symlink to this file.

## This repository is public

Everything committed here, and everything written in its issues and pull requests, is public. Put nothing private in it: no links to private documents or tools, no private plan or work-tracker identifiers, no names of private repositories, no customer or company planning detail. Explain decisions in plain words.

## Licence

- The code is licensed `MIT OR Apache-2.0`. The texts are `LICENSE-MIT` and `LICENSE-APACHE`.
- Every crate manifest says `license = "MIT OR Apache-2.0"` literally, not through workspace inheritance.
- Dependencies must be permissively licensed. No copyleft. `deny.toml` holds the allowed list; run `cargo deny check licenses` after adding or updating a dependency. Keep dependencies few.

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
- Toolchain and MSRV policy: `rust-toolchain.toml` pins the latest stable release, and `rust-version` in the workspace manifest is that release minus two (toolchain `1.100.1`, `rust-version = "1.98"`). The toolchain is bumped in a pull request of its own, with nothing else in it. The MSRV is tested once CI exists; until then it is a stated intent, not a tested fact.
- Every crate starts with `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]`. No `unsafe`, anywhere.
- Lints come from `[workspace.lints]`; clippy warnings are errors.
- Library crates are named `obm-<name>` and live in `crates/`. `xtask` holds repository tasks and is not published.
- Keep every file under 700 lines.

## Work

- One work item per pull request. Do not add crates or features a work item does not need.
- Before opening a pull request, all of these pass:

  ```sh
  cargo fmt --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo nextest run --workspace
  cargo test --doc --workspace
  cargo deny check
  cargo xtask check-repo
  ```

- Tests run under `cargo nextest`, configured in `.config/nextest.toml`: no retries, and a flaky, slow or leaking test fails. Nextest does not run doctests; those run with `cargo test --doc --workspace`.
- Tests that run `git` remove every `GIT_*` variable and ignore the global configuration, so that they cannot touch a real repository when run from a hook.
