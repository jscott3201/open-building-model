//! Tests of the CI workflow file: the job `CI OK` is the one check required
//! on `main`, so it must wait for every other job. A job left out of its
//! `needs` could fail without blocking a merge.

use std::collections::BTreeSet;

use yaml_rust2::{Yaml, YamlLoader};

/// The workflow file, from the repository root.
const WORKFLOW: &str = ".github/workflows/ci.yml";

/// The display name of the fan-in job.
const FAN_IN: &str = "CI OK";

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
    if !fan_in["if"]
        .as_str()
        .is_some_and(|condition| condition.contains("always()"))
    {
        problems.push(format!(
            "`{FAN_IN}` must run with `if: ${{{{ always() }}}}`"
        ));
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
