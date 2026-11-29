# obm-profile

The ontology profile pin for [open-building-model](../../README.md): for each asset its name, source URL and SHA-256, and a pure function that verifies bytes against a pin.

## The profile

A profile is a named, versioned set of ontology assets. The mapper, validator and binding crates planned for this repository will be built against it; no crate depends on it yet. The current profile is `obm-profile` version `0.1.0`.

Ontology files are not part of this repository and are never committed to it. Each asset is identified by the SHA-256 of its bytes, not by an upstream version name. The pin in [`src/pin.rs`](src/pin.rs) is the single source: for each asset it records the file name, the exact URL the bytes came from and the SHA-256.

The profile pins three files of the official Brick 1.5.0 release: `Brick.ttl`, `Brick+imports.ttl` and `Brick+extensions.ttl`. Their hashes were computed on 2026-11-28 from the files downloaded from `https://github.com/BrickSchema/Brick/releases/download/v1.5.0/`.

## Fetching the profile

```sh
cargo xtask fetch-profile
```

This downloads each asset into `.obm-cache/` at the workspace root and verifies it against its pin. The folder is tracked only through an empty marker file; its contents are git-ignored. A download that does not match is not written, and the command exits non-zero.

Set `OBM_PROFILE_CACHE` to use a different cache folder. A relative value is resolved against the root of this repository, not against the current directory.

## What is checked, and when

Building never touches the network. The build script of `obm-profile` checks the assets that are present in the cache and fails the build if one does not match its pin. That check has limits:

- It covers one folder: `OBM_PROFILE_CACHE` if set, otherwise `.obm-cache/` in this repository.
- An asset that has not been fetched is not checked, and is not an error.
- It runs when the cache folder or the pin changes, not on every build, and never at run time.
- It can only watch a folder that exists when it runs. `.obm-cache/` is tracked in this repository, empty apart from a marker file, so it always exists and assets fetched after a build are noticed by the next build. One limit remains: if `OBM_PROFILE_CACHE` names a folder that does not exist yet, assets fetched there after a build are not checked at build time until the build script next runs (after a change to the pin or to `OBM_PROFILE_CACHE`, or after `cargo clean -p obm-profile`). Create the folder before the first build to avoid this. The fetch itself verifies what it downloads.

So it is not a guarantee about the bytes a program reads. Code that loads an asset must call `obm_profile::verify` on the exact bytes it is about to use.

## Using `obm-profile` from another workspace

When `obm-profile` is a git dependency of another workspace, the default cache folder is inside cargo's checkout of this repository, not in the consumer's workspace, and `cargo xtask fetch-profile` exists only in this repository. A consumer fetches the assets itself from the URLs in the pin, or fetches them here and points `OBM_PROFILE_CACHE` (an absolute path) at the result, and in every case calls `verify` on the bytes it uses.

## Licence

`MIT OR Apache-2.0`, as the rest of the repository.
