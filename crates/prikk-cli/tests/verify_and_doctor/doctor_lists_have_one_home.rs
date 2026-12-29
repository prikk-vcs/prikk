//! The two lists of the `doctor` section of `docs/src/reference/commands/repair.md` each have one home, and a test compares each with the program:
//!
//! * **the files `doctor --repair-tails` covers**: the labels between `<!-- doctor-tail-files:begin -->` and `<!-- doctor-tail-files:end -->`, one per
//!   bullet in code font, against the labels `doctor --repair-tails --plan-only` prints in a repository of the newest format (it prints one row for every
//!   file it covers, whether or not the file has a tail);
//! * **the repairs `doctor` can make**: the flags in the first column of the table between `<!-- doctor-repairs:begin -->` and
//!   `<!-- doctor-repairs:end -->`, against the flags of `prikk doctor --help` that are not only modifiers ([`MODIFIERS`]).
//!
//! Every other page says *every file `prikk doctor --repair-tails --plan-only` lists*, and links.
//! **Perturb:** remove one bullet or one row from the page, or add one: the failure names the label or the flag.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::Path;

use crate::support;

/// The flags of `doctor` that change how a repair runs and are not a repair.
const MODIFIERS: &[&str] = &[
    "--format",
    "--plan-only",
    "--ref",
    "--not-current-branch",
    "--force",
    "--recovery-list",
];

fn page() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root")
        .join("docs/src/reference/commands/repair.md");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The lines between two marker comments.
fn between<'a>(page: &'a str, name: &str) -> Vec<&'a str> {
    let begin = format!("<!-- {name}:begin -->");
    let end = format!("<!-- {name}:end -->");
    let lines: Vec<&str> = page.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim() == begin)
        .unwrap_or_else(|| panic!("repair.md has no `{begin}`"));
    let stop = lines
        .iter()
        .position(|line| line.trim() == end)
        .unwrap_or_else(|| panic!("repair.md has no `{end}`"));
    assert!(start < stop, "{begin} comes after {end}");
    lines[start + 1..stop].to_vec()
}

/// The first code span of a line.
fn first_code(line: &str) -> Option<String> {
    let mut parts = line.split('`');
    parts.next()?;
    parts.next().map(str::to_owned)
}

#[test]
fn the_files_repair_tails_covers_are_the_files_on_the_page() {
    let repo = support::unique_repo("doctor-lists-tails");
    support::init(&repo);
    let upgraded = support::prikk(&repo)
        .args(["format", "upgrade", "--to", "12"])
        .output()
        .unwrap();
    assert!(upgraded.status.success(), "{upgraded:?}");
    let output = support::prikk(&repo)
        .args(["doctor", "--repair-tails", "--plan-only"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let program: BTreeSet<String> = text
        .lines()
        .filter(|line| !line.starts_with("doctor repository:") && !line.starts_with("plan only"))
        .filter_map(|line| line.split_once(": ").map(|(label, _)| label.to_owned()))
        .collect();
    assert!(
        program.len() >= 14,
        "the plan listed only {program:?}\n{text}"
    );
    let documented: BTreeSet<String> = between(&page(), "doctor-tail-files")
        .into_iter()
        .filter(|line| line.trim_start().starts_with("- "))
        .filter_map(first_code)
        .collect();
    let missing_on_page: Vec<&String> = program.difference(&documented).collect();
    let unknown_to_program: Vec<&String> = documented.difference(&program).collect();
    assert!(
        missing_on_page.is_empty() && unknown_to_program.is_empty(),
        "files `doctor --repair-tails` lists and the page does not: {missing_on_page:?}; files the page lists and the program does not: {unknown_to_program:?}"
    );
}

#[test]
fn the_repairs_doctor_can_make_are_the_repairs_on_the_page() {
    let repo = support::unique_repo("doctor-lists-repairs");
    let help = support::prikk(&repo)
        .args(["doctor", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success(), "{help:?}");
    let help = String::from_utf8_lossy(&help.stdout).into_owned();
    let mut program = BTreeSet::new();
    for line in help
        .lines()
        .filter(|line| line.starts_with("  prikk doctor"))
    {
        let synopsis = line.trim_start().split("  ").next().unwrap_or("");
        let separated = synopsis.replace(['[', ']', '|', '(', ')'], " ");
        for token in separated.split_whitespace() {
            let name = token.split('=').next().unwrap_or(token);
            if name.starts_with("--")
                && name
                    .chars()
                    .all(|c| c == '-' || c.is_ascii_lowercase() || c.is_ascii_digit())
                && !MODIFIERS.contains(&name)
            {
                program.insert(name.to_owned());
            }
        }
    }
    assert!(
        program.len() >= 10,
        "parsed only {program:?} from `doctor --help`"
    );
    let documented: BTreeSet<String> = between(&page(), "doctor-repairs")
        .into_iter()
        .filter(|line| line.starts_with("| `"))
        .filter_map(first_code)
        .filter_map(|cell| cell.split_whitespace().next().map(str::to_owned))
        .collect();
    let missing_on_page: Vec<&String> = program.difference(&documented).collect();
    let unknown_to_program: Vec<&String> = documented.difference(&program).collect();
    assert!(
        missing_on_page.is_empty() && unknown_to_program.is_empty(),
        "repairs in `doctor --help` and not in the table: {missing_on_page:?}; rows of the table that `doctor --help` does not have: {unknown_to_program:?}"
    );
}
