//! The generated vectors agree with the generated `manifest.json`.
//!
//! The crate's tests read only the files the manifest lists, so a vector
//! the generator writes without listing it would be committed and never
//! tested. This check runs on the generator's own output in the temporary
//! folder, before anything is compared with the repository, so files in
//! the working tree (an ignored `.DS_Store`, say) play no part.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::{VECTORS, list};

/// The two folders of vectors, each named after the verdict of its files.
const FOLDERS: &[(&str, bool)] = &[("valid/", true), ("invalid/", false)];

/// Fails unless the files under `valid/` and `invalid/` in `generated` are
/// exactly the ones its `manifest.json` lists, each listed once and in the
/// folder its verdict names.
pub fn check(generated: &BTreeMap<String, (Vec<u8>, PathBuf)>) -> Result<(), String> {
    let prefix = format!("{VECTORS}/");
    let (bytes, _) = generated
        .get(&format!("{prefix}manifest.json"))
        .ok_or("the generator wrote no `manifest.json`")?;
    let manifest: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("the generated `manifest.json` is not JSON: {error}"))?;
    let entries = manifest["vectors"]
        .as_array()
        .ok_or("the generated `manifest.json` has no `vectors` list")?;
    let mut problems: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut note = |path: &str, reason: &str| {
        problems
            .entry(path.to_owned())
            .or_default()
            .push(reason.to_owned());
    };
    let mut listed = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        let (Some(file), Some(valid)) = (entry["file"].as_str(), entry["valid"].as_bool()) else {
            note(
                &format!("manifest.json entry {}", index + 1),
                "has no `file` name or no `valid` verdict",
            );
            continue;
        };
        let in_its_folder = FOLDERS.iter().any(|(folder, verdict)| {
            *verdict == valid
                && file
                    .strip_prefix(folder)
                    .is_some_and(|name| !name.is_empty() && !name.contains('/'))
        });
        if !in_its_folder {
            note(
                file,
                if valid {
                    "is listed as valid but is not directly in `valid/`"
                } else {
                    "is listed as invalid but is not directly in `invalid/`"
                },
            );
        }
        if !listed.insert(file.to_owned()) {
            note(file, "is listed more than once");
        }
        if !generated.contains_key(&format!("{prefix}{file}")) {
            note(file, "is listed but the generator did not write it");
        }
    }
    for path in generated.keys() {
        let Some(file) = path.strip_prefix(&prefix) else {
            continue;
        };
        let in_a_folder = FOLDERS.iter().any(|(folder, _)| file.starts_with(folder));
        if in_a_folder && !listed.contains(file) {
            note(file, "is written but not listed in `manifest.json`");
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    let mut text = format!(
        "the generated vectors do not match the generated `manifest.json` ({} path(s)):",
        problems.len()
    );
    list(&mut text, &problems);
    text.push_str(
        "\nthe crate's tests read only what the manifest lists; fix the generator so that it \
         writes each vector together with its manifest entry. Nothing in the repository was \
         changed",
    );
    Err(text)
}
