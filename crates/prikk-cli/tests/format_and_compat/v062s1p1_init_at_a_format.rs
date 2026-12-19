//! 0.62.0 Series 1 part 1, through the compiled binary: **`prikk init [path] [--repository-format 8|9|10] [--format json]`** and **`prikk format show [path] [--format json]`**.
//!
//! * `init` makes format 10 without the flag, and the asked format (8, 9 or 10) with it; **any other value is a usage error (exit 2) that names the three it takes**; the flag is
//!   `--repository-format` because `--format` on every command with a JSON form means `--format json`.
//! * **An existing repository keeps its format.** The same flag is the no-op `init` over a repository always was; a different one is refused (exit 1, `refusal-v1`
//!   `repository-format-mismatch`), naming the repository's format and what to type, **and `.prikk` is byte for byte unchanged, a missing empty container included**.
//! * `format show` prints the repository's format and **writes nothing**; it refuses what every reader refuses (a lost or damaged marker, a number this prikk does not read,
//!   no repository) with the same `refusal-v1` ids; `setup` still makes the current format, 10.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
use std::process::Output;

use crate::support;
use crate::support::json::parse;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn marker(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".prikk/FORMAT")).unwrap()
}

fn show_json(repo: &Path) -> (i64, i64) {
    let shown = run(repo, &["format", "show", "--format", "json"]);
    assert_eq!(shown.status.code(), Some(0), "{}", text(&shown));
    let doc = parse(&String::from_utf8_lossy(&shown.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "format-show-v1");
    (number_of(doc.get("format")), number_of(doc.get("current")))
}

fn number_of(value: &crate::support::json::Value) -> i64 {
    match value {
        crate::support::json::Value::Number(text) => text.parse().unwrap(),
        other => panic!("not a number: {other:?}"),
    }
}

fn refusal_id(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "{}", text(output));
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1");
    doc.get("refusal").as_str().to_string()
}

/// **Each format, and `format show` says it.**
#[test]
fn init_makes_the_asked_format_and_format_show_reads_it() {
    for (args, number) in [
        (vec!["init"], 10),
        (vec!["init", "--repository-format", "10"], 10),
        (vec!["init", "--repository-format", "9"], 9),
        (vec!["init", "--repository-format", "8"], 8),
    ] {
        let repo = support::unique_repo("v062s1p1-made");
        let made = run(&repo, &args);
        support::ok(&made, "init");
        assert!(
            text(&made).contains("initialized Prikk repository at"),
            "{}",
            text(&made)
        );
        assert_eq!(
            marker(&repo),
            format!("{number}\n").into_bytes(),
            "{args:?}"
        );
        assert_eq!(show_json(&repo), (number, 10), "{args:?}");
        let plain = run(&repo, &["format", "show"]);
        support::ok(&plain, "format show");
        assert_eq!(
            String::from_utf8_lossy(&plain.stdout),
            format!("repository format: {number}\n")
        );
        // The path form, from another directory.
        let elsewhere = support::unique_repo("v062s1p1-elsewhere");
        let shown = run(&elsewhere, &["format", "show", repo.to_str().unwrap()]);
        assert_eq!(
            String::from_utf8_lossy(&shown.stdout),
            format!("repository format: {number}\n")
        );
    }
    // The flag may follow the path.
    let repo = support::unique_repo("v062s1p1-flag-after-path");
    let elsewhere = support::unique_repo("v062s1p1-flag-after-path-cwd");
    support::ok(
        &run(
            &elsewhere,
            &["init", repo.to_str().unwrap(), "--repository-format", "8"],
        ),
        "init path --repository-format 8",
    );
    assert_eq!(marker(&repo), b"8\n");
    // `--format json`: the document, and no text line.
    let repo = support::unique_repo("v062s1p1-json");
    let made = run(
        &repo,
        &["init", "--repository-format", "8", "--format", "json"],
    );
    support::ok(&made, "init json");
    let doc = parse(&String::from_utf8_lossy(&made.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "init-v1");
    assert_eq!(number_of(doc.get("format")), 8);
    assert!(!text(&made).contains("initialized Prikk repository"));
}

/// **`setup` still makes the current format** (ruling 8): a person's first repository wants it.
#[test]
fn setup_makes_format_10() {
    let repo = support::unique_repo("v062s1p1-setup");
    let seed = support::seed_file(&support::hex(&support::MAINTAINER_SEED));
    let made = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &seed)
        .env("PRIKK_AUTHOR_SEED_FILE", &seed)
        .args(["setup", repo.to_str().unwrap()])
        .output()
        .unwrap();
    support::ok(&made, "setup");
    assert_eq!(marker(&repo), b"10\n");
}

