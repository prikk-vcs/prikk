#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::Path;

use super::{check, rows};

const INDEX: &str = "# Prikk RFCs\n\n## Proposed\n\n| ID | Title | Status |\n|---|---|---|\n| 177 | [A](./proposed/177-a.md) | Proposed; see [B](./done/100-b.md) |\n\n## Accepted\n\n| ID | Title | Status |\n|---|---|---|\n| 175 | [C](./accepted/175-c.md) | Accepted |\n\n## Done\n\n| ID | Title | Status |\n|---|---|---|\n| 100 | [B](./done/100-b.md) | Done |\n\n## Archive\n\n| ID | Title | Status |\n|---|---|---|\n| 101 | [D](./archive/101-d.md) | Closed |\n";

fn tree(index: &str, files: &[&str]) -> tempfile::TempDir {
    let temporary = tempfile::tempdir().unwrap();
    for folder in ["proposed", "accepted", "done", "archive"] {
        std::fs::create_dir_all(temporary.path().join("rfcs").join(folder)).unwrap();
    }
    for file in files {
        std::fs::write(temporary.path().join("rfcs").join(file), "# stub\n").unwrap();
    }
    std::fs::write(temporary.path().join("rfcs/README.md"), index).unwrap();
    temporary
}

fn details(root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    check(root, &mut errors);
    errors.into_iter().map(|error| error.detail).collect()
}

const FILES: [&str; 4] = [
    "proposed/177-a.md",
    "accepted/175-c.md",
    "done/100-b.md",
    "archive/101-d.md",
];

#[test]
fn real_tree_passes_unchanged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root");
    assert_eq!(details(root), Vec::<String>::new());
}

#[test]
fn a_complete_index_passes_and_a_status_cell_link_is_not_a_row() {
    let temporary = tree(INDEX, &FILES);
    assert_eq!(details(temporary.path()), Vec::<String>::new());
    // `./done/100-b.md` in the status cell of the first row is not a second row for it.
    assert_eq!(rows(INDEX).len(), 4);
}

#[test]
fn a_file_with_no_row_fails_naming_it() {
    let mut files = FILES.to_vec();
    files.push("done/101-e.md");
    let temporary = tree(INDEX, &files);
    assert_eq!(
        details(temporary.path()),
        ["rfcs/done/101-e.md has no row in rfcs/README.md"]
    );
}

#[test]
fn a_finished_rfc_under_proposed_fails_in_both_ways() {
    let moved = INDEX
        .replace("| 100 | [B](./done/100-b.md) | Done |\n", "")
        .replace(
            "| 177 | [A]",
            "| 100 | [B](./done/100-b.md) | Done |\n| 177 | [A]",
        );
    let temporary = tree(&moved, &FILES);
    assert_eq!(
        details(temporary.path()),
        ["rfcs/done/100-b.md has its row under the heading of rfcs/proposed, not of rfcs/done"]
    );
}

#[test]
fn two_rows_for_one_file_fail() {
    let twice = INDEX.replace(
        "| 101 | [D](./archive/101-d.md) | Closed |\n",
        "| 101 | [D](./archive/101-d.md) | Closed |\n| 101 | [D](./archive/101-d.md) | Closed again |\n",
    );
    let temporary = tree(&twice, &FILES);
    assert_eq!(
        details(temporary.path()),
        ["rfcs/archive/101-d.md has 2 rows in rfcs/README.md"]
    );
}

#[test]
fn a_row_for_a_file_that_does_not_exist_fails() {
    let temporary = tree(INDEX, &FILES[..3]);
    assert_eq!(
        details(temporary.path()),
        ["rfcs/README.md: a row links to rfcs/archive/101-d.md, which does not exist"]
    );
}

#[test]
fn an_index_with_no_table_fails_rather_than_passing_vacuously() {
    let temporary = tree("# Prikk RFCs\n\nNothing here.\n", &FILES);
    let found = details(temporary.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("the gate parsed nothing"), "{found:?}");
}
