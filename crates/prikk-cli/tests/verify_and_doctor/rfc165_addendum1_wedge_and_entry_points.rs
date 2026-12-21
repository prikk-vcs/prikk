//! RFC 165 Addendum 1 (review v1 of `rfc165-round-1-report-v1.md`):
//!
//! - §1, the wedge: a ref-log tail with no pointer lead must not block `commit`, and every
//!   publication must still refuse over it -- naming the tail, not "incomplete publication", not
//!   "seal retry".
//! - §3, unheld call sites: `seal`, `branch create`, and `branch close` each refuse behind
//!   *another* ref's own genuinely incomplete publication, exercised through the real compiled
//!   binary (not a direct library call), matching `merge`/`tag create`'s own already-accepted
//!   entry-point tests.
//!
//! Drives the real `prikk` binary throughout, the same discipline `genesis_end_to_end.rs` and
//! `rfc163_write_never_buries_a_crash_state.rs` already use for exactly this reason.
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use crate::support;
use crate::support::{
    branch_close, branch_create, commit, init, ok, prikk, seal, store_bytes, trust_maintainer,
    unique_repo, verify,
};

fn log_container_path(repo: &Path) -> std::path::PathBuf {
    repo.join(".prikk/refs/containers/log-a.container")
}

/// Crash `branch create <name> --from <from>` between its pointer write and its ref-log write: the
/// real command runs to completion (the pointer index durably names the new branch), then the ref
/// log container is truncated back to its own exact pre-create byte length -- the pointer now leads
/// the log, a genuine `PointerLeading` state, not constructed through any failpoint (none are
/// reachable from outside the binary), matching how the round-1 report's own manual verification
/// built this state.
fn crash_branch_create(repo: &Path, name: &str, from: &str) {
    let container = log_container_path(repo);
    let before_len = std::fs::metadata(&container).map(|m| m.len()).unwrap_or(0);
    ok(&branch_create(repo, name, from), "branch create (to crash)");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&container)
        .unwrap();
    file.set_len(before_len).unwrap();

    // Confirm the premise: the repository is now genuinely in the `PointerLeading` shape this test
    // needs, not merely "a file got shorter."
    let verify_output = verify(repo);
    let verify_text = String::from_utf8_lossy(&verify_output.stdout);
    assert!(
        !verify_output.status.success() || verify_text.contains("PRIKK-VERIFY-REF-DIVERGENCE"),
        "fixture bug: {name} must read as an interrupted publication after the truncate\n{verify_text}"
    );
}

fn setup_with_main(repo: &Path) {
    init(repo);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    ok(&commit(repo, "heads/main", "one"), "commit one");
    ok(&seal(repo, "heads/main"), "seal main");
}

// ---------------------------------------------------------------------------------------------
// §3: seal / branch create / branch close refuse behind *another* ref's own incomplete publication
// ---------------------------------------------------------------------------------------------

