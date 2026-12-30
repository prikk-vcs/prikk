//! 0.60.0 J-1c (RFC 174 §3.6; J2a ruling 12; J-1a review ruling 1): **the exit rule, per reader.**
//!
//! * **0:** the answer. **1:** a refusal or a "no" verdict. **2:** a usage error, with **nothing on stdout**.
//! * **A malformed point is exit 2 in every reader** (`log` and `worktree-status` moved here from exit 1), with the one sentence
//!   `<command> <flag> "<value>" is neither a ref name (heads/…, tags/… or remotes/…) nor a block id (64 lowercase hex characters)`.
//! * **A well-formed point that names nothing this reader can read at is exit 1, `point-not-found`:** an absent ref, an absent block id, and (J-1a review
//!   ruling 1) a block id of the wrong kind or a block id where the command needs a branch. The message says which.
//!
//! **Red controls** (`.git-exclude/logs/0.60.0-J-1c/red-control-*.txt`): the malformed check dropped from `log` (the two moved readers fail); the check
//! accepting everything (every reader fails); the store's wrong-kind refusal back to a plain `Precondition` (the wrong-kind rows fail); `log`'s block-id and
//! `worktree-status`'s branch-only refusals back to unclassified (their rows fail).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::j1a_one_json_document::{documents, fixture, run, string_field, text};

/// (reader as the message names it, args with `{P}` where the point goes, and `{DEST}` for `extract`'s destination)
fn readers() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("log --ref", vec!["log", "--ref", "{P}", "--format", "json"]),
        (
            "worktree-status --ref",
            vec!["worktree-status", "--ref", "{P}", "--format", "json"],
        ),
        (
            "diff --from",
            vec!["diff", "--from", "{P}", "--format", "json"],
        ),
        (
            "diff --to",
            vec![
                "diff",
                "--from",
                "heads/main",
                "--to",
                "{P}",
                "--format",
                "json",
            ],
        ),
        (
            "tree --ref",
            vec!["tree", "--ref", "{P}", "--format", "json"],
        ),
        (
            "cat --ref",
            vec!["cat", "--path", "a.txt", "--ref", "{P}", "--format", "json"],
        ),
        (
            "extract --ref",
            vec!["extract", "--ref", "{P}", "{DEST}", "--format", "json"],
        ),
        (
            "checkout --ref",
            vec![
                "checkout",
                "--patch-plan",
                "--format",
                "json",
                "--content-path",
                "a.txt",
                "--ref",
                "{P}",
            ],
        ),
    ]
}

/// **Malformed against absent, in every reader.** A malformed point: exit 2, nothing on stdout, **the same sentence** from every reader (one function).
/// A well-formed point that names nothing: exit 1 and one `refusal-v1` `point-not-found`. **Perturb:** see the module documentation.
#[test]
fn every_reader_gives_a_malformed_point_exit_2_and_a_point_that_names_nothing_exit_1() {
    let f = fixture();
    let zeros = "0".repeat(64);
    let dest = f
        .garbage
        .with_file_name("j1c-dest")
        .to_str()
        .unwrap()
        .to_string();
    let run_reader = |template: &[&str], point: &str| {
        let args: Vec<String> = template
            .iter()
            .map(|a| a.replace("{P}", point).replace("{DEST}", &dest))
            .collect();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        text(&run(&f.repo, &refs))
    };
    for (label, template) in readers() {
        // Malformed: usage, exit 2, nothing on stdout, one sentence.
        let (stdout, stderr, code) = run_reader(&template, "nothex");
        assert_eq!(code, 2, "{label}: {stderr}");
        assert_eq!(
            stdout, "",
            "{label}: a usage error prints nothing on stdout"
        );
        assert!(
            stderr.contains(&format!(
                "{label} \"nothex\" is neither a ref name (heads/…, tags/… or remotes/…) nor a block id (64 lowercase hex characters)"
            )),
            "{label}: {stderr}"
        );
        // Well-formed and naming nothing: absent ref, absent block id, a patch id (a well-formed id of the wrong kind).
        for (case, point) in [
            ("an absent ref", "heads/nope"),
            ("an absent block id", zeros.as_str()),
            ("a patch id", f.patch.as_str()),
        ] {
            let (stdout, stderr, code) = run_reader(&template, point);
            assert_eq!(code, 1, "{label}, {case}: {stdout}\n{stderr}");
            let docs = documents(&stdout).unwrap();
            assert_eq!(docs.len(), 1, "{label}, {case}: {stdout}");
            assert_eq!(
                string_field(docs[0], "refusal").as_deref(),
                Some("point-not-found"),
                "{label}, {case}: {stdout}"
            );
            assert!(stderr.contains("error: "), "{label}, {case}: {stderr}");
        }
    }
}

