# open-building-model

Open Rust crates for building site models: the evidence record, the site model snapshot, rule binding and a rules-based mapper.

Status: starting.

| Crate | What it is |
| --- | --- |
| [`obm-evidence`](crates/obm-evidence) | The evidence record: types, a strict parser and validator, and the canonical serializer. |
| [`obm-profile`](crates/obm-profile) | The ontology profile pin: for each asset its name, source URL and SHA-256, and a pure function that verifies bytes against a pin. |

## The evidence record

An evidence record describes one object found on a building network, such as a BACnet object or a Modbus register, exactly as the source offered it and with nothing guessed. It is the only input to mapping. The format is specified in [`spec/evidence/README.md`](spec/evidence/README.md): every field, its limits, a canonical JSON encoding that two implementations write byte for byte, numbered validation rules, and how the format may change once it is frozen. Test vectors are in [`spec/evidence/vectors/`](spec/evidence/vectors).

## The profile

The crates are built against a profile: a named, versioned set of ontology assets. The current profile is `obm-profile` version `0.1.0`.

Ontology files are not part of this repository and are never committed to it. Each asset is identified by the SHA-256 of its bytes, not by an upstream version name. The pin in [`crates/obm-profile/src/pin.rs`](crates/obm-profile/src/pin.rs) is the single source: for each asset it records the file name, the exact URL the bytes came from and the SHA-256.

The profile pins three files of the official Brick 1.5.0 release: `Brick.ttl`, `Brick+imports.ttl` and `Brick+extensions.ttl`. Their hashes were computed on 2026-11-28 from the files downloaded from `https://github.com/BrickSchema/Brick/releases/download/v1.5.0/`.

### Fetching the profile

```sh
cargo xtask fetch-profile
```

This downloads each asset into `.obm-cache/` at the workspace root and verifies it against its pin. The folder is tracked only through an empty marker file; its contents are git-ignored. A download that does not match is not written, and the command exits non-zero.

Set `OBM_PROFILE_CACHE` to use a different cache folder. A relative value is resolved against the root of this repository, not against the current directory.

### What is checked, and when

Building never touches the network. The build script of `obm-profile` checks the assets that are present in the cache and fails the build if one does not match its pin. That check has limits:

- It covers one folder: `OBM_PROFILE_CACHE` if set, otherwise `.obm-cache/` in this repository.
- An asset that has not been fetched is not checked, and is not an error.
- It runs when the cache folder or the pin changes, not on every build, and never at run time.
- It can only watch a folder that exists when it runs. `.obm-cache/` is tracked in this repository, empty apart from a marker file, so it always exists and assets fetched after a build are noticed by the next build. One limit remains: if `OBM_PROFILE_CACHE` names a folder that does not exist yet, assets fetched there after a build are not checked at build time until the build script next runs (after a change to the pin or to `OBM_PROFILE_CACHE`, or after `cargo clean -p obm-profile`). Create the folder before the first build to avoid this. The fetch itself verifies what it downloads.

So it is not a guarantee about the bytes a program reads. Code that loads an asset must call `obm_profile::verify` on the exact bytes it is about to use.

### Using `obm-profile` from another workspace

When `obm-profile` is a git dependency of another workspace, the default cache folder is inside cargo's checkout of this repository, not in the consumer's workspace, and `cargo xtask fetch-profile` exists only in this repository. A consumer fetches the assets itself from the URLs in the pin, or fetches them here and points `OBM_PROFILE_CACHE` (an absolute path) at the result, and in every case calls `verify` on the bytes it uses.

## Development

The toolchain is pinned in `rust-toolchain.toml`. One command runs every check:

```sh
cargo xtask gate
```

It runs, in order: `cargo fmt --check`, clippy with warnings denied, the tests under [cargo-nextest](https://nexte.st), the doctests, [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), and the repository's own checks. Those are: what git may track (`check-repo`), the lint and tool configuration (`lints`, `lint-allows`, `cargo-config`, `tool-config`), a 700-line limit on source files (`file-size`), and `vectors`, which runs the committed generator into a temporary folder outside the repository and fails unless the commit, the index and the working tree of `spec/evidence/vectors/` hold exactly what it writes; it changes nothing in the repository. It needs `cargo-nextest`, `cargo-deny`, `python3` and `git`, the `deny` step needs the network, and it stops at the first step that fails.

`cargo xtask` builds with `--locked`: after adding a dependency, run a plain `cargo check` first to refresh `Cargo.lock`.

```sh
cargo xtask gate --keep-going   # run every step, then list what failed
cargo xtask check clippy        # run one step alone
cargo xtask list                # print the steps
```

`cargo xtask check-repo` fails if git tracks an ontology or standards file (for example any `*.ttl`, or an archive that could hold one), or if a crate manifest lacks the licence expression.

CI runs on every pull request and on every push to `main`. It runs the whole gate on x86-64 Linux, runs the tests and doctests again on arm64 Linux (the evidence record's canonical bytes must not depend on the architecture), and builds the workspace and its tests on the minimum supported Rust version. A final job, `CI OK`, passes only when all of those passed.

The rules for contributors and agents are in [`AGENTS.md`](AGENTS.md).

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 licence, shall be dual licensed as above, without any additional terms or conditions.