/// **Usage errors (exit 2):** any other repository format, a missing value, a duplicate; each names what is typeable.
#[test]
fn another_repository_format_is_a_usage_error_naming_the_three() {
    for value in ["6", "7", "11", "0", "8.0", "nine", "", "-8"] {
        let repo = support::unique_repo("v062s1p1-usage");
        let refused = run(&repo, &["init", "--repository-format", value]);
        assert_eq!(
            refused.status.code(),
            Some(2),
            "{value:?}: {}",
            text(&refused)
        );
        assert!(
            text(&refused).contains("init --repository-format takes 8, 9 or 10"),
            "{value:?}: {}",
            text(&refused)
        );
        assert!(!repo.join(".prikk").exists(), "{value:?}: nothing was made");
    }
    let repo = support::unique_repo("v062s1p1-usage-missing");
    let missing = run(&repo, &["init", "--repository-format"]);
    assert_eq!(missing.status.code(), Some(2), "{}", text(&missing));
    assert!(
        text(&missing).contains("requires a value"),
        "{}",
        text(&missing)
    );
    let twice = run(
        &repo,
        &[
            "init",
            "--repository-format",
            "8",
            "--repository-format",
            "9",
        ],
    );
    assert_eq!(twice.status.code(), Some(2), "{}", text(&twice));
    assert!(
        text(&twice).contains("duplicate --repository-format flag"),
        "{}",
        text(&twice)
    );
    // `--format` is the JSON flag and means nothing else: `--format 8` is not a repository format.
    let wrong = run(&repo, &["init", "--format", "8"]);
    assert_eq!(wrong.status.code(), Some(2), "{}", text(&wrong));
    assert!(
        text(&wrong).contains("init --format does not support"),
        "{}",
        text(&wrong)
    );
    assert!(!repo.join(".prikk").exists());
}

