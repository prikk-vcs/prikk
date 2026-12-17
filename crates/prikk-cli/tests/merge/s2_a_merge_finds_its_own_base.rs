//! 0.68.0 Series 2 (M1): **a merge finds its own base.** `--baseline-block` is optional for `merge`, `merge-plan` and `merge-evidence`: left out,
//! prikk uses the newest block both branches reach and says which; it refuses, before anything is written, when the branches share no block or
//! share more than one newest block (a criss-cross history), naming each. Given, nothing is different.
//!
//! Each case builds its history with ordinary commands (`commit`, `seal`, `branch create`, `merge`, `bundle`), and writes nothing path-shaped
//! except the bundle file of the unrelated case, whose path is built with `Path::join`; no case is platform-gated.
//!
//! The cases: 1 two branches from one block; 2 the same block given; 3 merging a branch in again (the *arch-merge3* row); 4 a criss-cross
//! history; 5 unrelated histories; 6 one tip reaches the other; 7 `verify` and `doctor` read the recorded baseline.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_object::{BlockPayload, ObjectId, ObjectType, RefStatePayload};
use prikk_store::{FileObjectStore, ObjectReader, RefStore, RepositoryLayout};

use crate::support;

/// The words a computed baseline carries on the `baseline block:` line.
const NEWEST: &str = "the newest block both branches reach";

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn ok(repo: &Path, args: &[&str]) -> Output {
    let out = run(repo, args);
    support::ok(&out, &args.join(" "));
    out
}

fn out_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn err_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// A branch's blocks, newest first.
fn blocks(repo: &Path, name: &str) -> Vec<String> {
    let log = run(repo, &["log", "--ref", name, "--format", "json"]);
    support::json::parse(&out_of(&log))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

fn tip(repo: &Path, name: &str) -> String {
    blocks(repo, name)[0].clone()
}

/// The baseline the tip of `name` records (`None` for a block that is not a merge).
fn recorded_baseline(repo: &Path, name: &str) -> Option<String> {
    let layout = RepositoryLayout::open(repo.to_path_buf()).unwrap();
    let object_store = FileObjectStore::new(layout.clone());
    let ref_state_id = RefStore::new(layout)
        .read_current_ref_state_id(name)
        .unwrap()
        .unwrap();
    let ref_state = object_store
        .read_typed(ref_state_id, ObjectType::RefState)
        .unwrap()
        .unwrap();
    let target =
        RefStatePayload::decode_canonical(&ref_state.canonical_payload, ref_state.schema_version)
            .unwrap()
            .target_object_id;
    let block = object_store
        .read_typed(target, ObjectType::Block)
        .unwrap()
        .unwrap();
    BlockPayload::decode_canonical(&block.canonical_payload)
        .unwrap()
        .merge_baseline_block_id
        .map(|id: ObjectId| id.to_string())
}

/// Write `file`, commit it onto the current branch and seal it.
fn seal_file(repo: &Path, file: &str, message: &str) {
    std::fs::write(repo.join(file), format!("{message}\n")).unwrap();
    ok(repo, &["commit", "-m", message]);
    ok(repo, &["seal", "--allow-no-audit"]);
}

/// A repository with one sealed block, `base`, on `heads/main`, and one branch per name in `names`, each cut there and each given one more block of its
/// own (`<name>.txt`). `heads/main` is left as the current branch.
fn lines(tag: &str, names: &[&str]) -> (PathBuf, String) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    seal_file(&repo, "base.txt", "base");
    // The base is not the root: a search that took the oldest shared block would not find it.
    seal_file(&repo, "base2.txt", "base two");
    let base = tip(&repo, "heads/main");
    for name in names {
        ok(
            &repo,
            &[
                "branch",
                "create",
                &format!("heads/{name}"),
                "--from",
                &base,
            ],
        );
    }
    for name in names {
        ok(&repo, &["branch", "switch", &format!("heads/{name}")]);
        seal_file(&repo, &format!("{name}.txt"), &format!("{name} moves on"));
    }
    ok(&repo, &["branch", "switch", &format!("heads/{}", names[0])]);
    (repo, base)
}

