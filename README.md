# open-building-model

[![CI](https://github.com/jscott3201/open-building-model/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/jscott3201/open-building-model/actions/workflows/ci.yml)
![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue)

Open formats and Rust crates for turning what a building's control network offers into a checked model of the building, identified by a digest of its bytes, that fault detection rules can run against.

It is for people building analytics, fault detection or integrations on building-automation data.

A building network gives you thousands of points (a point is one sensor reading or command on a device) with vendor names like `AHU3.SaTmp` and little else. To run analytics on them you need to know what each point is, which equipment it belongs to, and which inputs of which rule it feeds. open-building-model defines the data that passes between those steps, and provides reference implementations of the steps that can be open.

> **Status: early.** The evidence record format and its crate are complete and waiting to be frozen. The site model snapshot, the validator, the mapper and rule binding are planned. See [Progress](#progress).

## How the pieces are meant to fit

```mermaid
flowchart TD
    net["<b>Building network</b><br/>BACnet, Modbus"]
    scan["<b>Scanner</b>"]
    ev[/"<b>Evidence records</b><br/>what each source offered"/]
    map["<b>Mapper</b><br/>proposes what each point is"]
    review["<b>Review</b><br/>a person accepts or corrects"]
    snap[/"<b>Site model snapshot</b><br/>equipment, points, relationships"/]
    val["<b>Validator</b>"]
    bind["<b>Rule binding</b>"]
    rep[/"<b>Binding report</b><br/>what bound, what did not, and why"/]
    run["<b>Software that runs the rules</b>"]
    rules["<b>Rule library</b>"]

    net --> scan --> ev --> map --> review --> snap
    snap --> val
    snap --> bind
    rules --> bind
    bind --> rep --> run

    classDef outside stroke-dasharray: 5 4
    class net,scan,review,run,rules outside
```

Slanted boxes are documents; the other boxes are parties and steps. Solid boxes are defined or implemented in this repository; dashed boxes are outside it. The evidence record format (step 1) exists today; this repository does not include a scanner. Steps 2 to 5 are planned and are described as intended.

1. **Evidence.** A scanner reads devices over BACnet and Modbus, two widely used building-automation protocols, and records one evidence record per point: where it came from, what its properties read as, and statistics of its sampled values. The record states only what the source offered. Nothing is guessed, and "not asked", "not offered", "failed" and "withheld" are kept apart because a mapper weighs them differently.
2. **Mapping.** A mapper will read evidence and propose what each point is, in the terms of an ontology profile: a pinned version of an ontology such as [Brick](https://brickschema.org), an open vocabulary for equipment and points. A proposal is meant to become part of the model only when a reviewer accepts it.
3. **Snapshot.** The accepted model will be written as a site model snapshot: one versioned document describing equipment, points and how they relate, identified by a digest of its bytes.
4. **Validation.** A validator will check a snapshot and report problems in plain sentences.
5. **Binding.** Rule binding will match each rule's declared inputs to points in the snapshot and write a binding report, so that it is known before anything runs which rules can evaluate on which equipment, and why the others cannot.

## Design principles

- **Observations, not derivations.** A record or snapshot states facts and their source. Conclusions belong to the step that draws them, where they can be reviewed.
- **One accepted form.** Each format has a single canonical encoding, a strict subset of [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) canonical JSON. Readers reject anything else, so a document's digest is a property of the document.
- **Specified, then implemented.** Every format has a written specification, numbered validation rules, and test vectors produced by a second implementation that shares no code with the Rust crate. Another language can implement a format from the text and prove it with the vectors.
- **Formats that can grow.** A reader accepts documents from a later minor version and passes on the fields it does not know, unchanged.
- **Field text is untrusted.** Names and descriptions from devices are bounded, checked, and carried as inert hex when they cannot be shown safely.
- **No ontology files in the repository.** Ontology assets are identified by SHA-256 and fetched on demand; none is committed here.
- **Safe Rust.** `#![forbid(unsafe_code)]` in every crate, and the parser is tested against mutated inputs so that none makes it panic.

## What it will provide

| Component | What it does | State |
| --- | --- | --- |
| Evidence record | The format for what a scanner found: [specification](spec/evidence/README.md), [test vectors](spec/evidence/vectors), and the [`obm-evidence`](crates/obm-evidence) crate with a strict parser, validator and canonical writer | Available, pending freeze |
| Ontology profile | [`obm-profile`](crates/obm-profile): the pin for the ontology assets that the mapper, validator and binding crates will be built against, each asset identified by SHA-256 | Available |
| Site model snapshot | The format for an accepted building model, with a writer and a reader | Planned |
| Validator | Checks a snapshot against the profile and reports in plain sentences | Planned |
| Rule binding | Matches rule inputs to points in a snapshot and writes a binding report | Planned |
| Rules-based mapper | Proposes what points are from their evidence, with an interface for plugging in other mappers | Planned |

The intent is for each planned format to arrive the way the evidence record did: a specification with test vectors first, then the crate.

## Using the evidence record today

The crates are not published to crates.io yet, and their APIs may change while they are at version 0. Depend on the repository at a commit:

```toml
[dependencies]
obm-evidence = { git = "https://github.com/jscott3201/open-building-model", rev = "<commit>" }
```

```rust
use obm_evidence::{Error, Rule, parse};

fn main() -> Result<(), Error> {
    let bytes = br#"{"first_seen":"2026-11-02T09:15:00.000Z","format":"obm-evidence/1.0","last_seen":"2026-11-02T09:15:00.000Z","point_id":"pt_01jd3x4q8v2n6m5r7t9w0y1z2a","source":{"device_instance":1201,"kind":"bacnet","mac":"0a","object_instance":3,"object_type":0}}"#;

    // A record that parses is valid, and writes back to the same bytes.
    let record = parse(bytes)?;
    assert_eq!(record.to_canonical()?, bytes);
    println!("{}", record.digest()?); // obm:evidence1:<sha-256>

    // Anything else is rejected with the numbered rule it breaks.
    let spaced = br#"{"first_seen": "2026-11-02T09:15:00.000Z"}"#;
    assert_eq!(parse(spaced).unwrap_err().rule(), Some(Rule::Whitespace));
    Ok(())
}
```

### Implementing a format in another language

You do not need the Rust crate. The [evidence record specification](spec/evidence/README.md) is self-contained, and [`spec/evidence/vectors/manifest.json`](spec/evidence/vectors/manifest.json) lists every vector with its digest, or with the rule an invalid one breaks. An implementation conforms when it reads each valid vector, writes back the same bytes and computes the digest the manifest gives, and rejects each invalid one. A record may be at most 245760 bytes, and the vectors include one of exactly that size and one a byte longer. [Section 17 of the specification](spec/evidence/README.md#17-test-vectors) has the details. The vectors are written by a Python generator in [`spec/evidence/generator/`](spec/evidence/generator) that needs only the standard library.

## Progress

- **Evidence record, format 1.0:** specified, implemented and reviewed. It is settled and waiting to be frozen; after the freeze only additive changes are made within major version 1.
- **Ontology profile 0.1.0:** pins three files of the Brick 1.5.0 release.
- **Intended next:** the site model snapshot specification and its vectors, then the validator.

Open work is tracked in [issues](https://github.com/jscott3201/open-building-model/issues), which is also the place for questions and ideas.

## Related projects

- [open-control-engine](https://github.com/jscott3201/open-control-engine): a deterministic Rust engine that runs building control sequences written in CDL.
- [open-control-library](https://github.com/jscott3201/open-control-library): engine-verified fault detection rules, the kind of rule that binding connects to a building.
- [rusty-bacnet](https://github.com/jscott3201/rusty-bacnet) and [rusty-modbus](https://github.com/jscott3201/rusty-modbus): protocol stacks a scanner can be built on.

## Development

The toolchain is pinned in `rust-toolchain.toml`. One command runs every check, and CI runs the same command:

```sh
cargo xtask gate
```

It needs `cargo-nextest`, `cargo-deny`, `python3` and `git`, and its `deny` step needs the network. `cargo xtask` builds with `--locked`: after adding a dependency, run a plain `cargo check` first to refresh `Cargo.lock`.

```sh
cargo xtask gate --keep-going   # run every step, then list what failed
cargo xtask check clippy        # run one step alone
cargo xtask list                # print the steps
cargo xtask fetch-profile       # download and verify the ontology assets
```

What each step enforces, and how CI is set up, is in [`AGENTS.md`](AGENTS.md). How the ontology assets are fetched, cached and verified is in the [`obm-profile` README](crates/obm-profile/README.md).

## Contributing

Issues and pull requests are welcome. The rules for contributors, and for coding agents, are in [`AGENTS.md`](AGENTS.md): what may be committed, the code conventions, and what the gate enforces. One matters before you start: never commit an ontology or standards file, or text copied from one.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 licence, shall be dual licensed as above, without any additional terms or conditions.
