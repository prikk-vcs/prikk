//! 0.73.0 L1 (the letters to stikk, planeter, inklkunn and regn): **`prikk log --positions` prints what `prikk log` printed in 0.72.0, byte for byte**, for a branch that took a merge, a branch that
//! was closed and reopened, a tag, a received branch and a branch of 66 adopted blocks, in text and in JSON (`log-report-v1`). inklkunn's wiki remakes its log entry for entry from this list: a
//! change of one byte is a promise broken.
//!
//! **The fixtures** (`tests/fixtures/l1_positions/<case>.json` and `.txt`, the printed repository path removed) were recorded by running **the published 0.72.0 binary** (whose tarball matches the
//! checksum of its GitHub release) through the scenario below: `regenerate_with_0_72_0` (ignored) does it when the test is run with `CARGO_BIN_EXE_prikk` set to that binary. The scenario is
//! deterministic: the repositories are made from the fixtures of `s2a_sync_seal_corpus` (a sync artifact and a bundle) by a receiver that signs with the fixed maintainer seed, so a run makes the
//! same block and ref state ids; two runs of 0.72.0 were compared byte for byte before the fixtures were kept.
//!
//! **Red control:** a `--positions` that prints the new list (the walk along the mainline in place of the ref state chain) fails the merge case and the closed-and-reopened one.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/l1_positions");
const SEALED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/s2a_sync_seal_corpus"
);

fn with_key(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

/// The repository's printed path is platform-shaped and is left out of the comparison: the JSON line that holds it, the first line of the text.
fn without_the_path(text: &str, json: bool) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    if json {
        lines.retain(|line| !line.trim_start().starts_with("\"repository\":"));
    } else {
        lines.remove(0);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The scenario: `(case, [(file, document)])`. `flag` is what the build under test is asked with: `--positions` for 0.73.0, nothing for 0.72.0 (the recording).
fn scenario(flag: &[&str]) -> Vec<(String, String)> {
    let mut made = Vec::new();
    let mut record = |case: &str, repo: &Path, args: &[&str]| {
        for (json, extension) in [(true, "json"), (false, "txt")] {
            let mut all = vec!["log"];
            all.extend_from_slice(flag);
            all.extend_from_slice(args);
            if json {
                all.extend_from_slice(&["--format", "json"]);
            }
            let output = support::prikk(repo).args(&all).output().unwrap();
            support::ok(&output, &format!("{case} {all:?}"));
            made.push((
                format!("{case}.{extension}"),
                without_the_path(&String::from_utf8_lossy(&output.stdout), json),
            ));
        }
    };

    // A branch that took a merge (the sync artifact of the `merge` shape), then a branch closed and reopened on it, and a tag.
    let merged = receiver("l1-merge");
    let accepted = std::env::temp_dir().join(format!("l1-claims-{}", support::unique_suffix()));
    support::ok(
        &support::prikk(&merged)
            .args(["sync", "accept"])
            .arg(format!("{SEALED}/merge.artifact"))
            .arg("--claims-out")
            .arg(&accepted)
            .output()
            .unwrap(),
        "sync accept",
    );
    support::ok(
        &with_key(
            &merged,
            &[
                "sync",
                "seal",
                "heads/main",
                "--claims",
                accepted.to_str().unwrap(),
            ],
        ),
        "sync seal",
    );
    let _ = std::fs::remove_file(&accepted);
    record(
        "branch-that-took-a-merge",
        &merged,
        &["--ref", "heads/main"],
    );
    for args in [
        &["branch", "create", "heads/t", "--from", "heads/main"][..],
        &["branch", "close", "heads/t"],
        &["branch", "reopen", "heads/t"],
    ] {
        support::ok(&with_key(&merged, args), &format!("{args:?}"));
    }
    record("branch-closed-and-reopened", &merged, &["--ref", "heads/t"]);
    support::ok(
        &with_key(
            &merged,
            &["tag", "create", "tags/v1", "--target", "heads/main"],
        ),
        "tag create",
    );
    record("tag", &merged, &["--ref", "tags/v1"]);
    record(
        "branch-with-limit",
        &merged,
        &["--ref", "heads/main", "--limit", "2"],
    );

    // 66 blocks, adopted: a branch; the same bundle taken without adopting: a received branch.
    let bundle = format!("{SEALED}/received-checkpoint.bundle");
    let adopted = receiver("l1-adopted");
    support::ok(
        &with_key(
            &adopted,
            &["bundle", "import", "--adopt", "--input", &bundle],
        ),
        "bundle import --adopt",
    );
    record(
        "branch-of-66-blocks",
        &adopted,
        &["--ref", "heads/main", "--limit", "100"],
    );
    let received = receiver("l1-received");
    support::ok(
        &with_key(&received, &["bundle", "import", "--input", &bundle]),
        "bundle import",
    );
    record(
        "received-branch",
        &received,
        &["--ref", "remotes/heads/main", "--limit", "100"],
    );
    made
}

#[test]
fn log_positions_prints_what_0_72_0_printed_byte_for_byte() {
    let made = scenario(&["--positions"]);
    assert_eq!(made.len(), 12, "six cases, two forms each");
    for (file, got) in made {
        let want = std::fs::read_to_string(format!("{FIXTURES}/{file}"))
            .unwrap_or_else(|e| panic!("fixture {file}: {e}"));
        assert_eq!(
            got, want,
            "{file}: `log --positions` is not what 0.72.0 printed"
        );
    }
}

/// Records the fixtures from the published 0.72.0 binary. **Cargo sets `CARGO_BIN_EXE_prikk` to the build's own binary when it runs a test, so the test executable is run directly:**
/// `cargo test -p prikk --test sync_and_exchange --no-run` prints its path; then `CARGO_BIN_EXE_prikk=<0.72.0 binary> <that executable> regenerate_with_0_72_0 --ignored`.
/// Not run in a build: it needs that binary, and a fixture is never recorded from the build it judges (it refuses a binary that knows `--positions`).
#[test]
#[ignore = "records the fixtures from the 0.72.0 binary; see the doc comment"]
fn regenerate_with_0_72_0() {
    let help = support::prikk(&std::env::temp_dir())
        .args(["log", "--help"])
        .output()
        .unwrap();
    let said =
        String::from_utf8_lossy(&help.stdout).to_string() + &String::from_utf8_lossy(&help.stderr);
    assert!(
        !said.contains("--positions"),
        "CARGO_BIN_EXE_prikk must be the published 0.72.0 binary, which has no `--positions`: {said}"
    );
    std::fs::create_dir_all(FIXTURES).unwrap();
    for (file, document) in scenario(&[]) {
        std::fs::write(format!("{FIXTURES}/{file}"), document).unwrap();
    }
}