/// `merge --into <into> --from <from>`, with `--baseline-block` only when `baseline` is given.
fn merge(repo: &Path, baseline: Option<&str>, into: &str, from: &str) -> Output {
    let mut args = vec!["merge", "--allow-no-audit"];
    if let Some(baseline) = baseline {
        args.extend(["--baseline-block", baseline]);
    }
    args.extend(["--into", into, "--from", from]);
    run(repo, &args)
}

/// `merge-plan` or `merge-evidence` between two refs, with `--baseline-block` only when `baseline` is given.
fn read_only(
    repo: &Path,
    command: &str,
    baseline: Option<&str>,
    left: &str,
    right: &str,
) -> Output {
    let mut args = vec![command];
    if let Some(baseline) = baseline {
        args.extend(["--baseline-block", baseline]);
    }
    args.extend(["--left-ref", left, "--right-ref", right]);
    run(repo, &args)
}

fn computed_line(base: &str) -> String {
    format!("baseline block: {base}, {NEWEST}\n")
}

fn given_line(base: &str) -> String {
    format!("baseline block: {base}\n")
}

fn verify_clean(repo: &Path) {
    let out = ok(repo, &["verify"]);
    assert!(
        out_of(&out).contains("merge-baseline divergences: 0"),
        "{}",
        out_of(&out)
    );
}

