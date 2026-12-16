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

/// **Case 3.** *Merging a branch in again* (`arch-merge3.txt`): `b2` into `b0`, `b3` into `b2`, then `b2` into `b0` again. From the base that
/// merged `b2` the first time the second merge is refused as a conflict; from the computed base, `b2`'s tip at the earlier merge, it seals, and
/// `verify` passes.
#[test]
fn merging_a_branch_in_again_finds_the_tip_already_merged() {
    let (repo, base) = lines("s2-case3", &["b0", "b1", "b2", "b3"]);
    support::ok(&merge(&repo, None, "heads/b0", "heads/b2"), "b2 into b0");
    let earlier_b2 = tip(&repo, "heads/b2");
    support::ok(&merge(&repo, None, "heads/b2", "heads/b3"), "b3 into b2");

    let old_base = merge(&repo, Some(&base), "heads/b0", "heads/b2");
    assert_eq!(old_base.status.code(), Some(1), "{}", err_of(&old_base));
    assert!(
        err_of(&old_base).contains("is not confluent with heads/b0"),
        "{}",
        err_of(&old_base)
    );

    let again = merge(&repo, None, "heads/b0", "heads/b2");
    support::ok(&again, "b2 into b0 again, from the computed base");
    assert!(
        out_of(&again).contains(&computed_line(&earlier_b2)),
        "{}",
        out_of(&again)
    );
    assert_eq!(recorded_baseline(&repo, "heads/b0"), Some(earlier_b2));
    verify_clean(&repo);
    let tree = out_of(&ok(&repo, &["tree", "--ref", "heads/b0"]));
    for file in ["b2.txt", "b3.txt"] {
        assert_eq!(tree.matches(file).count(), 1, "{file}: {tree}");
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Case 4.** A criss-cross history: `b1` merged into `b0`, and `b0`'s earlier tip merged into `b1`'s copy. The two tips share two newest blocks
/// (each branch's own block before its merge): the three commands refuse naming both, and `merge` writes nothing. Each block named, given back,
/// is judged as a given baseline always was: `merge-plan` prints its evidence, `merge` seals or refuses as today.
#[test]
fn a_criss_cross_history_is_refused_naming_each_base() {
    let (repo, _base) = lines("s2-case4", &["b0", "b1"]);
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

    let before = support::store_bytes(&repo);
    let refused = merge(&repo, None, "heads/b0", "heads/b1c");
    let said = err_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    for id in [&b0_old, &b1_old] {
        assert!(said.contains(id.as_str()), "{id} is not named: {said}");
    }
    // 0.69.0 Series 1b T3: it names no block as a way to merge (neither merges: the loop below), and the way on it names today is run, end to end, further down.
    assert!(
        said.contains("either is accepted as the baseline")
            && said.contains("no merge goes through yet")
            && said.contains("`prikk diff --from heads/b0 --to heads/b1c`")
            && said.contains("`prikk extract --ref heads/b1c <new directory>`")
            && !said.contains("`--baseline-block <block>` names the one to use"),
        "{said}"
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
            err_of(&refused).contains(b0_old.as_str())
                && err_of(&refused).contains(b1_old.as_str())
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

    for id in [&b0_old, &b1_old] {
        let plan = read_only(&repo, "merge-plan", Some(id), "heads/b0", "heads/b1c");
        support::ok(&plan, "merge-plan with a named base");
        assert!(out_of(&plan).contains(&given_line(id)), "{}", out_of(&plan));
        let given = merge(&repo, Some(id), "heads/b0", "heads/b1c");
        let words = format!("{}{}", out_of(&given), err_of(&given));
        assert!(!words.contains("merge-base-ambiguous"), "{words}");
        assert!(
            given.status.success()
                || words.contains("is not confluent with heads/b0 from baseline"),
            "{id}: {words}"
        );
    }

    // The way on the refusal names, run in the same state (0.69.0 Series 1b T3): the merge goes through nowhere, `diff` shows how the two tips differ, `extract` writes the
    // other branch's files out, and what is taken from them is committed by hand on the branch that carries on. `verify` is clean at the end.
    ok(&repo, &["branch", "switch", "heads/b0"]);
    seal_file(&repo, "x0.txt", "b0 goes on");
    ok(&repo, &["branch", "switch", "heads/b1c"]);
    seal_file(&repo, "x1.txt", "b1c goes on");
    ok(&repo, &["branch", "switch", "heads/b0"]);
    let shown = ok(&repo, &["diff", "--from", "heads/b0", "--to", "heads/b1c"]);
    assert!(out_of(&shown).contains("x1.txt"), "{}", out_of(&shown));
    let theirs = support::unique_repo("s1b-criss-cross-extract").join("b1c");
    ok(
        &repo,
        &["extract", "--ref", "heads/b1c", theirs.to_str().unwrap()],
    );
    std::fs::copy(theirs.join("x1.txt"), repo.join("x1.txt")).unwrap();
    ok(&repo, &["commit", "-m", "x1 from b1c, by hand"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    ok(&repo, &["verify"]);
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
            .contains("action: nothing to merge: the right side holds no patch since the baseline")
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
