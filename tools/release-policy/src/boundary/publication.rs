use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{BoundaryError, PRODUCTS, push};
use crate::command_scan::{
    Invocation, REQUIRED_CI_POLICY_STEPS, scan, scan_shell, scan_yaml, substitutions,
    yaml_run_scripts,
};
use crate::error::{Error, Result};
use crate::json;

const INVENTORY: &str = "release/publication-command-inventory-v1.json";
const CI_WORKFLOW: &str = ".github/workflows/ci.yml";
/// **The workflows a release tag runs** (0.63.0 S): `release.yml` and each workflow it calls with `uses: ./.github/workflows/…`. A command substitution in one of their
/// steps is refused (see `command_scan::substitutions`); a test holds this list to what `release.yml` calls, so a workflow added to the release cannot stay out of it.
const RELEASE_WORKFLOWS: [&str; 5] = [
    ".github/workflows/release.yml",
    ".github/workflows/release-build.yml",
    ".github/workflows/ci-status-gate.yml",
    ".github/workflows/aur-build.yml",
    ".github/workflows/windows-install-from-release.yml",
];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    schema_version: String,
    packages: Vec<String>,
    procedures: Vec<Procedure>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Procedure {
    phase: String,
    argv: Vec<String>,
}

pub(super) fn check(root: &Path, errors: &mut Vec<BoundaryError>) -> Result<()> {
    let value = json::parse(&fs::read(root.join(INVENTORY))?)
        .map_err(|error| Error::new(format!("publication inventory JSON: {error}")))?;
    let inventory: Inventory = serde_json::from_value(value)?;
    for detail in verify(&inventory) {
        push(errors, "publication-allowlist", detail);
    }
    for detail in scan_procedure_files(root, &inventory)? {
        push(errors, "publication-allowlist", detail);
    }
    for detail in required_ci_policy_steps(root) {
        push(errors, "publication-allowlist", detail);
    }
    Ok(())
}

/// RFC 141 §2.4: every step in `REQUIRED_CI_POLICY_STEPS` must be a whole `run:` script in
/// `ci.yml`. The allowlist above accepts what a workflow runs; this is the other direction -- what
/// CI must run -- so removing a policy gate from the job is a finding naming that gate, not silence.
fn required_ci_policy_steps(root: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(root.join(CI_WORKFLOW)) else {
        return vec![format!("required-procedure-unreadable:{CI_WORKFLOW}")];
    };
    let scripts = match yaml_run_scripts(&text) {
        Ok(scripts) => scripts,
        Err(error) => return vec![format!("unparseable-procedure:{CI_WORKFLOW}:{error}")],
    };
    REQUIRED_CI_POLICY_STEPS
        .iter()
        .filter(|step| !scripts.iter().any(|script| script == *step))
        .map(|step| format!("required-procedure-missing:{CI_WORKFLOW}:{step}"))
        .collect()
}

fn scan_procedure_files(root: &Path, inventory: &Inventory) -> Result<Vec<String>> {
    let accepted: Vec<Vec<String>> = inventory
        .procedures
        .iter()
        .map(|procedure| procedure.argv.clone())
        .collect();
    let mut files = Vec::new();
    for directory in [".github", "scripts", "release"] {
        let path = root.join(directory);
        if path.is_dir() {
            collect_files(&path, &mut files)?;
        }
    }
    let mut errors = Vec::new();
    for path in files {
        if path.ends_with(INVENTORY) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let scan = match path.extension().and_then(|value| value.to_str()) {
            Some("sh") => scan_shell(&text),
            Some("yml" | "yaml") => scan_yaml(&text),
            _ => scan(&text),
        };
        if RELEASE_WORKFLOWS.contains(&relative(root, &path).as_str()) {
            errors.extend(substitution_findings(&relative(root, &path), &text));
        }
        if governed_procedure_file(&path) {
            errors.extend(
                scan.errors.iter().map(|error| {
                    format!("unparseable-procedure:{}:{error}", relative(root, &path))
                }),
            );
        }
        for invocation in scan.invocations {
            let Invocation::Publication { argv, .. } = invocation else {
                continue;
            };
            if !accepted.contains(&argv) {
                errors.push(format!(
                    "unregistered-procedure:{}:{}",
                    relative(root, &path),
                    argv.join(" ")
                ));
            }
        }
    }
    errors.sort();
    Ok(errors)
}

/// One finding per command substitution in a release workflow's steps: `command-substitution-in-release-step:<file>:<step>:<construct>`, the step by its `name:` (or its
/// first line when it has none). The steps are split by their list items, so a step's `run:` is read as the scan reads it.
fn substitution_findings(file: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut findings = Vec::new();
    let mut start = 0;
    while let Some(first) = lines.get(start) {
        // A step is a list item (`- name:`, `- uses:`, `- run:`) and runs to the next item at its indentation, or to a line less indented.
        let item = first.trim_start();
        if !(item.starts_with("- ") && !item.starts_with("- #")) {
            start += 1;
            continue;
        }
        let level = indent(first);
        let mut end = start + 1;
        while lines
            .get(end)
            .is_some_and(|line| line.trim().is_empty() || indent(line) > level)
        {
            end += 1;
        }
        let step = lines.get(start..end).unwrap_or_default();
        let block = step.join("\n");
        let name = step
            .iter()
            .find_map(|line| {
                line.trim_start()
                    .trim_start_matches("- ")
                    .strip_prefix("name:")
                    .map(|name| name.trim().trim_matches('"').to_owned())
            })
            .unwrap_or_else(|| item.trim_start_matches("- ").trim().to_owned());
        if let Ok(scripts) = yaml_run_scripts(&block) {
            for construct in scripts.iter().flat_map(|script| substitutions(script)) {
                findings.push(format!(
                    "command-substitution-in-release-step:{file}:{name}:{construct}"
                ));
            }
        }
        start = end;
    }
    findings
}

fn governed_procedure_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|value| value.to_str()),
        Some("sh" | "yml" | "yaml")
    )
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            collect_files(&entry.path(), files)?;
        } else {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn verify(inventory: &Inventory) -> Vec<String> {
    let expected: Vec<String> = PRODUCTS
        .iter()
        .map(|(package, _)| (*package).to_owned())
        .collect();
    let mut errors = Vec::new();
    if inventory.schema_version != "publication-command-inventory-v1" {
        errors.push("inventory-version".to_owned());
    }
    if inventory.packages != expected {
        errors.push("package-order".to_owned());
    }
    let expected_procedures: Vec<(String, Vec<String>)> = ["package", "publish"]
        .into_iter()
        .flat_map(|phase| {
            expected.iter().map(move |package| {
                (
                    phase.to_owned(),
                    vec![
                        "cargo".to_owned(),
                        phase.to_owned(),
                        "--locked".to_owned(),
                        "-p".to_owned(),
                        package.clone(),
                    ],
                )
            })
        })
        .collect();
    let actual: Vec<(String, Vec<String>)> = inventory
        .procedures
        .iter()
        .map(|procedure| (procedure.phase.clone(), procedure.argv.clone()))
        .collect();
    if actual != expected_procedures {
        errors.push("procedure-grammar-or-order".to_owned());
    }
    if inventory.procedures.iter().any(|procedure| {
        procedure
            .argv
            .iter()
            .any(|argument| argument == "--workspace")
            || procedure
                .argv
                .iter()
                .any(|argument| argument == "prikk-release-policy")
    }) {
        errors.push("forbidden-package-or-workspace".to_owned());
    }
    errors
}

#[cfg(test)]
#[path = "publication/tests.rs"]
mod tests;
