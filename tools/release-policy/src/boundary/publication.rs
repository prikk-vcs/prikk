use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{BoundaryError, PRODUCTS, push};
use crate::command_scan::{
    Invocation, REQUIRED_CI_POLICY_STEPS, scan, scan_shell, scan_yaml, substitutions,
    yaml_run_scripts, yaml_run_scripts_at,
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
            errors.extend(release_step_findings(&relative(root, &path), &text));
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

/// **What the release-step check reads, and what it does not** (0.63.0 S, S1, S2). It reads the commands a step *runs*: every `run:` script the whole-file parse returns (the
/// parse the allowlist reads, so a step is checked whether or not anything finds it by its shape), and refuses a command substitution in one
/// (`command-substitution-in-release-step:<file>:<step>:<construct>`) and a `shell:` key anywhere (`shell-key-in-release-workflow:<file>:<step or job>`: the scan reads a `run:`
/// as the runner's default shell, so another shell is a language it does not read, and a custom `shell:` is itself a command line it never sees). **It does not read what a
/// step leaves for a later one:** a file one step writes and a later step runs (`echo '…' > wrap.sh`, then `env: RUSTC_WRAPPER: ./wrap.sh` on a pinned `cargo build`), or a
/// variable in `env:` (`BASH_ENV`), is not seen. The step's name serves the sentence only: a script whose step cannot be named is still a finding, named by its line.
fn release_step_findings(file: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut findings = Vec::new();
    if let Ok(scripts) = yaml_run_scripts_at(text) {
        for (at, script) in scripts {
            for construct in substitutions(&script) {
                findings.push(format!(
                    "command-substitution-in-release-step:{file}:{}:{construct}",
                    step_name(&lines, at)
                ));
            }
        }
    }
    for (at, line) in lines.iter().enumerate() {
        if has_shell_key(line) {
            findings.push(format!(
                "shell-key-in-release-workflow:{file}:{}",
                step_or_job(&lines, at)
            ));
        }
    }
    findings
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// A line that begins a list item: `-` followed by a space, a tab or the end of the line (not `---`).
fn begins_item(line: &str) -> bool {
    let rest = line.trim_start();
    rest.strip_prefix('-')
        .is_some_and(|after| after.chars().next().is_none_or(char::is_whitespace))
}

/// The line of the list item (the step) that holds line `at`: `at` itself when it begins one, else the nearest enclosing one.
fn enclosing_item(lines: &[&str], at: usize) -> Option<usize> {
    if lines.get(at).is_some_and(|line| begins_item(line)) {
        return Some(at);
    }
    let mut need = lines.get(at).map_or(0, |line| indentation(line));
    for index in (0..at).rev() {
        let line = lines.get(index)?;
        if line.trim().is_empty() || line.trim_start().starts_with('#') || indentation(line) >= need
        {
            continue;
        }
        if begins_item(line) {
            return Some(index);
        }
        need = indentation(line);
    }
    None
}

/// The `name:` a line gives its step, past a leading `-`, tabs and a flow mapping's `{`.
fn name_in(line: &str) -> Option<String> {
    let rest = line
        .trim_start_matches(|c: char| c == '-' || c == '{' || c.is_whitespace())
        .strip_prefix("name:")?;
    Some(
        rest.split(',')
            .next()
            .unwrap_or(rest)
            .trim()
            .trim_matches(['"', '\'', '}'])
            .trim()
            .to_owned(),
    )
}

/// The step holding line `at`, by its `name:`, or `<the step at line N>` when it has none or no step is found.
fn step_name(lines: &[&str], at: usize) -> String {
    let Some(start) = enclosing_item(lines, at) else {
        return format!("<the step at line {}>", at + 1);
    };
    let level = lines.get(start).map_or(0, |line| indentation(line));
    let named = lines
        .iter()
        .enumerate()
        .skip(start)
        .take_while(|(index, line)| {
            *index == start || line.trim().is_empty() || indentation(line) > level
        })
        .find_map(|(_, line)| name_in(line).filter(|name| !name.is_empty()));
    named.unwrap_or_else(|| format!("<the step at line {}>", start + 1))
}

/// A `shell:` key on this line: a block key, or a key inside a flow mapping. Quoted keys count; a comment line does not.
fn has_shell_key(line: &str) -> bool {
    let rest = line.trim_start();
    if rest.starts_with('#') {
        return false;
    }
    let key = |text: &str| {
        let text = text.trim_start().trim_start_matches(['\'', '"']);
        text.strip_prefix("shell")
            .is_some_and(|after| after.trim_start_matches(['\'', '"']).starts_with(':'))
    };
    let block = rest.trim_start_matches(['-', ' ', '\t']);
    key(block) || (rest.contains('{') && rest.split([',', '{']).any(key))
}

/// The step holding line `at` by name, or the job (the key at two spaces under `jobs:`), or the workflow.
fn step_or_job(lines: &[&str], at: usize) -> String {
    if enclosing_item(lines, at).is_some() {
        return step_name(lines, at);
    }
    let keyed = |level: usize, index: usize| {
        let line = lines.get(index)?;
        (indentation(line) == level
            && line.trim_end().ends_with(':')
            && !line.trim().starts_with('#'))
        .then(|| line.trim().trim_end_matches(':').to_owned())
    };
    let top = (0..at).rev().find_map(|index| keyed(0, index));
    let job = (0..at).rev().find_map(|index| keyed(2, index));
    match (top.as_deref(), job) {
        (Some("jobs"), Some(job)) => format!("<job {job}, line {}>", at + 1),
        _ => format!("<the workflow, line {}>", at + 1),
    }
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