#[test]
fn seal_entry_point_refuses_behind_another_refs_incomplete_publication() {
    let repo = unique_repo("rfc165-a1-seal-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    // Queue the patch `heads/main` will seal *before* crashing `heads/broken` -- `commit` also
    // refuses behind a genuine incomplete publication (unexcluded, unlike a lead-free tail), so the
    // patch must already be queued, not queued afterward.
    std::fs::write(repo.join("b.txt"), "two\n").unwrap();
    ok(&commit(&repo, "heads/main", "two"), "commit two");
    crash_branch_create(&repo, "heads/broken", "heads/main");
    let before = store_bytes(&repo);

    let output = seal(&repo, "heads/main");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "seal of heads/main must refuse behind heads/broken's interrupted publication\n{text}"
    );
    // 019 §5.2: `heads/broken`'s own lead here is genuine -- signed by the already-adopted
    // maintainer key `setup_with_main`'s own seal adopted, one coherent transition -- so the
    // refusal names the way out instead of the old, generic "incomplete ref publication" text.
    assert!(
        text.contains("run `prikk ref complete heads/broken`"),
        "unexpected refusal text: {text}"
    );
    assert_eq!(before, store_bytes(&repo), "a refusal must write nothing");

    let complete = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["ref", "complete", "heads/broken"])
        .output()
        .unwrap();
    ok(&complete, "the named command, ref complete heads/broken");
    ok(&seal(&repo, "heads/main"), "seal main after the completion");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn branch_create_entry_point_refuses_behind_another_refs_incomplete_publication() {
    let repo = unique_repo("rfc165-a1-branch-create-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    crash_branch_create(&repo, "heads/broken", "heads/main");
    let before = store_bytes(&repo);

    let output = branch_create(&repo, "heads/topic", "heads/main");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "branch create must refuse behind heads/broken's interrupted publication\n{text}"
    );
    // Part B review carry 2: `heads/broken`'s own lead here is genuine, so the refusal names the
    // way out instead of the old, generic "incomplete ref publication" text.
    assert!(
        text.contains("run `prikk ref complete heads/broken`"),
        "unexpected refusal text: {text}"
    );
    assert_eq!(before, store_bytes(&repo), "a refusal must write nothing");

    let complete = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["ref", "complete", "heads/broken"])
        .output()
        .unwrap();
    ok(&complete, "the named command, ref complete heads/broken");
    ok(
        &branch_create(&repo, "heads/topic", "heads/main"),
        "branch create after the completion",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn branch_close_entry_point_refuses_behind_another_refs_incomplete_publication() {
    let repo = unique_repo("rfc165-a1-branch-close-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    ok(
        &branch_create(&repo, "heads/topic", "heads/main"),
        "branch create heads/topic",
    );
    crash_branch_create(&repo, "heads/broken", "heads/main");
    let before = store_bytes(&repo);

    let output = branch_close(&repo, "heads/topic");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "branch close must refuse behind heads/broken's interrupted publication\n{text}"
    );
    assert!(
        text.contains("run `prikk ref complete heads/broken`"),
        "unexpected refusal text: {text}"
    );
    assert_eq!(before, store_bytes(&repo), "a refusal must write nothing");

    let complete = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["ref", "complete", "heads/broken"])
        .output()
        .unwrap();
    ok(&complete, "the named command, ref complete heads/broken");
    ok(
        &branch_close(&repo, "heads/topic"),
        "branch close after the completion",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

// ---------------------------------------------------------------------------------------------
// §1, the wedge: a lead-free ref-log tail never blocks `commit`; every publication still refuses
// over it, naming the tail -- not "incomplete publication", not "seal retry".
// ---------------------------------------------------------------------------------------------

fn append_zero_tail(repo: &Path, n: usize) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(log_container_path(repo))
        .unwrap();
    file.write_all(&vec![0_u8; n]).unwrap();
}

