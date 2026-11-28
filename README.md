# open-building-model

Open Rust crates for building site models: the evidence record, the site model snapshot, rule binding and a rules-based mapper.

Status: starting. The workspace holds one crate so far.

| Crate | What it is |
| --- | --- |
| [`obm-profile`](crates/obm-profile) | The ontology profile pin: for each asset its name, source URL and SHA-256, and a pure function that verifies bytes against a pin. |

## The profile

The crates are built against a profile: a named, versioned set of ontology assets. The current profile is `obm-profile` version `0.1.0`.

Ontology files are not part of this repository and are never committed to it. Each asset is identified by the SHA-256 of its bytes, not by an upstream version name. The pin lives in [`crates/obm-profile/src/pin.rs`](crates/obm-profile/src/pin.rs).

| Asset | SHA-256 |
| --- | --- |
| `Brick.ttl` | `f665c93e5426a66257a8f34173ceb87a4674b9b15286e0390a5a61cfb905f8a9` |
| `Brick+imports.ttl` | `e906efcf337d51adf33307eae7456c31f54d58b450c6b15529eec83743eddf08` |
| `Brick+extensions.ttl` | `4d3eaee871e79f94c23563790648eb5b398152767dc97feb688ca0778e971a11` |

These hashes were computed on 2026-11-28 from the files of the official Brick 1.5.0 release, downloaded from `https://github.com/BrickSchema/Brick/releases/download/v1.5.0/`. The exact URL of each file is in the pin.

### Fetching the profile

```sh
cargo xtask fetch-profile
```

This downloads each asset into `.obm-cache/` at the workspace root (git-ignored) and verifies it against its pin. A download that does not match is not written, and the command exits non-zero. Set `OBM_PROFILE_CACHE` to use a different cache folder.

Building never touches the network. The build script of `obm-profile` checks the assets that are present in the cache and fails the build if one does not match its pin. Assets that have not been fetched are not an error at build time.

## Development

The toolchain is pinned in `rust-toolchain.toml`.

```sh
cargo build --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo xtask check-repo
```

`cargo xtask check-repo` fails if git tracks an ontology or standards file (for example any `*.ttl`), or if a crate manifest lacks the licence expression. The rules for contributors and agents are in [`AGENTS.md`](AGENTS.md).

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 licence, shall be dual licensed as above, without any additional terms or conditions.
