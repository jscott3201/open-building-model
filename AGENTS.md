# Rules for agents and contributors

`CLAUDE.md` is a symlink to this file.

## This repository is public

Everything committed here, and everything written in its issues and pull requests, is public. Put nothing private in it: no links to private documents or tools, no private plan or work-tracker identifiers, no names of private repositories, no customer or company planning detail. Explain decisions in plain words.

## Licence

- The code is licensed `MIT OR Apache-2.0`. The texts are `LICENSE-MIT` and `LICENSE-APACHE`.
- Every crate manifest says `license = "MIT OR Apache-2.0"` literally, not through workspace inheritance.
- Dependencies must be permissively licensed. No copyleft. `deny.toml` holds the allowed list; run `cargo deny check licenses` after adding or updating a dependency. Keep dependencies few.

## No ontology or standards files in git

- Never commit an ontology or standards file: no Brick file, no ASHRAE 223 file, no RDF serialisation (`.ttl`, `.rdf`, `.owl`, `.nt`, `.nq`, `.n3`, `.trig`, `.jsonld`), no standards PDF. This holds for tests and fixtures too.
- Do not copy text from those files into code, tests or documentation, and do not write their namespaces into code or tests.
- `cargo xtask check-repo` fails if git tracks such a file. The same check runs as a test.

## Assets by SHA-256 only

- Ontology assets belong to the profile. The pin in `crates/obm-profile/src/pin.rs` records, for each asset, its file name, the exact URL it was downloaded from and the SHA-256 of its bytes. An asset is identified by that hash, never by an upstream version name.
- `cargo xtask fetch-profile` downloads the assets into `.obm-cache/` (git-ignored) and verifies each one. It exits non-zero on any mismatch.
- The build script of `obm-profile` never touches the network. It fails the build when an asset in the cache does not match its pin.
- To change a pin: download the asset from its official source into a folder outside the repository, compute the SHA-256 yourself, update the pin and the profile version, and say in the pull request where the bytes came from and when.

## Code

- Rust edition 2024. The toolchain is pinned in `rust-toolchain.toml`; `rust-version` is set in the workspace manifest.
- Every crate starts with `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]`. No `unsafe`, anywhere.
- Lints come from `[workspace.lints]`; clippy warnings are errors.
- Library crates are named `obm-<name>` and live in `crates/`. `xtask` holds repository tasks and is not published.
- Keep every file under 700 lines.

## Work

- One work item per pull request. Do not add crates or features a work item does not need.
- Before opening a pull request, all of these pass:

  ```sh
  cargo fmt --check
  cargo build --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  cargo nextest run --workspace
  cargo xtask check-repo
  ```