#[test]
fn a_lead_free_tail_never_blocks_commit_through_the_real_binary() {
    let repo = unique_repo("rfc165-a1-tail-commit-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    append_zero_tail(&repo, 100);

    std::fs::write(repo.join("c.txt"), "three\n").unwrap();
    let output = commit(&repo, "heads/main", "three");
    assert!(
        output.status.success(),
        "commit must succeed over a lead-free ref-log tail\nstderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_lead_free_tail_still_refuses_seal_through_the_real_binary() {
    let repo = unique_repo("rfc165-a1-tail-seal-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    std::fs::write(repo.join("c.txt"), "three\n").unwrap();
    ok(&commit(&repo, "heads/main", "three"), "commit three");
    append_zero_tail(&repo, 100);
    let before = store_bytes(&repo);

    trust_maintainer(&repo);
    let output = seal(&repo, "heads/main");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "seal must still refuse over the ref log's own lead-free tail\n{text}"
    );
    assert!(
        text.contains("the ref log"),
        "must name the ref log: {text}"
    );
    assert!(
        text.contains("--repair-tails"),
        "must name the repair --repair-tails: {text}"
    );
    assert!(
        !text.contains("incomplete ref publication"),
        "must not call a lead-free tail an incomplete publication: {text}"
    );
    assert!(
        !text.contains("seal retry"),
        "must not name a seal retry that cannot apply: {text}"
    );
    assert_eq!(before, store_bytes(&repo), "a refusal must write nothing");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_lead_free_tail_still_refuses_branch_create_through_the_real_binary() {
    let repo = unique_repo("rfc165-a1-tail-branch-create-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    append_zero_tail(&repo, 100);
    let before = store_bytes(&repo);

    let output = branch_create(&repo, "heads/topic", "heads/main");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "branch create must still refuse over the ref log's own lead-free tail\n{text}"
    );
    assert!(
        text.contains("the ref log"),
        "must name the ref log: {text}"
    );
    assert!(
        text.contains("--repair-tails"),
        "must name the repair --repair-tails: {text}"
    );
    assert!(
        !text.contains("incomplete ref publication"),
        "must not call a lead-free tail an incomplete publication: {text}"
    );
    assert_eq!(before, store_bytes(&repo), "a refusal must write nothing");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_lead_free_tail_still_refuses_branch_close_through_the_real_binary() {
    let repo = unique_repo("rfc165-a1-tail-branch-close-entry");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    ok(
        &branch_create(&repo, "heads/topic", "heads/main"),
        "branch create heads/topic",
    );
    append_zero_tail(&repo, 100);
    let before = store_bytes(&repo);

    let output = branch_close(&repo, "heads/topic");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "branch close must still refuse over the ref log's own lead-free tail\n{text}"
    );
    assert!(
        text.contains("the ref log"),
        "must name the ref log: {text}"
    );
    assert!(
        text.contains("--repair-tails"),
        "must name the repair --repair-tails: {text}"
    );
    assert!(
        !text.contains("incomplete ref publication"),
        "must not call a lead-free tail an incomplete publication: {text}"
    );
    assert_eq!(before, store_bytes(&repo), "a refusal must write nothing");
    let _ = std::fs::remove_dir_all(&repo);
}

// `seal`'s own retry of its *own* interrupted publication (DC-38) is already covered end to end,
// through the real binary, by `genesis_end_to_end.rs`'s
// `seal_retry_drains_already_published_wal_without_duplicate_ref_update` -- not duplicated here. An
// earlier version of this file also tried an *attributable torn tail* shape via
// `support::append_torn_ref_log_tail`, which duplicates whichever record currently sits last in the
// container; that does not correspond to the seal under test's own actual pending content, so it
// exercises `incomplete_tail_matches`'s own (pre-existing, unchanged) rejection of a tail that does
// not match the expected next write, not this round's own exclusion -- a different, already-settled
// question, not this file's to re-prove.

// ---------------------------------------------------------------------------------------------
// 019 §5.2: `commit`'s own refusal, the one named via the CLI (`commit_boundary::active` is a
// lower-layer module that cannot call `ref_completion` itself -- RFC 149), names `prikk ref
// complete <ref>` when another ref's refusal is a genuine N3 lead, and that command then succeeds.
// ---------------------------------------------------------------------------------------------

#[test]
fn commit_entry_point_names_ref_complete_for_another_refs_genuine_lead() {
    let repo = unique_repo("rfc165-019-5-2-commit-names-ref-complete");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    crash_branch_create(&repo, "heads/broken", "heads/main");
    std::fs::write(repo.join("b.txt"), "two\n").unwrap();

    let output = commit(&repo, "heads/main", "two");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "commit on heads/main must refuse behind heads/broken's interrupted publication\n{text}"
    );
    assert!(
        text.contains("run `prikk ref complete heads/broken`"),
        "unexpected refusal text: {text}"
    );

    let complete = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["ref", "complete", "heads/broken"])
        .output()
        .unwrap();
    ok(&complete, "the named command, ref complete heads/broken");
    ok(
        &commit(&repo, "heads/main", "two"),
        "commit on heads/main after the completion",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

// ---------------------------------------------------------------------------------------------
// Manual control (not an automated toggle, matching the round-1 report's own established practice
// for `merge`/`tag create`): with each of the three `ensure_may_publish` call sites commented out
// (`crates/prikk-cli/src/seal.rs:91`, `crates/prikk-cli/src/branch.rs:215,384`), rebuilding, and
// rerunning this file, the three "behind another ref's incomplete publication" tests above and the
// three "lead-free tail" tests above all failed (the commands wrongly succeeded, wrongly writing
// past the crash state) -- confirmed, then the call sites were restored and this file rerun green
// again. Not kept as a `#[test]` here: there is no in-binary toggle for "this precondition call
// does not run" to assert against without reintroducing the exact bug under test.
// ---------------------------------------------------------------------------------------------

#[test]
fn sanity_the_support_harness_still_produces_a_sealed_main() {
    let repo = unique_repo("rfc165-a1-sanity");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    let output = prikk(&repo).arg("log").output().unwrap();
    assert!(output.status.success());
    let _ = std::fs::remove_dir_all(&repo);
}

// ---------------------------------------------------------------------------------------------
// 0.70.0 Part 4 fix (design review v1 §2): one text for the step, on every surface that names it
// ---------------------------------------------------------------------------------------------

/// `prikk ref complete` signs, so a repository with no maintainer key (a forge that follows a branch by `bundle import --adopt`) cannot run it. Every
/// surface that names it for a lead says what it needs and the way without a key, from one function. **How many times** each says it is pinned:
/// `verify` prints the finding and its way out (twice), `doctor` prints both again for its own findings (four times), so a surface that goes back
/// to the old step loses an occurrence and the count turns red.
#[test]
fn every_surface_naming_ref_complete_says_what_it_needs_and_the_way_without_a_key() {
    const NEEDS: &str =
        "run `prikk ref complete heads/broken` (it signs: it needs a maintainer key adopted here)";
    const KEYLESS: &str = "a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again, with that bundle or archive or any `--with-ref-log` bundle";
    let repo = unique_repo("p4fix-one-text");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    std::fs::write(repo.join("b.txt"), "two\n").unwrap();
    ok(&commit(&repo, "heads/main", "two"), "commit two");
    crash_branch_create(&repo, "heads/broken", "heads/main");

    let both = |out: std::process::Output| {
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };
    // (surface, text, how many times the step is said)
    let surfaces: Vec<(&str, String, usize)> = vec![
        ("seal", both(seal(&repo, "heads/main")), 1),
        (
            "branch create (another name)",
            both(branch_create(&repo, "heads/topic", "heads/main")),
            1,
        ),
        (
            "branch create (this ref's own name)",
            both(branch_create(&repo, "heads/broken", "heads/main")),
            1,
        ),
        ("verify", both(verify(&repo)), 2),
        (
            "doctor",
            both(prikk(&repo).arg("doctor").output().unwrap()),
            4,
        ),
        (
            "doctor --rebuild-pointer-index",
            both(
                prikk(&repo)
                    .args(["doctor", "--rebuild-pointer-index", "--plan-only"])
                    .output()
                    .unwrap(),
            ),
            1,
        ),
    ];
    for (surface, text, times) in &surfaces {
        let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // The rebuild's sentence names the placeholder, every other surface the ref.
        let (needs, keyless) = if *surface == "doctor --rebuild-pointer-index" {
            (NEEDS.replace("heads/broken", "<ref>"), KEYLESS.to_string())
        } else {
            (NEEDS.to_string(), KEYLESS.to_string())
        };
        assert_eq!(
            (
                one_line.matches(&needs).count(),
                one_line.matches(&keyless).count()
            ),
            (*times, *times),
            "{surface} does not say what the command needs and the way without a key {times} time(s): {text}"
        );
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// The sites that read a ref's own name as already present: `branch close` and `branch reopen` of a ref whose own close or reopen was cut between
/// its pointer and its log say the same text.
#[test]
fn close_and_reopen_over_their_own_cut_publication_say_the_one_text_too() {
    let repo = unique_repo("p4fix-own-ref-sites");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    ok(&branch_create(&repo, "heads/x", "heads/main"), "create x");
    let container = log_container_path(&repo);
    let cut = |run: &dyn Fn() -> std::process::Output, what: &str| {
        let before = std::fs::metadata(&container).map(|m| m.len()).unwrap();
        ok(&run(), what);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&container)
            .unwrap()
            .set_len(before)
            .unwrap();
    };
    let step = "run `prikk ref complete heads/x` (it signs: it needs a maintainer key adopted here); a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again";
    cut(&|| branch_close(&repo, "heads/x"), "close x (to cut)");
    let again = branch_close(&repo, "heads/x");
    let text = String::from_utf8_lossy(&again.stderr)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        !again.status.success() && text.contains(step),
        "close: {text}"
    );
    // Complete it, then cut a reopen the same way.
    let complete = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["ref", "complete", "heads/x"])
        .output()
        .unwrap();
    ok(&complete, "complete the close");
    let reopen = || {
        prikk(&repo)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(["branch", "reopen", "heads/x"])
            .output()
            .unwrap()
    };
    cut(&reopen, "reopen x (to cut)");
    let again = reopen();
    let text = String::from_utf8_lossy(&again.stderr)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        !again.status.success() && text.contains(step),
        "reopen: {text}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// The sites that read **this exact ref's** name as already present, for a tag and a merge: a `tag create` of a tag whose own creation was cut, and a
/// `merge --into` a ref whose own creation was cut. The same text, from the same function.
#[test]
fn tag_create_and_merge_over_their_own_cut_publication_say_the_one_text_too() {
    let repo = unique_repo("p4fix-own-ref-tag-merge");
    std::fs::create_dir_all(&repo).unwrap();
    setup_with_main(&repo);
    let step = |name: &str| {
        format!(
            "run `prikk ref complete {name}` (it signs: it needs a maintainer key adopted here); a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again"
        )
    };
    let flat = |out: &std::process::Output| {
        String::from_utf8_lossy(&out.stderr)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let container = log_container_path(&repo);
    let before = std::fs::metadata(&container).map(|m| m.len()).unwrap();
    ok(
        &support::tag_create(&repo, "tags/t1", "heads/main"),
        "tag create (to cut)",
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(&container)
        .unwrap()
        .set_len(before)
        .unwrap();
    let again = support::tag_create(&repo, "tags/t1", "heads/main");
    let text = flat(&again);
    assert!(
        !again.status.success() && text.contains(&step("tags/t1")),
        "tag: {text}"
    );
    let complete = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["ref", "complete", "tags/t1"])
        .output()
        .unwrap();
    ok(&complete, "complete the tag");

    crash_branch_create(&repo, "heads/broken", "heads/main");
    let merged = prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args([
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &"0".repeat(64),
            "--into",
            "heads/broken",
            "--from",
            "heads/main",
        ])
        .output()
        .unwrap();
    let text = flat(&merged);
    assert!(
        !merged.status.success() && text.contains(&step("heads/broken")),
        "merge: {text}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}