/// **Case 1.** Two branches cut from one block: `merge-plan`, `merge-evidence` and `merge` without the flag print the computed base and say which
/// it is; the merge seals, `verify` passes, and the merge block records that block as its baseline. `merge-plan --format json` carries it in
/// `baseline_block_id`, with no other field new.
#[test]
fn two_branches_from_one_block_find_that_block() {
    let (repo, base) = lines("s2-case1", &["b0", "b1"]);

    let plan = ok(
        &repo,
        &[
            "merge-plan",
            "--left-ref",
            "heads/b0",
            "--right-ref",
            "heads/b1",
        ],
    );
    assert!(
        out_of(&plan).contains(&computed_line(&base)),
        "{}",
        out_of(&plan)
    );
    let evidence = read_only(&repo, "merge-evidence", None, "heads/b0", "heads/b1");
    support::ok(&evidence, "merge-evidence without the flag");
    assert!(
        out_of(&evidence).contains(&computed_line(&base)),
        "{}",
        out_of(&evidence)
    );

    let json = ok(
        &repo,
        &[
            "merge-plan",
            "--format",
            "json",
            "--left-ref",
            "heads/b0",
            "--right-ref",
            "heads/b1",
        ],
    );
    let document = support::json::parse(&out_of(&json));
    assert_eq!(document.get("baseline_block_id").as_str(), base);

    let merged = merge(&repo, None, "heads/b0", "heads/b1");
    support::ok(&merged, "merge without the flag");
    let said = out_of(&merged);
    assert!(
        said.starts_with("merged heads/b1 into heads/b0\n"),
        "{said}"
    );
    assert!(said.contains(&computed_line(&base)), "{said}");
    assert_eq!(recorded_baseline(&repo, "heads/b0"), Some(base));
    verify_clean(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 2.** The same block given: nothing is different. The two read-only commands print the same bytes as without the flag, but for the words
/// a computed base adds; `merge` prints the line it always printed, and records the same block.
#[test]
fn the_same_block_given_changes_nothing() {
    let (repo, base) = lines("s2-case2", &["b0", "b1"]);

    for command in ["merge-plan", "merge-evidence"] {
        let found = out_of(&read_only(&repo, command, None, "heads/b0", "heads/b1"));
        let given = out_of(&read_only(
            &repo,
            command,
            Some(&base),
            "heads/b0",
            "heads/b1",
        ));
        assert!(given.contains(&given_line(&base)), "{command}: {given}");
        assert!(!given.contains(NEWEST), "{command}: {given}");
        assert_eq!(
            given,
            found.replace(&format!(", {NEWEST}"), ""),
            "{command}: given and found differ by more than the words"
        );
    }

    let merged = merge(&repo, Some(&base), "heads/b0", "heads/b1");
    support::ok(&merged, "merge with the flag");
    let said = out_of(&merged);
    assert!(said.contains(&given_line(&base)), "{said}");
    assert!(!said.contains(NEWEST), "{said}");
    assert_eq!(recorded_baseline(&repo, "heads/b0"), Some(base));
    verify_clean(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

/// The history of case 3: `b2` merged into `b0`, then `b3` merged into `b2`. Returns the repository, the base the branches were cut from, and `b2`'s tip at the
/// first merge.
fn case3_history(tag: &str) -> (PathBuf, String, String) {
    let (repo, base) = lines(tag, &["b0", "b1", "b2", "b3"]);
    support::ok(&merge(&repo, None, "heads/b0", "heads/b2"), "b2 into b0");
    let earlier_b2 = tip(&repo, "heads/b2");
    support::ok(&merge(&repo, None, "heads/b2", "heads/b3"), "b3 into b2");
    (repo, base, earlier_b2)
}

fn tree_has_each_once(repo: &Path, files: &[&str]) {
    let tree = out_of(&ok(repo, &["tree", "--ref", "heads/b0"]));
    for file in files {
        assert_eq!(tree.matches(file).count(), 1, "{file}: {tree}");
    }
}

/// **Case 3.** *Merging a branch in again* (`arch-merge3.txt`): `b2` into `b0`, `b3` into `b2`, then `b2` into `b0` again. From the computed base, `b2`'s tip at the
/// earlier merge, it seals, and `verify` passes.
#[test]
fn merging_a_branch_in_again_finds_the_tip_already_merged() {
    let (repo, _base, earlier_b2) = case3_history("s2-case3");
    let again = merge(&repo, None, "heads/b0", "heads/b2");
    support::ok(&again, "b2 into b0 again, from the computed base");
    assert!(
        out_of(&again).contains(&computed_line(&earlier_b2)),
        "{}",
        out_of(&again)
    );
    assert_eq!(recorded_baseline(&repo, "heads/b0"), Some(earlier_b2));
    verify_clean(&repo);
    tree_has_each_once(&repo, &["b2.txt", "b3.txt"]);
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 3, from the base that merged `b2` the first time.** Before 0.69.0 Series 3 the second merge was refused as a conflict (`b2`'s first patch, which `b0` already holds, was
/// offered again); **now that patch is shared, part of the baseline the proof starts from, and applied once**: the merge goes through, names the shared patch, adopts `b3`'s
/// patch only, and records the base it was given.
#[test]
fn merging_a_branch_in_again_from_the_old_base_applies_the_shared_patch_once() {
    let (repo, base, _earlier_b2) = case3_history("s2-case3-old-base");
    let old_base = merge(&repo, Some(&base), "heads/b0", "heads/b2");
    support::ok(
        &old_base,
        "b2 into b0 again, from the base that merged it the first time",
    );
    let said = out_of(&old_base);
    assert!(said.contains("adopted patches: 1\n"), "{said}");
    assert!(
        said.contains("shared patches: 1, held by both branches since the baseline"),
        "{said}"
    );
    assert_eq!(recorded_baseline(&repo, "heads/b0"), Some(base));
    verify_clean(&repo);
    tree_has_each_once(&repo, &["b2.txt", "b3.txt"]);
    let _ = std::fs::remove_dir_all(&repo);
}

/// The history of case 4: `b1` merged into `b0`, and `b0`'s earlier tip merged into `b1`'s copy. The two tips (`heads/b0`, `heads/b1c`) share two newest blocks, each
/// branch's own block before its merge. Returns the repository and the two blocks, in the order `b0`, `b1`.
fn criss_cross(tag: &str) -> (PathBuf, String, String) {
    let (repo, _base) = lines(tag, &["b0", "b1"]);
    let b0_old = tip(&repo, "heads/b0");
    let b1_old = tip(&repo, "heads/b1");
    ok(
        &repo,
        &["branch", "create", "heads/b0c", "--from", "heads/b0"],
    );
    ok(
        &repo,
        &["branch", "create", "heads/b1c", "--from", "heads/b1"],
    );
    support::ok(&merge(&repo, None, "heads/b0", "heads/b1"), "b1 into b0");
    support::ok(
        &merge(&repo, None, "heads/b1c", "heads/b0c"),
        "b0c into b1c",
    );
    (repo, b0_old, b1_old)
}

/// **Case 4.** A criss-cross history whose two tips hold the same work (each already holds what the other brought): since 0.69.0 Series 3 the three commands judge it
/// instead of refusing it. The plan and the evidence say the merge has nothing to adopt and name the shared patch; `merge` refuses for that reason (a state of the two
/// refs, not damage), in both directions, and writes nothing.
#[test]
fn a_criss_cross_that_holds_the_same_work_has_nothing_to_adopt() {
    let (repo, b0_old, b1_old) = criss_cross("s2-case4");
    let before = support::store_bytes(&repo);
    for (into, from) in [("heads/b0", "heads/b1c"), ("heads/b1c", "heads/b0")] {
        for command in ["merge-plan", "merge-evidence"] {
            let judged = read_only(&repo, command, None, into, from);
            support::ok(&judged, command);
            let said = out_of(&judged);
            assert!(
                said.contains("one of 2 newest blocks both branches reach: the merge is proven from this one (1 tried, in block id order)")
                    && said.contains("shared patches: 1, held by both branches since the baseline")
                    && (said.contains(&b0_old) || said.contains(&b1_old)),
                "{command} {into}: {said}"
            );
            if command == "merge-plan" {
                assert!(
                    said.contains("action: nothing to merge: the right side holds no patch the left lacks since the baseline"),
                    "{said}"
                );
            }
        }
        let refused = merge(&repo, None, into, from);
        assert_eq!(refused.status.code(), Some(1), "{}", err_of(&refused));
        assert!(
            err_of(&refused).contains("has no patches to adopt since baseline")
                && err_of(&refused).contains("already holds the 1 patch(es)"),
            "{}",
            err_of(&refused)
        );
    }
    assert_eq!(
        support::store_bytes(&repo),
        before,
        "a read or a refusal wrote"
    );
    verify_clean(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 4, with later work on both tips.** Each carries on (`x0.txt`, `x1.txt`) after the criss-cross: the merge goes through from the first newest block in id order,
/// says which, adopts `x1`'s patch only (the patch both hold is applied once, never adopted again), and records that block as its baseline. Every file is in the tree once,
/// and `verify` and `doctor` are clean.
#[test]
fn a_criss_cross_with_later_work_on_both_sides_merges_and_applies_the_shared_patch_once() {
    let (repo, b0_old, b1_old) = criss_cross("s3-criss-cross-later-work");
    ok(&repo, &["branch", "switch", "heads/b0"]);
    seal_file(&repo, "x0.txt", "b0 goes on");
    ok(&repo, &["branch", "switch", "heads/b1c"]);
    seal_file(&repo, "x1.txt", "b1c goes on");
    ok(&repo, &["branch", "switch", "heads/b0"]);

    let mut ids = [b0_old, b1_old];
    ids.sort();
    let [first, _] = ids;
    let plan = read_only(&repo, "merge-plan", None, "heads/b0", "heads/b1c");
    support::ok(&plan, "merge-plan");
    assert!(
        out_of(&plan).contains(&format!(
            "baseline block: {first}, one of 2 newest blocks both branches reach: the merge is proven from this one (1 tried, in block id order)\n"
        )) && out_of(&plan).contains("shared patches: 1, held by both branches since the baseline")
            && out_of(&plan).contains("action: review the evidence, then run 'prikk merge' to execute"),
        "{}",
        out_of(&plan)
    );

    let merged = merge(&repo, None, "heads/b0", "heads/b1c");
    support::ok(&merged, "the criss-cross merge");
    let said = out_of(&merged);
    assert!(
        said.contains("adopted patches: 1\n")
            && said.contains("shared patches: 1, held by both branches since the baseline"),
        "{said}"
    );
    assert_eq!(recorded_baseline(&repo, "heads/b0"), Some(first));
    verify_clean(&repo);
    let tree = out_of(&ok(&repo, &["tree", "--ref", "heads/b0"]));
    for file in ["b0.txt", "b1.txt", "x0.txt", "x1.txt"] {
        assert_eq!(tree.matches(file).count(), 1, "{file}: {tree}");
    }
    let doctor = run(&repo, &["doctor"]);
    assert!(
        !format!("{}{}", out_of(&doctor), err_of(&doctor)).contains("MERGE-BASELINE-DIVERGENCE"),
        "{}",
        out_of(&doctor)
    );
    // Merged again, there is nothing more to adopt.
    let again = merge(&repo, None, "heads/b0", "heads/b1c");
    assert_eq!(again.status.code(), Some(1), "{}", err_of(&again));
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 4, where the proof goes through from no newest block.** Each tip edits `base.txt` differently after the criss-cross: a real conflict from either block. The three
/// commands refuse `merge-base-ambiguous`, which now says what is true (the merge is proven from none of the N tried), names **no block** as a way to merge, and names the way
/// on that works today; `merge` writes nothing. That way on is run, end to end, in the same state: `diff` shows how the two tips differ, `extract` writes the other branch's
/// files out, what is taken from them is committed by hand on the branch that carries on, and `verify` is clean at the end.
#[test]
fn a_criss_cross_the_proof_goes_through_from_none_is_refused_naming_no_block_and_the_way_on_is_walked()
 {
    let (repo, b0_old, b1_old) = criss_cross("s3-criss-cross-conflict");
    ok(&repo, &["branch", "switch", "heads/b0"]);
    std::fs::write(repo.join("base.txt"), "b0 rewrites the shared file\n").unwrap();
    ok(&repo, &["commit", "-m", "b0 rewrites base"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    ok(&repo, &["branch", "switch", "heads/b1c"]);
    std::fs::write(
        repo.join("base.txt"),
        "b1c rewrites the shared file otherwise\n",
    )
    .unwrap();
    ok(&repo, &["commit", "-m", "b1c rewrites base"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    seal_file(&repo, "y1.txt", "b1c has more");
    ok(&repo, &["branch", "switch", "heads/b0"]);

    let before = support::store_bytes(&repo);
    let refused = merge(&repo, None, "heads/b0", "heads/b1c");
    let said = err_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "have 2 newest Blocks in common, and the merge is proven from none of them (2 tried)"
        ) && said.contains("no merge of these two goes through yet")
            && said.contains("`prikk diff --from heads/b0 --to heads/b1c`")
            && said.contains("`prikk extract --ref heads/b1c <new directory>`")
            && !said.contains(b0_old.as_str())
            && !said.contains(b1_old.as_str())
            && !said.contains("--baseline-block"),
        "it must name no block as a way to merge: {said}"
    );
    assert_eq!(
        support::store_bytes(&repo),
        before,
        "the refused merge wrote"
    );
    for command in ["merge-plan", "merge-evidence"] {
        let refused = read_only(&repo, command, None, "heads/b0", "heads/b1c");
        assert_eq!(
            refused.status.code(),
            Some(1),
            "{command}: {}",
            err_of(&refused)
        );
        assert!(
            err_of(&refused).contains("proven from none of them (2 tried)"),
            "{command}: {}",
            err_of(&refused)
        );
    }
    let json = run(
        &repo,
        &[
            "merge-plan",
            "--format",
            "json",
            "--left-ref",
            "heads/b0",
            "--right-ref",
            "heads/b1c",
        ],
    );
    assert_eq!(
        support::json::parse(&out_of(&json)).get("refusal").as_str(),
        "merge-base-ambiguous",
        "{}{}",
        out_of(&json),
        err_of(&json)
    );
    assert_eq!(support::store_bytes(&repo), before);
    // Each block, given back, is judged as a given baseline always was: a conflict, from either.
    for id in [&b0_old, &b1_old] {
        let given = merge(&repo, Some(id), "heads/b0", "heads/b1c");
        let words = format!("{}{}", out_of(&given), err_of(&given));
        assert!(
            words.contains("is not confluent with heads/b0 from baseline"),
            "{id}: {words}"
        );
    }

    // The way on the refusal names, run in the same state.
    let shown = ok(&repo, &["diff", "--from", "heads/b0", "--to", "heads/b1c"]);
    assert!(out_of(&shown).contains("y1.txt"), "{}", out_of(&shown));
    let theirs = support::unique_repo("s3-criss-cross-extract").join("b1c");
    ok(
        &repo,
        &["extract", "--ref", "heads/b1c", theirs.to_str().unwrap()],
    );
    std::fs::copy(theirs.join("y1.txt"), repo.join("y1.txt")).unwrap();
    ok(&repo, &["commit", "-m", "y1 from b1c, by hand"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    verify_clean(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

/// **0.69.0 Series 1b T3: a plan that says to run `merge` is followed by a `merge` that goes through; a plan of two sides where the right holds nothing since the baseline
/// says so instead.** Each plan's sentence is followed by the command it names, in the same state.
#[test]
fn a_plan_names_a_merge_only_where_the_merge_goes_through() {
    let (repo, base) = lines("s1b-plan-then-merge", &["ahead"]);
    // heads/main holds `base`; heads/ahead holds one block more. A merge of ahead into main adopts it.
    ok(&repo, &["branch", "switch", "heads/main"]);
    let plan = ok(
        &repo,
        &[
            "merge-plan",
            "--left-ref",
            "heads/main",
            "--right-ref",
            "heads/ahead",
        ],
    );
    assert!(
        out_of(&plan).contains("action: review the evidence, then run 'prikk merge' to execute"),
        "{}",
        out_of(&plan)
    );
    // The other way: main into ahead would adopt nothing (ahead already holds main's work).
    let plan = ok(
        &repo,
        &[
            "merge-plan",
            "--left-ref",
            "heads/ahead",
            "--right-ref",
            "heads/main",
        ],
    );
    assert!(
        out_of(&plan)
            .contains("action: nothing to merge: the right side holds no patch the left lacks since the baseline")
            && !out_of(&plan).contains("run 'prikk merge'"),
        "{}",
        out_of(&plan)
    );
    let json = ok(
        &repo,
        &[
            "merge-plan",
            "--format",
            "json",
            "--left-ref",
            "heads/ahead",
            "--right-ref",
            "heads/main",
        ],
    );
    let json = support::json::parse(&out_of(&json));
    assert_eq!(
        json.get("action").as_str(),
        "review-then-merge",
        "the id is the table's"
    );
    assert!(
        json.get("action_message")
            .as_str()
            .starts_with("nothing to merge"),
        "{json:?}"
    );
    let refused = merge(&repo, None, "heads/ahead", "heads/main");
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        err_of(&refused).contains("has no patches to adopt since baseline"),
        "{}",
        err_of(&refused)
    );
    // And the plan that names the merge: it goes through.
    support::ok(
        &merge(&repo, None, "heads/main", "heads/ahead"),
        "the merge the plan names",
    );
    let _ = base;
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 5.** Unrelated histories (a received branch with a genesis of its own): the three commands refuse in the class a given baseline that is
/// no ancestor of a target is refused in (`precondition not met`, exit 1), saying the branches share no block; nothing is written.
#[test]
fn unrelated_histories_are_refused_and_nothing_is_written() {
    let local = support::unique_repo("s2-case5-local");
    support::init(&local);
    support::trust_maintainer(&local);
    seal_file(&local, "t.txt", "genesis T");
    let other = support::unique_repo("s2-case5-other");
    support::init(&other);
    support::trust_maintainer(&other);
    seal_file(&other, "o.txt", "genesis O");
    let bundle = support::unique_repo("s2-case5-bundle").join("o.pbndl");
    ok(
        &other,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            bundle.to_str().unwrap(),
        ],
    );
    ok(
        &local,
        &["bundle", "import", "--input", bundle.to_str().unwrap()],
    );
    let (mine, theirs) = (tip(&local, "heads/main"), tip(&local, "remotes/heads/main"));
    assert_ne!(mine, theirs);

    let before = support::store_bytes(&local);
    let merged = merge(&local, None, "heads/main", "remotes/heads/main");
    assert_eq!(merged.status.code(), Some(1), "{}", err_of(&merged));
    let said = err_of(&merged);
    assert!(
        said.starts_with("error: precondition not met: ") && said.contains("share no Block"),
        "{said}"
    );
    assert!(said.contains(&mine) && said.contains(&theirs), "{said}");
    for command in ["merge-plan", "merge-evidence"] {
        let refused = read_only(&local, command, None, "heads/main", "remotes/heads/main");
        assert_eq!(refused.status.code(), Some(1), "{command}");
        assert!(
            err_of(&refused).contains("share no Block"),
            "{command}: {}",
            err_of(&refused)
        );
    }
    assert_eq!(support::store_bytes(&local), before, "a refusal wrote");

    // The same fact, with a baseline given: the same class and exit status, in the words that have always said it.
    let given = merge(&local, Some(&mine), "heads/main", "remotes/heads/main");
    assert_eq!(given.status.code(), Some(1));
    assert!(
        err_of(&given).starts_with("error: precondition not met: baseline Block ")
            && err_of(&given).contains("is not an ancestor of target Block"),
        "{}",
        err_of(&given)
    );
    for path in [&local, &other] {
        let _ = std::fs::remove_dir_all(path);
    }
    let _ = std::fs::remove_dir_all(bundle.parent().unwrap());
}

/// **Case 6.** One tip reaches the other. The newest shared block is that tip, so the merge does what it does with that baseline given: a branch
/// behind takes the patches of the one ahead; a branch ahead has nothing to take (the same refusal, the same words); equal tips have none either.
#[test]
fn a_tip_that_reaches_the_other_is_the_base() {
    let repo = support::unique_repo("s2-case6");
    support::init(&repo);
    support::trust_maintainer(&repo);
    seal_file(&repo, "base.txt", "base");
    // The base is not the root: a search that took the oldest shared block would not find it.
    seal_file(&repo, "base2.txt", "base two");
    let base = tip(&repo, "heads/main");
    ok(&repo, &["branch", "create", "heads/side", "--from", &base]);
    ok(&repo, &["branch", "create", "heads/twin", "--from", &base]);
    ok(&repo, &["branch", "switch", "heads/side"]);
    seal_file(&repo, "side.txt", "side moves on");
    ok(&repo, &["branch", "switch", "heads/main"]);

    // `main` is behind `side`: it takes `side`'s patch, from `main`'s own tip.
    let plan = read_only(&repo, "merge-plan", None, "heads/main", "heads/side");
    support::ok(&plan, "merge-plan, behind");
    assert!(
        out_of(&plan).contains(&computed_line(&base)),
        "{}",
        out_of(&plan)
    );
    let given_plan = read_only(&repo, "merge-plan", Some(&base), "heads/main", "heads/side");
    assert_eq!(
        out_of(&given_plan),
        out_of(&plan).replace(&format!(", {NEWEST}"), "")
    );
    let merged = merge(&repo, None, "heads/main", "heads/side");
    support::ok(&merged, "main behind side");
    assert!(
        out_of(&merged).contains("adopted patches: 1"),
        "{}",
        out_of(&merged)
    );
    assert_eq!(recorded_baseline(&repo, "heads/main"), Some(base.clone()));

    // `twin` is at the base and `side` is ahead: `side` has nothing to take from `twin`; so with the baseline given.
    let nothing = merge(&repo, None, "heads/side", "heads/twin");
    let given = merge(&repo, Some(&base), "heads/side", "heads/twin");
    for refused in [&nothing, &given] {
        assert_eq!(refused.status.code(), Some(1));
        assert_eq!(
            err_of(refused),
            format!(
                "error: precondition not met: heads/twin has no patches to adopt since baseline {base}\n"
            )
        );
    }
    // Equal tips.
    ok(
        &repo,
        &["branch", "create", "heads/twin2", "--from", "heads/twin"],
    );
    let equal = merge(&repo, None, "heads/twin", "heads/twin2");
    assert_eq!(
        err_of(&equal),
        format!(
            "error: precondition not met: heads/twin2 has no patches to adopt since baseline {base}\n"
        )
    );
    verify_clean(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 7.** A computed base is one `verify` and `doctor` accept: after a merge without the flag, neither reports a merge-baseline divergence.
#[test]
fn a_computed_base_is_read_by_verify_and_doctor() {
    let (repo, _base) = lines("s2-case7", &["b0", "b1", "b2"]);
    support::ok(&merge(&repo, None, "heads/b0", "heads/b1"), "b1 into b0");
    let earlier_b1 = tip(&repo, "heads/b1");
    support::ok(&merge(&repo, None, "heads/b0", "heads/b2"), "b2 into b0");
    assert!(recorded_baseline(&repo, "heads/b0").is_some());
    let _ = earlier_b1;
    verify_clean(&repo);
    let doctor = ok(&repo, &["doctor"]);
    assert!(
        !out_of(&doctor).contains("PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE"),
        "{}",
        out_of(&doctor)
    );
    let json = ok(&repo, &["doctor", "--format", "json"]);
    assert!(
        !out_of(&json).contains("PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE"),
        "{}",
        out_of(&json)
    );
    let _ = std::fs::remove_dir_all(&repo);
}
