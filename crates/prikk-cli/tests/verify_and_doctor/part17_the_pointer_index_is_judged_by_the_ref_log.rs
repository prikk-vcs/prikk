//! 0.73.0 step 1, part 17: **the pointer index is judged by the ref log, and a rebuild that finds it damaged writes.**
//!
//! Before: `doctor --rebuild-pointer-index` printed *the pointer index already matches the log; nothing written* over a damaged **older** record of a ref (a record the
//! log's own newest state does not depend on), exit 0, and `verify` stayed red; an emptied pointer index read as an empty history (`log` printed `history: <empty>`,
//! `branch list` said there were no branches, `sync summary` wrote a file of no refs); and `bundle export` of a pointer cut to an earlier record of its ref's log wrote the
//! older state, exit 0. Now: a real run writes when a ref's state would change **or when the live slot holds a damaged record**, and the plan and the run say how many,
//! at which byte offset, and where the bytes are kept; *nothing is there* is an answer only where the ref log agrees; `bundle export` refuses a pointer that is an earlier
//! record of its ref's own log, with the way out of a damaged index.
//!
//! **What is run here, on the binary:** the rebuild over a damaged record in the first, a middle and the newest position, over several refs (a closed branch, a tag) with
//! three damaged records, over a record of a publication the ref log never confirmed, restored and rebuilt again, and twice in a row; every command the emptied index
//! misled, over both ways of emptying it; the empty new repository and the never-sealed branch, which answer as before; the export over a pointer behind its log, and over a
//! pointer ahead of it.
//!
//! **Perturb (each was removed at its place, and a test here went red; see the round's report):** the `damaged_records` term of `wrote`; the question put to the ref log on
//! the way to *none* in the single read and in the listing; the check in `bundle export`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

const PTR_A: &str = ".prikk/refs/containers/pointer-index-a.container";
const PTR_B: &str = ".prikk/refs/containers/pointer-index-b.container";
const GENERATION: &str = ".prikk/refs/containers/pointer-index-generation.log";
const LOG: &str = ".prikk/refs/containers/log-a.container";
const DAMAGED: &str = "ref pointer index has a damaged entry";
const WAY_OUT: &str = "prikk doctor --rebuild-pointer-index --plan-only";

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn len(repo: &Path, file: &str) -> u64 {
    std::fs::metadata(repo.join(file)).map_or(0, |meta| meta.len())
}

fn flip(repo: &Path, file: &str, offset: u64) {
    let path = repo.join(file);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[usize::try_from(offset).unwrap()] ^= 1;
    std::fs::write(path, bytes).unwrap();
}

fn truncate(repo: &Path, file: &str, to: u64) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(repo.join(file))
        .unwrap()
        .set_len(to)
        .unwrap();
}

/// A repository of `n` sealed generations on `heads/main`, and the length of the pointer index and of the ref log after each seal (`ends[k]` is where record `k`
/// ends in the pointer index; `log_ends[k]` likewise in the ref log).
struct Sealed {
    repo: PathBuf,
    ends: Vec<u64>,
    log_ends: Vec<u64>,
}

fn sealed(tag: &str, n: usize) -> Sealed {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    let mut sealed = Sealed {
        repo,
        ends: Vec::new(),
        log_ends: Vec::new(),
    };
    for generation in 1..=n {
        generate(&mut sealed, generation);
    }
    sealed
}

fn generate(sealed: &mut Sealed, generation: usize) {
    support::generation(
        &sealed.repo,
        "heads/main",
        &format!("g{generation}.txt"),
        format!("generation {generation}\n").as_bytes(),
        &format!("g{generation}"),
    );
    sealed.ends.push(len(&sealed.repo, PTR_A));
    sealed.log_ends.push(len(&sealed.repo, LOG));
}

/// The byte in the middle of the pointer-index record that ends at `ends[k]`.
fn middle_of(sealed: &Sealed, k: usize) -> u64 {
    let start = if k == 0 { 0 } else { sealed.ends[k - 1] };
    (start + sealed.ends[k]) / 2
}

fn start_of(sealed: &Sealed, k: usize) -> u64 {
    if k == 0 { 0 } else { sealed.ends[k - 1] }
}

