//! Fixture tests of the check that the generated vectors agree with the
//! generated `manifest.json`.

use super::tests::{PASSES, repository, step};

/// A generator that writes `files` (under the output folder) and then the
/// manifest `manifest`.
fn generator(files: &[&str], manifest: &str) -> String {
    let mut text =
        String::from("import os, sys\nout = sys.argv[1]\nos.makedirs(out, exist_ok=True)\n");
    for file in files {
        text.push_str(&format!(
            "os.makedirs(os.path.dirname(os.path.join(out, {file:?})), exist_ok=True)\n\
             open(os.path.join(out, {file:?}), 'w').write('{{}}')\n"
        ));
    }
    text.push_str(&format!(
        "open(os.path.join(out, 'manifest.json'), 'w').write({manifest:?})\n"
    ));
    text
}

/// The error for these problems.
fn mismatch(problems: &[&str]) -> String {
    let mut text = format!(
        "the generated vectors do not match the generated `manifest.json` ({} path(s)):",
        problems.len()
    );
    for problem in problems {
        text.push_str(&format!("\n  {problem}"));
    }
    text.push_str(
        "\nthe crate's tests read only what the manifest lists; fix the generator so that it \
         writes each vector together with its manifest entry. Nothing in the repository was \
         changed",
    );
    text
}

const LISTS_A: &str = r#"{"vectors": [{"file": "valid/a.json", "valid": true}]}"#;

#[test]
fn a_manifest_that_lists_every_vector_passes_this_check() {
    let generator = generator(&["valid/a.json"], LISTS_A);
    let fixture = repository(&generator, PASSES, "{}");
    // The comparison with the repository fails next; this check does not.
    let error = step(&fixture).unwrap_err();
    assert!(!error.contains("manifest.json` ("), "{error}");
}

#[test]
fn a_vector_written_after_the_manifest_without_an_entry_fails() {
    // The reviewer's case: the generator writes `valid/unlisted.json` too.
    let generator = generator(&["valid/a.json", "valid/unlisted.json"], LISTS_A);
    let fixture = repository(&generator, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        mismatch(&["valid/unlisted.json: is written but not listed in `manifest.json`"])
    );
}

#[test]
fn a_listed_vector_that_is_not_written_fails() {
    let manifest = r#"{"vectors": [{"file": "valid/a.json", "valid": true}, {"file": "invalid/01-x.json", "valid": false}]}"#;
    let fixture = repository(&generator(&["valid/a.json"], manifest), PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        mismatch(&["invalid/01-x.json: is listed but the generator did not write it"])
    );
}

#[test]
fn a_vector_in_the_wrong_folder_fails() {
    let manifest = r#"{"vectors": [{"file": "invalid/a.json", "valid": true}, {"file": "valid/deep/b.json", "valid": true}]}"#;
    let generator = generator(&["invalid/a.json", "valid/deep/b.json"], manifest);
    let fixture = repository(&generator, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        mismatch(&[
            "invalid/a.json: is listed as valid but is not directly in `valid/`",
            "valid/deep/b.json: is listed as valid but is not directly in `valid/`",
        ])
    );
}

#[test]
fn a_duplicate_or_incomplete_entry_fails() {
    let manifest = r#"{"vectors": [{"file": "valid/a.json", "valid": true}, {"file": "valid/a.json", "valid": true}, {"file": "valid/b.json"}]}"#;
    let fixture = repository(&generator(&["valid/a.json"], manifest), PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        mismatch(&[
            "manifest.json entry 3: has no `file` name or no `valid` verdict",
            "valid/a.json: is listed more than once",
        ])
    );
}

#[test]
fn a_missing_or_broken_manifest_fails() {
    let no_manifest = "import os, sys\nout = sys.argv[1]\nos.makedirs(out)\n\
                       open(os.path.join(out, 'a.json'), 'w').write('{}')\n";
    let fixture = repository(no_manifest, PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the generator wrote no `manifest.json`"
    );
    let fixture = repository(&generator(&[], "{\"vectors\": 3}"), PASSES, "{}");
    assert_eq!(
        step(&fixture).unwrap_err(),
        "the generated `manifest.json` has no `vectors` list"
    );
}