/// **An existing repository keeps its format** (ruling 3), by the binary, `--format json` included.
#[test]
fn an_existing_repository_keeps_its_format_and_a_different_ask_is_refused_before_a_write() {
    for (held, other, way) in [
        (8_u32, "9", "prikk format upgrade"),
        (9, "8", "no command moves one to format 8"),
        (8, "10", "prikk format upgrade"),
        (9, "10", "prikk format upgrade"),
        (10, "9", "no command moves a repository to an older format"),
        (10, "8", "no command moves a repository to an older format"),
    ] {
        let repo = support::unique_repo("v062s1p1-existing");
        support::ok(
            &run(&repo, &["init", "--repository-format", &held.to_string()]),
            "init",
        );
        let before = support::store_bytes(&repo);
        // The same ask, and no ask: the no-op.
        support::ok(
            &run(&repo, &["init", "--repository-format", &held.to_string()]),
            "the same ask",
        );
        support::ok(&run(&repo, &["init"]), "no ask");
        assert_eq!(show_json(&repo).0, i64::from(held));
        assert!(support::store_bytes(&repo) == before);
        // A different ask: refused with an id of its own, before anything is written.
        let refused = run(&repo, &["init", "--repository-format", other]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        let said = text(&refused);
        assert!(said.contains(&format!("is format {held}")), "{said}");
        assert!(said.contains(way), "{said}");
        assert!(said.contains("Nothing was written"), "{said}");
        let json = run(
            &repo,
            &["init", "--repository-format", other, "--format", "json"],
        );
        assert_eq!(refusal_id(&json), "repository-format-mismatch");
        assert_eq!(
            parse(&String::from_utf8_lossy(&json.stdout))
                .get("command")
                .as_str(),
            "init"
        );
        assert!(
            support::store_bytes(&repo) == before,
            "a refusal writes nothing"
        );
        // An empty container removed: the refusal must not create it (the creation loop would have).
        let victim = repo.join(".prikk/trust/author-keys.container");
        std::fs::remove_file(&victim).unwrap();
        let before_missing = support::store_bytes(&repo);
        let refused = run(
            &repo,
            &["init", "--repository-format", other, "--format", "json"],
        );
        assert_eq!(refusal_id(&refused), "repository-format-mismatch");
        assert!(
            support::store_bytes(&repo) == before_missing,
            "`.prikk` is byte for byte unchanged"
        );
        assert!(
            !victim.exists(),
            "the refusal did not create the missing container"
        );
        // And the same ask over it: the no-op creates what is missing, as `init` always did.
        support::ok(
            &run(&repo, &["init", "--repository-format", &held.to_string()]),
            "the same ask over a missing container",
        );
        assert!(victim.exists());
    }
}

/// **`format show` writes nothing, and refuses what every reader refuses, with the same ids.**
#[test]
fn format_show_refuses_what_every_reader_refuses() {
    let repo = support::unique_repo("v062s1p1-show");
    support::ok(&run(&repo, &["init", "--repository-format", "8"]), "init");
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    let before = support::store_bytes(&repo);
    assert_eq!(show_json(&repo), (8, 10));
    assert!(
        support::store_bytes(&repo) == before,
        "format show writes nothing"
    );
    // No repository.
    let none = support::unique_repo("v062s1p1-show-none");
    let refused = run(&none, &["format", "show", "--format", "json"]);
    assert_eq!(refusal_id(&refused), "not-a-repository");
    // A lost marker (the repository is populated), and a damaged one.
    let marker_path = repo.join(".prikk/FORMAT");
    let held = std::fs::read(&marker_path).unwrap();
    std::fs::remove_file(&marker_path).unwrap();
    let lost = run(&repo, &["format", "show", "--format", "json"]);
    assert_eq!(refusal_id(&lost), "damaged-repository");
    assert!(
        text(&lost).contains("prikk format upgrade"),
        "{}",
        text(&lost)
    );
    std::fs::write(&marker_path, b"8").unwrap();
    let damaged = run(&repo, &["format", "show"]);
    assert_eq!(damaged.status.code(), Some(1), "{}", text(&damaged));
    assert!(
        text(&damaged).contains("prikk format upgrade"),
        "{}",
        text(&damaged)
    );
    // A number this prikk does not read: the id every reader gives it.
    std::fs::write(&marker_path, b"12\n").unwrap();
    let newer = run(&repo, &["format", "show", "--format", "json"]);
    let status = run(&repo, &["status", "--format", "json"]);
    assert_eq!(
        refusal_id(&newer),
        refusal_id(&status),
        "the id `status` gives it"
    );
    assert!(
        text(&newer).contains("unsupported format version: 12"),
        "{}",
        text(&newer)
    );
    std::fs::write(&marker_path, &held).unwrap();
    // Usage.
    for args in [
        vec!["format"],
        vec!["format", "nonsense"],
        vec!["format", "show", "a", "b"],
        vec!["format", "show", "--nonsense"],
        vec!["format", "show", "--format", "xml"],
    ] {
        let usage = run(&repo, &args);
        assert_eq!(usage.status.code(), Some(2), "{args:?}: {}", text(&usage));
    }
}

/// **0.69.0 Series 5, D4:** `init --repository-format N` over a format-11 repository used to say that `format upgrade` moves it from 11 to 10. It moves nothing down: the refusal says the
/// repository is format 11 and that no command moves a repository to an older format.
#[test]
fn init_over_a_format_11_repository_does_not_advise_a_move_to_10() {
    let repo = support::unique_repo("s5-d4-init-11");
    support::ok(&run(&repo, &["init"]), "init");
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade to 11",
    );
    for asked in ["8", "9", "10"] {
        let before = support::store_bytes(&repo);
        let refused = run(&repo, &["init", "--repository-format", asked]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        let said = text(&refused);
        assert!(said.contains("is format 11"), "{said}");
        assert!(
            said.contains("no command moves a repository to an older format"),
            "{said}"
        );
        assert!(!said.contains("moves it to format 10"), "{said}");
        assert!(!said.contains("to format 10, and"), "{said}");
        assert!(support::store_bytes(&repo) == before);
    }
    let _ = std::fs::remove_dir_all(&repo);
}