fn block_ids(repo: &Path) -> Vec<String> {
    said(&run(repo, &["log"]))
        .lines()
        .filter_map(|line| line.strip_prefix("block ").map(str::to_string))
        .collect()
}

/// What a person types after a rebuild: the repository verifies, `log` lists what it listed, and the next change commits and seals.
fn assert_works_again(repo: &Path, blocks_before: usize) {
    let verify = support::verify(repo);
    assert_eq!(
        code(&verify),
        0,
        "verify after the rebuild:\n{}",
        said(&verify)
    );
    assert_eq!(
        block_ids(repo).len(),
        blocks_before,
        "the history is listed whole"
    );
    std::fs::write(repo.join("after.txt"), "after the rebuild\n").unwrap();
    support::ok(
        &support::commit(repo, "heads/main", "after"),
        "commit after the rebuild",
    );
    support::ok(&support::seal(repo, "heads/main"), "seal after the rebuild");
    assert_eq!(code(&support::verify(repo)), 0);
}

/// A refusal that names the way out of a damaged pointer index: the sentence of one, or (`worktree-status`, `diff`) the sentence of a pointer that is missing
/// while the ref log holds history, which ends with the same way out.
fn assert_refused_with_the_way_out(output: &Output, what: &str) {
    let text = said(output);
    assert_eq!(code(output), 1, "{what}:\n{text}");
    assert!(
        text.contains(DAMAGED) || text.contains("pointer is missing but ref-log history exists"),
        "{what}:\n{text}"
    );
    assert!(text.contains(WAY_OUT), "{what}:\n{text}");
}

// ---- 17.1: the rebuild over a damaged record ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_damaged_older_record_is_left_out_and_the_plan_and_the_run_say_so() {
    // the first, a middle and the newest record of three; the newest changed the ref's state before this part, the other two did not
    for k in 0..3 {
        let sealed = sealed(&format!("part17-damaged-record-{k}"), 3);
        let repo = &sealed.repo;
        let blocks = block_ids(repo).len();
        assert_eq!(blocks, 3);
        flip(repo, PTR_A, middle_of(&sealed, k));
        assert_ne!(
            code(&support::verify(repo)),
            0,
            "fixture: verify is red over record {k}"
        );
        assert_refused_with_the_way_out(&run(repo, &["log"]), "log over a damaged record");
        let offset = start_of(&sealed, k);

        let plan = run(repo, &["doctor", "--rebuild-pointer-index", "--plan-only"]);
        let text = said(&plan);
        assert_eq!(code(&plan), 0, "{text}");
        assert!(
            text.contains("1 damaged record(s) of the old pointer index"),
            "plan, record {k}:\n{text}"
        );
        assert!(
            text.contains(&format!("at byte offset {offset})")),
            "plan, record {k}:\n{text}"
        );
        assert!(
            text.contains("would be left out of the new index"),
            "plan, record {k}:\n{text}"
        );
        assert!(text.contains("recovery log"), "plan, record {k}:\n{text}");
        // the words about a block on no branch are said where a stopped publication's record can be the damaged one: the last of the slot
        assert_eq!(
            text.contains("is on no branch afterwards"),
            k == 2,
            "plan, record {k}:\n{text}"
        );
        assert!(
            text.contains("plan only -- nothing written"),
            "plan, record {k}:\n{text}"
        );
        assert!(
            !text.contains("already matches the log"),
            "plan, record {k}:\n{text}"
        );
        assert_ne!(code(&support::verify(repo)), 0, "a plan writes nothing");

        let real = run(repo, &["doctor", "--rebuild-pointer-index"]);
        let text = said(&real);
        assert_eq!(code(&real), 0, "{text}");
        assert!(
            text.contains("1 damaged record(s) of the old pointer index"),
            "run, record {k}:\n{text}"
        );
        assert!(
            text.contains(&format!("at byte offset {offset})")),
            "run, record {k}:\n{text}"
        );
        assert!(
            text.contains("are left out of the new index"),
            "run, record {k}:\n{text}"
        );
        assert!(
            text.contains("pointer index rebuilt"),
            "run, record {k}:\n{text}"
        );
        assert!(
            !text.contains("already matches the log"),
            "run, record {k}:\n{text}"
        );
        assert_works_again(repo, blocks);
        let _ = std::fs::remove_dir_all(repo);
    }
}