/// **A block id where the reader needs a branch is `point-not-found` too** (the J-1a review's reading of the id: "this point names no block this command
/// can read at"): `log --positions` of a block (a block is no ref and has no positions; since 0.73.0 `log` of a block id lists its history), and `worktree-status` compares
/// against a local branch. Both said `refused` before J-1c. The message keeps saying which cause.
#[test]
fn a_block_id_where_a_branch_is_needed_is_point_not_found_with_its_own_message() {
    let f = fixture();
    for (args, said) in [
        (
            vec![
                "log",
                "--positions",
                "--ref",
                f.block.as_str(),
                "--format",
                "json",
            ],
            "is a block id, and a block is not a ref: it has no positions",
        ),
        (
            vec![
                "worktree-status",
                "--ref",
                f.block.as_str(),
                "--format",
                "json",
            ],
            "is not a local branch ref",
        ),
        (
            vec!["worktree-status", "--ref", "tags/nope", "--format", "json"],
            "does not exist",
        ),
    ] {
        let (stdout, stderr, code) = text(&run(&f.repo, &args));
        assert_eq!(code, 1, "{args:?}: {stdout}\n{stderr}");
        let docs = documents(&stdout).unwrap();
        assert_eq!(docs.len(), 1, "{args:?}: {stdout}");
        assert_eq!(
            string_field(docs[0], "refusal").as_deref(),
            Some("point-not-found"),
            "{args:?}: {stdout}"
        );
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

/// **`show` and the object-id readers:** a malformed object id is exit 2 with nothing on stdout; a well-formed absent one is exit 1 `object-not-found`.
#[test]
fn show_gives_a_malformed_id_exit_2_and_an_absent_one_object_not_found() {
    let f = fixture();
    let (stdout, _stderr, code) = text(&run(&f.repo, &["show", "nothex", "--format", "json"]));
    assert_eq!((code, stdout.as_str()), (2, ""));
    let (stdout, _stderr, code) = text(&run(
        &f.repo,
        &["show", &"0".repeat(64), "--format", "json"],
    ));
    assert_eq!(code, 1, "{stdout}");
    assert_eq!(
        string_field(documents(&stdout).unwrap()[0], "refusal").as_deref(),
        Some("object-not-found")
    );
}

/// **Concurrent `init`s** (the 0.59.0 K4 row): several `prikk init`s started at once in one fresh directory. Each either finishes (exit 0) or is the loser of
/// a race for a name (exit 1, **the sentence that says to run `prikk init` again**, never `i/o error: File exists (os error 17)`); and **in every case a rerun of
/// `init` then exits 0 and `verify` passes**, which is what the sentence promises. A race is not a thing a test can force without a hook in `init`'s writes
/// (none is added: "no change to how `init` writes"), so this samples; `PRIKK_J1C_LOG_DIR` records how many losers it met. The deterministic half of the
/// claim is `refusal::tests::the_loser_of_two_concurrent_inits_is_told_to_run_init_again`. **Linux and macOS only:** the shapes a loser has were measured
/// here; a Windows loser may fail with an error of another kind, which this test would call a defect before anyone has looked at it.
/// **Red control:** `init_error` returning the plain conversion: a loser's stderr is `i/o error: …`, and this fails whenever the sample meets one.
#[cfg(unix)]
#[test]
fn concurrent_inits_leave_a_loser_who_is_told_to_run_init_again_and_the_rerun_finishes() {
    use std::process::Stdio;
    const TRIALS: usize = 60;
    const STARTED_AT_ONCE: usize = 4;
    let mut losers = 0;
    let mut lost_marker_shape = 0;
    let mut trials_with_a_loser = 0;
    let mut shapes: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for trial in 0..TRIALS {
        let dir = crate::support::unique_repo(&format!("j1c-init-race-{trial}"));
        let children: Vec<_> = (0..STARTED_AT_ONCE)
            .map(|_| {
                crate::support::prikk(&dir)
                    .arg("init")
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let mut lost_here = false;
        for child in children {
            let output = child.wait_with_output().unwrap();
            let (stdout, stderr, code) = text(&output);
            if code == 0 {
                assert!(stdout.contains("initialized Prikk repository"), "{stdout}");
                continue;
            }
            losers += 1;
            lost_here = true;
            assert_eq!(code, 1, "{stderr}");
            assert_eq!(stdout, "", "a loser prints nothing on stdout");
            let shape: String = stderr.chars().take(70).collect();
            *shapes.entry(shape).or_insert(0usize) += 1;
            // **One family of sentences** (J-1c2): the loser met a name the other `init` made (or an entry it renamed), or it found no marker over a state that
            // is not a killed `init`'s and says both branches. Never `i/o error: File exists`, never `directory entry disappeared`, and never the bare "marker
            // is lost" advice without the branch that says to run `prikk init` again.
            // 0.64.0 Series 2d I1: the loser at `init`'s last step meets the other's active lock. This harness turns the wait off; with the
            // default wait it waits and finishes.
            if stderr.contains("lock conflict: active lock already exists") {
                assert!(
                    stderr.contains("prikk unlock"),
                    "the lock sentence: {stderr}"
                );
                continue;
            }
            if stderr.contains("if another `prikk init` is creating this repository now") {
                // 0.64.0 Series 2f I0: the second branch is the lost marker's or, where the other `init` wrote between this one's two looks, a killed `init`'s.
                assert!(
                    stderr.contains("run `prikk init` again when it has finished; if none is, the format marker is lost")
                        || stderr.contains("run `prikk init` again when it has finished; if none is, the format marker .prikk/FORMAT is absent: an `init` did not finish here: `prikk init` finishes it"),
                    "the two-branch sentence: {stderr}"
                );
                lost_marker_shape += 1;
                continue;
            }
            assert!(
                stderr.contains("another `prikk init` was creating")
                    && stderr.contains("run `prikk init` again")
                    && !stderr.contains("os error 17")
                    && !stderr.contains("directory entry disappeared"),
                "the loser is told what happened and what to do: {stderr}"
            );
        }
        if lost_here {
            trials_with_a_loser += 1;
        }
        // Whatever happened, a rerun finishes, and the repository verifies.
        let again = run(&dir, &["init"]);
        let (stdout, stderr, code) = text(&again);
        assert_eq!(code, 0, "trial {trial}: the rerun: {stdout}\n{stderr}");
        let verify = crate::support::verify(&dir);
        assert_eq!(
            verify.status.code(),
            Some(0),
            "trial {trial}: verify after the rerun: {}",
            String::from_utf8_lossy(&verify.stdout)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    if let Ok(log) = std::env::var("PRIKK_J1C_LOG_DIR") {
        std::fs::write(
            std::path::Path::new(&log).join("init-race-sample.txt"),
            format!("trials {TRIALS}, {STARTED_AT_ONCE} at once, losers {losers} (the two-branch sentence: {lost_marker_shape}), trials with a loser {trials_with_a_loser}\n{shapes:#?}\n"),
        )
        .unwrap();
    }
}
