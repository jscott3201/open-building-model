//! Tests of the CI workflow file: the job `CI OK` is the one check required
//! on `main`, so it must wait for every other job. A job left out of its
//! `needs` could fail without blocking a merge.

use std::collections::BTreeSet;

use yaml_rust2::{Yaml, YamlLoader};

/// The workflow file, from the repository root.
const WORKFLOW: &str = ".github/workflows/ci.yml";

/// The display name of the fan-in job.
const FAN_IN: &str = "CI OK";

/// The conditions the fan-in job may run under, after trimming.
const ALWAYS: &[&str] = &["always()", "${{ always() }}"];

/// What is wrong with the fan-in job of the workflow in `text`.
fn fan_in_problems(text: &str) -> Result<Vec<String>, String> {
    let documents = YamlLoader::load_from_str(text)
        .map_err(|error| format!("the workflow cannot be parsed: {error}"))?;
    let jobs = documents
        .first()
        .and_then(|document| document["jobs"].as_hash())
        .ok_or("the workflow has no `jobs` table")?;
    let mut fan_in = None;
    let mut others = BTreeSet::new();
    for (key, job) in jobs {
        let key = key.as_str().ok_or("a job key is not a string")?;
        if job["name"].as_str() == Some(FAN_IN) {
            if fan_in.replace(job).is_some() {
                return Err(format!("more than one job is named `{FAN_IN}`"));
            }
        } else {
            others.insert(key);
        }
    }
    let fan_in = fan_in.ok_or(format!("no job is named `{FAN_IN}`"))?;
    let needs: BTreeSet<&str> = match &fan_in["needs"] {
        Yaml::String(one) => BTreeSet::from([one.as_str()]),
        Yaml::Array(many) => many.iter().filter_map(Yaml::as_str).collect(),
        _ => BTreeSet::new(),
    };
    let mut problems = Vec::new();
    for job in others.difference(&needs) {
        problems.push(format!(
            "job `{job}` is not in the `needs` of `{FAN_IN}`, so its failure would not block a \
             merge"
        ));
    }
    for name in needs.difference(&others) {
        problems.push(format!("`{FAN_IN}` needs `{name}`, which is not a job"));
    }
    // Without it, a failed job skips the fan-in job, and a skipped required
    // check does not block a merge.
    // Exactly that: any other condition, such as `always() && ..`, can skip
    // it on some events.
    if !fan_in["if"]
        .as_str()
        .is_some_and(|condition| ALWAYS.contains(&condition.trim()))
    {
        problems.push(format!(
            "`{FAN_IN}` must run with `if: ${{{{ always() }}}}`"
        ));
    }
    Ok(problems)
}

/// What the runner images of the workflow in `text` get wrong: every job
/// names its image by release, never `-latest`, so the image changes only in
/// a reviewed change. A matrix or an expression would hide the name, so
/// `runs-on` must be a plain string.
fn runner_problems(text: &str) -> Result<Vec<String>, String> {
    let documents = YamlLoader::load_from_str(text)
        .map_err(|error| format!("the workflow cannot be parsed: {error}"))?;
    let jobs = documents
        .first()
        .and_then(|document| document["jobs"].as_hash())
        .ok_or("the workflow has no `jobs` table")?;
    let mut problems = Vec::new();
    for (key, job) in jobs {
        let key = key.as_str().ok_or("a job key is not a string")?;
        match job["runs-on"].as_str() {
            Some(image) if image.contains("latest") => problems.push(format!(
                "job `{key}` runs on `{image}`; name the image by release instead"
            )),
            Some(image) if image.contains("${{") => problems.push(format!(
                "job `{key}` names its runner with an expression; name the image by release"
            )),
            Some(_) => {}
            None => problems.push(format!(
                "job `{key}` has no plain `runs-on` image name; name the image by release"
            )),
        }
    }
    Ok(problems)
}

const NONE: [&str; 0] = [];

/// A workflow with jobs `a`, `b` and a fan-in job with the given body.
fn workflow(fan_in: &str) -> String {
    format!(
        "name: CI\non:\n  pull_request:\njobs:\n  a:\n    runs-on: x\n  b:\n    name: bee\n    \
         runs-on: x\n  done:\n    name: CI OK\n{fan_in}    runs-on: x\n"
    )
}

