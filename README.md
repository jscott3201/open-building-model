# open-building-model

[![CI](https://github.com/jscott3201/open-building-model/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/jscott3201/open-building-model/actions/workflows/ci.yml)
![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue)
![Rust: 1.98 or later](https://img.shields.io/badge/rust-1.98%2B-orange)

Open formats and Rust crates for turning what a building's control network offers into a checked, content-addressed model of the building that fault detection rules can run against.

A building network gives you thousands of points with vendor names like `AHU3.SaTmp` and little else. To run analytics on them you need to know what each point is, which equipment it belongs to, and which inputs of which rule it feeds. open-building-model defines the data that passes between those steps, and provides reference implementations of the steps that can be open.

> **Status: early.** The evidence record format and its crate are complete and under review for a freeze. The site model snapshot, the validator, the mapper and rule binding are planned. See [Progress](#progress).

## How the pieces fit

```mermaid
flowchart TD
    net["Building network<br/>BACnet, Modbus"]
    scan["Scanner"]
    ev[/"Evidence records<br/>what each source offered"/]
    map["Mapper<br/>proposes what each point is"]
    review["Review<br/>a person accepts or corrects"]
    snap[/"Site model snapshot<br/>equipment, points, relationships"/]
    val["Validator"]
    bind["Rule binding"]
    rep[/"Binding report<br/>what bound, what did not, and why"/]
    eng["Rule engine"]
    rules["Rule library"]

    net --> scan --> ev --> map --> review --> snap
    snap --> val
    snap --> bind
    rules --> bind
    bind --> rep --> eng

    classDef outside stroke-dasharray: 5 4
    class net,scan,review,eng,rules outside
```

Solid boxes are defined or implemented here. Dashed boxes are other software: this repository defines what they read and write, not how they work.

1. **Evidence.** A scanner records one evidence record per point: where it came from, what its properties read as, and statistics of its sampled values. The record states only what the source offered. Nothing is guessed, and "not asked", "not offered", "failed" and "withheld" are kept apart because a mapper weighs them differently.
2. **Mapping.** A mapper reads evidence and proposes what each point is, in the terms of an ontology profile. A proposal becomes part of the model only when a reviewer accepts it.
3. **Snapshot.** The accepted model is written as a site model snapshot: one versioned document describing equipment, points and how they relate, identified by a digest of its bytes.
4. **Validation.** A validator checks a snapshot and reports problems in plain sentences.
5. **Binding.** Rule binding matches each rule's declared inputs to points in the snapshot and writes a binding report, so it is known before anything runs which rules can evaluate on which equipment, and why the others cannot.

## Design principles

- **Observations, not derivations.** A record or snapshot states facts and their source. Conclusions belong to the step that draws them, where they can be reviewed.
- **One accepted form.** Each format has a single canonical encoding ([RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) canonical JSON). Readers reject anything else, so a document's digest is a property of the document.
- **Specified, then implemented.** Every format has a written specification, numbered validation rules, and test vectors produced by a second implementation that shares no code with the Rust crate. Another language can implement a format from the text and prove it with the vectors.
- **Formats that can grow.** A reader accepts documents from a later minor version and passes on the fields it does not know, unchanged.
- **Field text is untrusted.** Names and descriptions from devices are bounded, checked, and carried as inert hex when they cannot be shown safely.
- **No ontology files in the repository.** Ontology assets are identified by SHA-256 and fetched on demand; none is committed here.
- **Safe Rust.** `#![forbid(unsafe_code)]` in every crate, and no input makes a parser panic.

## What it will provide

| Component | What it does | State |
| --- | --- | --- |
| Evidence record | The format for what a scanner found: [specification](spec/evidence/README.md), 189 [test vectors](spec/evidence/vectors), and the [`obm-evidence`](crates/obm-evidence) crate with a strict parser, validator and canonical writer | Available, pending freeze |
| Ontology profile | [`obm-profile`](crates/obm-profile): the pinned set of ontology assets the other crates are built against, each identified by SHA-256 | Available |
| Site model snapshot | The format for an accepted building model, with a compiler that writes it and a reader | Planned |
| Validator | Checks a snapshot against the profile and reports in plain sentences | Planned |
| Rule binding | Matches rule inputs to points in a snapshot and writes a binding report | Planned |
| Rules-based mapper | Proposes what points are from their evidence, with an interface for plugging in other mappers | Planned |

Each planned format will arrive the way the evidence record did: a specification with test vectors first, then the crate.

## Using the evidence record today

The crates are not published to crates.io yet. Depend on the repository at a commit:

```toml
[dependencies]
obm-evidence = { git = "https://github.com/jscott3201/open-building-model", rev = "<commit>" }
```

```rust
use obm_evidence::{Rule, parse};

let bytes = br#"{"first_seen":"2026-11-02T09:15:00.000Z","format":"obm-evidence/1.0","last_seen":"2026-11-02T09:15:00.000Z","point_id":"pt_01jd3x4q8v2n6m5r7t9w0y1z2a","source":{"device_instance":1201,"kind":"bacnet","mac":"0a","object_instance":3,"object_type":0}}"#;

// A record that parses is valid, and writes back to the same bytes.
let record = parse(bytes)?;
assert_eq!(record.to_canonical()?, bytes);
println!("{}", record.digest()?); // obm:evidence1:<sha-256>

// Anything else is rejected with the numbered rule it breaks.
let spaced = br#"{"first_seen": "2026-11-02T09:15:00.000Z"}"#;
assert_eq!(parse(spaced).unwrap_err().rule(), Some(Rule::Whitespace));
```

### Implementing a format in another language

You do not need the Rust crate. The [evidence record specification](spec/evidence/README.md) is self-contained, and [`spec/evidence/vectors/manifest.json`](spec/evidence/vectors/manifest.json) lists every vector with its digest, or with the rule an invalid one breaks. An implementation conforms when it reads each valid vector and writes back the same bytes, and rejects each invalid one. The vectors are written by a Python generator in [`spec/evidence/generator/`](spec/evidence/generator) that needs only the standard library.

## Progress

- **Evidence record, format 1.0:** specified, implemented and reviewed. It is settled and waiting to be frozen; after the freeze only additive changes are made within major version 1.
- **Ontology profile 0.1.0:** pins three files of the Brick 1.5.0 release.
- **Next:** the site model snapshot specification and its vectors, then the validator.

Open work is tracked in [issues](https://github.com/jscott3201/open-building-model/issues).

## Related projects

- [open-control-engine](https://github.com/jscott3201/open-control-engine): a deterministic Rust engine that runs control and fault detection logic.
- [open-control-library](https://github.com/jscott3201/open-control-library): engine-verified fault detection rules, the kind of rule that binding connects to a building.
- [rusty-bacnet](https://github.com/jscott3201/rusty-bacnet) and [rusty-modbus](https://github.com/jscott3201/rusty-modbus): protocol stacks a scanner can be built on.

## Development

The toolchain is pinned in `rust-toolchain.toml`. One command runs every check, and CI runs the same command:

```sh
cargo xtask gate
```

It runs, in order: `cargo fmt --check`, clippy with warnings denied, the tests under [cargo-nextest](https://nexte.st), the doctests, [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), and the repository's own checks. Those are: what git may track (`check-repo`), the lint and tool configuration (`lints`, `lint-allows`, `cargo-config`, `tool-config`), a 700-line limit on source files (`file-size`), and `vectors`, which runs the committed generator into a temporary folder outside the repository and fails unless the commit, the index and the working tree of `spec/evidence/vectors/` hold exactly what it writes; it changes nothing in the repository. It needs `cargo-nextest`, `cargo-deny`, `python3` and `git`, the `deny` step needs the network, and it stops at the first step that fails.

`cargo xtask` builds with `--locked`: after adding a dependency, run a plain `cargo check` first to refresh `Cargo.lock`.

```sh
cargo xtask gate --keep-going   # run every step, then list what failed
cargo xtask check clippy        # run one step alone
cargo xtask list                # print the steps
cargo xtask fetch-profile       # download and verify the ontology assets
```

`cargo xtask check-repo` fails if git tracks an ontology or standards file (for example any `*.ttl`, or an archive that could hold one), or if a crate manifest lacks the licence expression. How the ontology assets are fetched, cached and verified is described in the [`obm-profile` README](crates/obm-profile/README.md).

CI runs on every pull request and on every push to `main`. It runs the whole gate on x86-64 Linux, runs the tests and doctests again on arm64 Linux (the evidence record's canonical bytes must not depend on the architecture), and builds the workspace and its tests on the minimum supported Rust version. A final job, `CI OK`, passes only when all of those passed.

## Contributing

Issues and pull requests are welcome. The rules for contributors, and for coding agents, are in [`AGENTS.md`](AGENTS.md): what may be committed, the code conventions, and what the gate enforces. Two matter before you start:

- Never commit an ontology or standards file, or text copied from one.
- A change to a format changes its specification, its generator, its vectors and its crate together, in one pull request.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 licence, shall be dual licensed as above, without any additional terms or conditions.