#[test]
fn a_rebuild_run_twice_says_the_second_time_that_nothing_is_written() {
    let sealed = sealed("part17-twice", 3);
    let repo = &sealed.repo;
    flip(repo, PTR_A, middle_of(&sealed, 1));
    support::ok(
        &run(repo, &["doctor", "--rebuild-pointer-index"]),
        "first rebuild",
    );
    assert_eq!(
        code(&support::verify(repo)),
        0,
        "the first rebuild made the index sound"
    );
    let slots = (
        std::fs::read(repo.join(PTR_A)).unwrap(),
        std::fs::read(repo.join(PTR_B)).unwrap(),
    );
    let generation = std::fs::read(repo.join(GENERATION)).unwrap();
    let second = run(repo, &["doctor", "--rebuild-pointer-index"]);
    let text = said(&second);
    assert_eq!(code(&second), 0, "{text}");
    assert!(
        text.contains("pointer index already matches the log; nothing written"),
        "{text}"
    );
    assert!(!text.contains("damaged record"), "{text}");
    assert_eq!(
        slots,
        (
            std::fs::read(repo.join(PTR_A)).unwrap(),
            std::fs::read(repo.join(PTR_B)).unwrap()
        ),
        "the second rebuild wrote no slot"
    );
    assert_eq!(
        generation,
        std::fs::read(repo.join(GENERATION)).unwrap(),
        "and no generation record"
    );
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_sound_index_is_still_said_to_match_the_log() {
    let sealed = sealed("part17-sound", 2);
    let repo = &sealed.repo;
    for args in [
        &["doctor", "--rebuild-pointer-index", "--plan-only"][..],
        &["doctor", "--rebuild-pointer-index"][..],
    ] {
        let output = run(repo, args);
        let text = said(&output);
        assert_eq!(code(&output), 0, "{text}");
        assert!(
            text.contains("pointer index already matches the log; nothing written")
                || text.contains("plan only -- nothing written"),
            "{text}"
        );
        assert!(!text.contains("damaged record"), "{text}");
    }
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn damaged_records_of_two_refs_and_a_tag_among_a_closed_branch_are_all_left_out() {
    let sealed = sealed("part17-several-refs", 3);
    let repo = sealed.repo.clone();
    let main_end = len(&repo, PTR_A);
    support::ok(
        &support::branch_create(&repo, "heads/topic", "heads/main"),
        "branch create",
    );
    let topic_end = len(&repo, PTR_A);
    support::ok(
        &support::tag_create(&repo, "tags/v1", "heads/main"),
        "tag create",
    );
    let tag_end = len(&repo, PTR_A);
    support::ok(&support::branch_close(&repo, "heads/topic"), "branch close");
    let blocks = block_ids(&repo).len();
    let listed = (
        said(&run(&repo, &["branch", "list"])),
        said(&run(&repo, &["tag", "list"])),
    );
    assert!(listed.1.contains("tags/v1"), "{}", listed.1);
    // heads/main's first record, heads/topic's creation (older than its closing) and the tag's one record
    flip(&repo, PTR_A, middle_of(&sealed, 0));
    flip(&repo, PTR_A, (main_end + topic_end) / 2);
    flip(&repo, PTR_A, (topic_end + tag_end) / 2);
    assert_ne!(code(&support::verify(&repo)), 0);
    let plan = run(&repo, &["doctor", "--rebuild-pointer-index", "--plan-only"]);
    let text = said(&plan);
    assert!(
        text.contains("3 damaged record(s) of the old pointer index"),
        "{text}"
    );
    assert!(text.contains("at byte offset 0, "), "{text}");
    let real = run(&repo, &["doctor", "--rebuild-pointer-index"]);
    assert_eq!(code(&real), 0, "{}", said(&real));
    assert!(
        said(&real).contains("3 damaged record(s)"),
        "{}",
        said(&real)
    );
    assert_eq!(
        code(&support::verify(&repo)),
        0,
        "{}",
        said(&support::verify(&repo))
    );
    assert_eq!(block_ids(&repo).len(), blocks);
    assert_eq!(
        (
            said(&run(&repo, &["branch", "list"])),
            said(&run(&repo, &["tag", "list"]))
        ),
        listed,
        "the branches (the closed one too) and the tag list as before the damage"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_damaged_record_of_a_publication_the_ref_log_never_confirmed_is_left_out_and_its_block_stays_reachable_by_extract()
 {
    let sealed = sealed("part17-unconfirmed", 3);
    let repo = &sealed.repo;
    let newest = block_ids(repo).remove(0);
    // the third publication reached the pointer index and not the ref log
    truncate(repo, LOG, sealed.log_ends[1]);
    assert_eq!(
        code(&support::verify(repo)),
        1,
        "fixture: the pointer leads the log"
    );
    flip(repo, PTR_A, middle_of(&sealed, 2));

    let plan = run(repo, &["doctor", "--rebuild-pointer-index", "--plan-only"]);
    let text = said(&plan);
    assert_eq!(code(&plan), 0, "{text}");
    assert!(
        text.contains("1 damaged record(s) of the old pointer index"),
        "{text}"
    );
    assert!(
        text.contains("reached by nothing"),
        "the plan says what a person then sees:\n{text}"
    );
    assert!(text.contains("prikk extract --ref"), "{text}");
    assert!(text.contains("prikk branch switch <branch>"), "{text}");
    let real = run(repo, &["doctor", "--rebuild-pointer-index"]);
    assert_eq!(code(&real), 0, "{}", said(&real));
    let verify = support::verify(repo);
    assert_eq!(code(&verify), 0, "{}", said(&verify));
    assert!(
        said(&verify).contains("is reached by nothing in this repository"),
        "{}",
        said(&verify)
    );
    assert_eq!(
        block_ids(repo).len(),
        2,
        "the history is the two the log confirmed"
    );
    // `seal` does not finish it: the work was sealed, and the queue holds nothing
    let seal = support::seal(repo, "heads/main");
    assert_eq!(code(&seal), 1, "{}", said(&seal));
    assert!(
        said(&seal).contains("no patch records to seal"),
        "{}",
        said(&seal)
    );
    // the block's files are written by `extract`
    let out = repo.with_file_name(format!(
        "{}-lost-block",
        repo.file_name().unwrap().to_string_lossy()
    ));
    let extract = run(repo, &["extract", "--ref", &newest, out.to_str().unwrap()]);
    assert_eq!(code(&extract), 0, "{}", said(&extract));
    assert!(out.join("g3.txt").is_file());
    let _ = std::fs::remove_dir_all(&out);
    // the worktree was written from the lost block: `commit` says so, the advice it gives is `branch switch`, and after it the repository goes on
    std::fs::write(repo.join("after.txt"), "x\n").unwrap();
    let commit = support::commit(repo, "heads/main", "after");
    assert_eq!(code(&commit), 1, "{}", said(&commit));
    assert!(
        said(&commit).contains("prikk branch switch heads/main"),
        "{}",
        said(&commit)
    );
    let switch = run(repo, &["branch", "switch", "heads/main"]);
    assert_eq!(code(&switch), 0, "{}", said(&switch));
    assert!(
        said(&switch).contains("files deleted: 1"),
        "{}",
        said(&switch)
    );
    std::fs::write(repo.join("after.txt"), "x\n").unwrap();
    support::ok(&support::commit(repo, "heads/main", "after"), "commit");
    support::ok(&support::seal(repo, "heads/main"), "seal");
    assert_eq!(code(&support::verify(repo)), 0);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn the_save_of_a_rebuild_over_a_damaged_record_is_restored_and_rebuilt_again() {
    let sealed = sealed("part17-restore", 3);
    let repo = &sealed.repo;
    flip(repo, PTR_A, middle_of(&sealed, 1));
    let before_rebuild = std::fs::read(repo.join(PTR_A)).unwrap();
    support::ok(
        &run(repo, &["doctor", "--rebuild-pointer-index"]),
        "rebuild",
    );
    assert_eq!(code(&support::verify(repo)), 0);
    let listing = said(&run(repo, &["doctor", "--recovery-list"]));
    let id = listing
        .lines()
        .find_map(|line| {
            line.strip_prefix("run ")
                .and_then(|rest| rest.split(':').next())
        })
        .unwrap_or_else(|| panic!("a run in the listing:\n{listing}"))
        .to_string();
    let restore = run(repo, &["doctor", "--recovery-restore", &id]);
    assert_eq!(code(&restore), 0, "{}", said(&restore));
    assert_eq!(
        std::fs::read(repo.join(PTR_A)).unwrap(),
        before_rebuild,
        "the damaged slot is as it was"
    );
    assert_ne!(code(&support::verify(repo)), 0, "the damage is back");
    // and forth again
    let again = run(repo, &["doctor", "--rebuild-pointer-index"]);
    assert_eq!(code(&again), 0, "{}", said(&again));
    assert!(
        said(&again).contains("1 damaged record(s)"),
        "{}",
        said(&again)
    );
    assert_works_again(repo, 3);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn after_a_compaction_any_record_may_be_a_stopped_publications_and_the_plan_says_so() {
    let sealed = sealed("part17-compacted", 3);
    let repo = &sealed.repo;
    support::ok(
        &support::branch_create(repo, "heads/topic", "heads/main"),
        "branch create",
    );
    support::ok(
        &support::tag_create(repo, "tags/v1", "heads/main"),
        "tag create",
    );
    support::ok(
        &run(repo, &["compact", "--pointer-index"]),
        "compact --pointer-index",
    );
    // the compaction wrote the records in the order of the refs: the first record is no ref's last
    flip(repo, PTR_B, 40);
    let plan = run(repo, &["doctor", "--rebuild-pointer-index", "--plan-only"]);
    let text = said(&plan);
    assert_eq!(code(&plan), 0, "{text}");
    assert!(
        text.contains("1 damaged record(s) of the old pointer index (at byte offset 0)"),
        "{text}"
    );
    assert!(text.contains("is on no branch afterwards"), "{text}");
    support::ok(
        &run(repo, &["doctor", "--rebuild-pointer-index"]),
        "rebuild",
    );
    assert_eq!(code(&support::verify(repo)), 0);
    let _ = std::fs::remove_dir_all(repo);
}

// ---- 17.2: an emptied index is not an empty history -----------------------------------------------------------------------------------------------------------

fn emptied_both_slots(tag: &str) -> PathBuf {
    let sealed = sealed(tag, 3);
    std::fs::write(sealed.repo.join(PTR_A), b"").unwrap();
    std::fs::write(sealed.repo.join(PTR_B), b"").unwrap();
    sealed.repo
}

fn live_slot_cut_to_nothing(tag: &str) -> PathBuf {
    let sealed = sealed(tag, 3);
    truncate(&sealed.repo, PTR_A, 0);
    sealed.repo
}

#[test]
fn an_emptied_pointer_index_is_not_read_as_an_empty_history() {
    for (way, repo) in [
        (
            "both slot files emptied",
            emptied_both_slots("part17-emptied-both"),
        ),
        (
            "the live slot cut to nothing",
            live_slot_cut_to_nothing("part17-emptied-live"),
        ),
    ] {
        let summary = repo.join("summary.bin");
        let have = repo.join("have.bin");
        let summary_arg = summary.to_str().unwrap();
        let have_arg = have.to_str().unwrap();
        let commands: Vec<Vec<&str>> = vec![
            vec!["log"],
            vec!["log", "--ref", "heads/main"],
            vec!["branch", "list"],
            vec!["tag", "list"],
            vec!["status"],
            vec!["sync", "summary", "--output", summary_arg],
            vec!["sync", "have", "heads/main", "--output", have_arg],
            vec!["worktree-status"],
            vec!["diff"],
            vec!["tree"],
        ];
        for args in commands {
            let output = run(&repo, &args);
            assert_refused_with_the_way_out(&output, &format!("{way}: prikk {}", args.join(" ")));
        }
        assert_refused_with_the_way_out(
            &support::tag_create(&repo, "tags/v9", "heads/main"),
            &format!("{way}: tag create --target"),
        );
        assert!(
            !summary.exists(),
            "{way}: sync summary wrote a file of no refs"
        );
        assert!(!have.exists(), "{way}: sync have wrote an empty list");
        assert_ne!(code(&support::verify(&repo)), 0, "{way}: verify is red");
        // the way out the sentence names works, and the history is whole again
        let plan = run(&repo, &["doctor", "--rebuild-pointer-index", "--plan-only"]);
        assert_eq!(code(&plan), 0, "{way}: {}", said(&plan));
        support::ok(
            &run(&repo, &["doctor", "--rebuild-pointer-index"]),
            "rebuild",
        );
        assert_works_again(&repo, 3);
        let _ = std::fs::remove_dir_all(&repo);
    }
}

#[test]
fn an_empty_new_repository_and_a_branch_never_sealed_answer_as_they_did() {
    let repo = support::unique_repo("part17-new-repository");
    support::init(&repo);
    let log = run(&repo, &["log"]);
    assert_eq!(code(&log), 0, "{}", said(&log));
    assert!(said(&log).contains("ref: heads/main"), "{}", said(&log));
    let branches = run(&repo, &["branch", "list"]);
    assert_eq!(code(&branches), 0);
    assert!(
        said(&branches).contains("no branches"),
        "{}",
        said(&branches)
    );
    let tags = run(&repo, &["tag", "list"]);
    assert_eq!(code(&tags), 0, "{}", said(&tags));
    let status = run(&repo, &["status"]);
    assert_eq!(code(&status), 0, "{}", said(&status));
    let summary = repo.join("summary.bin");
    let output = run(
        &repo,
        &["sync", "summary", "--output", summary.to_str().unwrap()],
    );
    assert_eq!(code(&output), 0, "{}", said(&output));
    assert!(said(&output).contains("refs: 0"), "{}", said(&output));
    assert_eq!(code(&support::verify(&repo)), 0);

    // a branch of a repository with history that was never sealed is not published, and says so as it did
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "a");
    for args in [
        &["log", "--ref", "heads/work"][..],
        &[
            "bundle",
            "export",
            "--ref",
            "heads/work",
            "--output",
            "w.pbundle",
        ][..],
        &["branch", "switch", "heads/work"][..],
    ] {
        let output = run(&repo, args);
        assert_eq!(code(&output), 1, "{}", said(&output));
        assert!(
            said(&output).contains("heads/work does not exist"),
            "{}",
            said(&output)
        );
        assert!(!said(&output).contains(DAMAGED), "{}", said(&output));
    }
    let branches = said(&run(&repo, &["branch", "list"]));
    assert!(
        branches.contains("heads/main") && !branches.contains("heads/work"),
        "{branches}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

// ---- 17.3: a bundle of a pointer behind its log ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_bundle_of_a_pointer_that_is_an_earlier_record_of_its_own_log_is_refused() {
    let sealed = sealed("part17-export-behind", 3);
    let repo = &sealed.repo;
    let newest = block_ids(repo).remove(0);
    truncate(repo, PTR_A, sealed.ends[1]);
    let out = repo.join("old.pbundle");
    let export = run(
        repo,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            out.to_str().unwrap(),
        ],
    );
    let text = said(&export);
    assert_ne!(code(&export), 0, "{text}");
    assert!(
        text.contains("the ref log is ahead of the pointer index for heads/main"),
        "{text}"
    );
    assert!(text.contains(WAY_OUT), "{text}");
    assert!(!out.exists(), "a refusal writes no bundle");
    // the same way out, and then the bundle is the newest state
    support::ok(
        &run(repo, &["doctor", "--rebuild-pointer-index"]),
        "rebuild",
    );
    let export = run(
        repo,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code(&export), 0, "{}", said(&export));
    assert!(
        said(&export).contains(&format!("tip block: {newest}")),
        "{}",
        said(&export)
    );
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_bundle_of_a_pointer_that_leads_its_log_is_made_as_it_always_was() {
    let sealed = sealed("part17-export-ahead", 3);
    let repo = &sealed.repo;
    let newest = block_ids(repo).remove(0);
    truncate(repo, LOG, sealed.log_ends[1]);
    assert_eq!(
        code(&support::verify(repo)),
        1,
        "fixture: the pointer leads the log"
    );
    let out = repo.join("lead.pbundle");
    let export = run(
        repo,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code(&export), 0, "{}", said(&export));
    assert!(
        said(&export).contains(&format!("tip block: {newest}")),
        "{}",
        said(&export)
    );
    let _ = std::fs::remove_dir_all(repo);
}

// ---- 17.4 (round 3): an archive of a pointer the ref log contradicts -------------------------------------------------------------------------------------------

/// What `archive export` said over each of these was `exported …`, exit 0, an archive that `archive verify` called `reference closure sound: false` and that
/// `archive import --adopt` refused. It refuses now, before it writes, over every ref `verify` calls failed, and names the way out `verify` names.
#[test]
fn an_archive_of_a_pointer_the_log_contradicts_is_refused_before_it_is_written_and_works_after_the_rebuild()
 {
    type Damage = (&'static str, fn(&Sealed));
    let damages: [Damage; 6] = [
        ("both slots emptied", |sealed| {
            std::fs::write(sealed.repo.join(PTR_A), b"").unwrap();
            std::fs::write(sealed.repo.join(PTR_B), b"").unwrap();
        }),
        ("live slot emptied", |sealed| {
            truncate(&sealed.repo, PTR_A, 0)
        }),
        ("live slot file gone", |sealed| {
            std::fs::remove_file(sealed.repo.join(PTR_A)).unwrap();
        }),
        ("cut one record back", |sealed| {
            truncate(&sealed.repo, PTR_A, sealed.ends[2]);
        }),
        ("cut two records back", |sealed| {
            truncate(&sealed.repo, PTR_A, sealed.ends[1]);
        }),
        ("cut three records back", |sealed| {
            truncate(&sealed.repo, PTR_A, sealed.ends[0]);
        }),
    ];
    for (way, damage) in damages {
        let tag = format!("part17r3-archive-{}", way.replace(' ', "-"));
        let sealed = sealed(&tag, 4);
        let repo = &sealed.repo;
        let newest = block_ids(repo).remove(0);
        damage(&sealed);
        assert_eq!(code(&support::verify(repo)), 1, "{way}: fixture is damage");
        let archive = repo.join("backup.prepo");
        let export = run(repo, &["archive", "export", archive.to_str().unwrap()]);
        let text = said(&export);
        // one record back is the log leading the pointer: refused before this round too, by the issue, in its own words
        assert_eq!(code(&export), 1, "{way}: {text}");
        assert!(text.contains("export refuses"), "{way}: {text}");
        assert!(text.contains("ref heads/main"), "{way}: {text}");
        if way != "cut one record back" {
            assert!(text.contains(WAY_OUT), "{way}: {text}");
        }
        assert!(!archive.exists(), "{way}: a refusal writes no archive");
        // the way out, and then the archive is whole, verifies, and a new repository adopts it
        support::ok(
            &run(repo, &["doctor", "--rebuild-pointer-index"]),
            "rebuild",
        );
        assert_eq!(
            code(&support::verify(repo)),
            0,
            "{way}: verify after the rebuild"
        );
        let export = run(repo, &["archive", "export", archive.to_str().unwrap()]);
        assert_eq!(code(&export), 0, "{way}: {}", said(&export));
        let verified = run(repo, &["archive", "verify", archive.to_str().unwrap()]);
        assert_eq!(code(&verified), 0, "{way}: {}", said(&verified));
        assert!(
            said(&verified).contains("reference closure sound: true"),
            "{way}: {}",
            said(&verified)
        );
        let fresh = support::unique_repo(&format!("{tag}-new"));
        support::init(&fresh);
        support::trust_maintainer(&fresh);
        let import = run(
            &fresh,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
        );
        assert_eq!(code(&import), 0, "{way}: {}", said(&import));
        assert_eq!(
            code(&support::verify(&fresh)),
            0,
            "{way}: the new repository"
        );
        assert!(
            block_ids(&fresh).contains(&newest),
            "{way}: the new repository holds the newest block"
        );
        let _ = std::fs::remove_dir_all(repo);
        let _ = std::fs::remove_dir_all(&fresh);
    }
}

#[test]
fn an_archive_of_a_sound_repository_is_made_as_it_was() {
    let sealed = sealed("part17r3-archive-sound", 3);
    let repo = &sealed.repo;
    let archive = repo.join("sound.prepo");
    let export = run(repo, &["archive", "export", archive.to_str().unwrap()]);
    assert_eq!(code(&export), 0, "{}", said(&export));
    let _ = std::fs::remove_dir_all(repo);
}