#[test]
fn the_workflow_of_this_repository_waits_for_every_job() {
    let path = crate::tree::fixture::workspace_root().join(WORKFLOW);
    let text = std::fs::read_to_string(path).expect("read the workflow");
    assert_eq!(fan_in_problems(&text).unwrap(), NONE);
    assert_eq!(runner_problems(&text).unwrap(), NONE);
}

#[test]
fn a_fan_in_job_that_needs_every_other_job_passes() {
    let text = workflow("    if: ${{ always() }}\n    needs: [a, b]\n");
    assert_eq!(fan_in_problems(&text).unwrap(), NONE);
    let text = workflow("    if: always()\n    needs:\n      - b\n      - a\n");
    assert_eq!(fan_in_problems(&text).unwrap(), NONE);
}

#[test]
fn a_job_left_out_of_needs_fails() {
    let text = workflow("    if: ${{ always() }}\n    needs: [a]\n");
    assert_eq!(
        fan_in_problems(&text).unwrap(),
        ["job `b` is not in the `needs` of `CI OK`, so its failure would not block a merge"]
    );
    let text = workflow("    if: ${{ always() }}\n    needs: b\n");
    assert_eq!(
        fan_in_problems(&text).unwrap(),
        ["job `a` is not in the `needs` of `CI OK`, so its failure would not block a merge"]
    );
    let text = workflow("    if: ${{ always() }}\n");
    assert_eq!(fan_in_problems(&text).unwrap().len(), 2);
}

#[test]
fn a_fan_in_job_that_can_be_skipped_or_names_no_job_fails() {
    let text = workflow("    needs: [a, b, c]\n");
    assert_eq!(
        fan_in_problems(&text).unwrap(),
        [
            "`CI OK` needs `c`, which is not a job",
            "`CI OK` must run with `if: ${{ always() }}`"
        ]
    );
}

#[test]
fn a_workflow_without_the_fan_in_job_is_an_error() {
    let text = "jobs:\n  a:\n    runs-on: x\n";
    assert_eq!(
        fan_in_problems(text).unwrap_err(),
        "no job is named `CI OK`"
    );
    assert_eq!(
        fan_in_problems("name: CI\n").unwrap_err(),
        "the workflow has no `jobs` table"
    );
    assert!(
        fan_in_problems("jobs: [\n")
            .unwrap_err()
            .starts_with("the workflow cannot be parsed:")
    );
}

#[test]
fn a_fan_in_condition_other_than_always_fails() {
    const MUST: &str = "`CI OK` must run with `if: ${{ always() }}`";
    for condition in [
        "always() && github.event_name == 'push'",
        "${{ always() && github.event_name == 'push' }}",
        "${{ always() }} && false",
        "!always()",
        "success() || always()",
        "${{ failure() }}",
        "''",
    ] {
        let text = workflow(&format!("    if: {condition}\n    needs: [a, b]\n"));
        assert_eq!(fan_in_problems(&text).unwrap(), [MUST], "{condition}");
    }
    // A condition that is not a string at all.
    let text = workflow("    if: true\n    needs: [a, b]\n");
    assert_eq!(fan_in_problems(&text).unwrap(), [MUST]);
    // Surrounding blanks, as a block scalar leaves them, are fine.
    let text = workflow("    if: |\n      ${{ always() }}\n    needs: [a, b]\n");
    assert_eq!(fan_in_problems(&text).unwrap(), NONE);
}

#[test]
fn runner_images_named_by_release_pass() {
    let text = "jobs:\n  a:\n    runs-on: ubuntu-24.04\n  b:\n    runs-on: ubuntu-24.04-arm\n";
    assert_eq!(runner_problems(text).unwrap(), NONE);
}

#[test]
fn a_latest_or_hidden_runner_image_fails() {
    let text = "jobs:\n  a:\n    runs-on: ubuntu-latest\n  b:\n    runs-on: macos-latest-xlarge\n  \
                c:\n    runs-on: ${{ matrix.os }}\n  d:\n    runs-on: [self-hosted, linux]\n  \
                e:\n    steps: []\n";
    assert_eq!(
        runner_problems(text).unwrap(),
        [
            "job `a` runs on `ubuntu-latest`; name the image by release instead",
            "job `b` runs on `macos-latest-xlarge`; name the image by release instead",
            "job `c` names its runner with an expression; name the image by release",
            "job `d` has no plain `runs-on` image name; name the image by release",
            "job `e` has no plain `runs-on` image name; name the image by release",
        ]
    );
}
