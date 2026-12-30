//! 0.73.0 L1: **`prikk log` lists the history**: the blocks from the tip along the mainline to the root, newest first, for a branch, a received ref, a tag and a block id alike.
//! The three cases of the design (RFC 174 amendment, the letters to stikk, planeter, inklkunn and regn) that the list of ref states got wrong, the list two copies at one block share, the
//! side of a merge one command away, and what `--positions` still says that the history does not.
//!
//! **Red controls** (each was made to fail once, see the report): the walk put back on the ref state chain turns cases A, B and C red; `mainline_parent_id` named by the first of the parents
//! instead of the mainline turns the merge's text and the chain row red; `--positions` made to print the history turns the forge row red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::series4_two_machines_meet_again::{D_KEY, L_KEY, Machine, text, two_machines};
use crate::support;
use crate::support::json::Value;

fn json_of(output: &std::process::Output) -> Value {
    support::json::parse(&String::from_utf8_lossy(&output.stdout))
}

/// The block ids of `args`' list in `repo`, newest first, and the document.
fn listed(repo: &Path, args: &[&str]) -> (Vec<String>, Value) {
    let mut all = vec!["log", "--limit", "1000", "--format", "json"];
    all.extend_from_slice(args);
    let output = support::prikk(repo).args(&all).output().unwrap();
    support::ok(&output, &format!("{all:?}"));
    let document = json_of(&output);
    let ids = document
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect();
    (ids, document)
}

fn history(machine: &Machine, args: &[&str]) -> Vec<String> {
    listed(&machine.repo, args).0
}

fn positions(machine: &Machine, args: &[&str]) -> Vec<String> {
    let mut all = vec!["--positions"];
    all.extend_from_slice(args);
    history(machine, &all)
}

/// **Case A** (0.69.0 and earlier): a new branch from `heads/main`, then one block on it. The list of ref states said two blocks and began with a `Normal` block that has a parent.
#[test]
fn a_branch_made_from_another_lists_the_blocks_it_was_made_from() {
    let repo = support::unique_repo("l1-case-a");
    support::init(&repo);
    support::generation(&repo, "heads/main", "w.txt", b"w\n", "w");
    support::generation(&repo, "heads/main", "p1.txt", b"p1\n", "p1");
    support::generation(&repo, "heads/main", "p2.txt", b"p2\n", "p2");
    let main = listed(&repo, &[]).0;
    assert_eq!(main.len(), 3);
    support::ok(
        &support::branch_create(&repo, "heads/topic", "heads/main"),
        "branch create",
    );
    support::generation(&repo, "heads/topic", "t1.txt", b"t1\n", "t1");

    let (topic, document) = listed(&repo, &["--ref", "heads/topic"]);
    assert_eq!(
        topic.len(),
        4,
        "T1, then everything the branch was made from"
    );
    assert_eq!(
        &topic[1..],
        &main[..],
        "the three blocks of main stand under T1"
    );
    // Each entry names the block the list goes on with, and the root names none.
    let blocks = document.get("blocks").as_array();
    for (index, block) in blocks.iter().enumerate() {
        match topic.get(index + 1) {
            Some(parent) => assert_eq!(block.get("mainline_parent_id").as_str(), parent),
            None => assert!(block.get("mainline_parent_id").is_null()),
        }
    }
    // The positions are what they were: two states, which begin with the block the branch was made at.
    let held = listed(&repo, &["--positions", "--ref", "heads/topic"]).0;
    assert_eq!(
        held.len(),
        2,
        "0.72.0 listed these two and nothing else: {held:?}"
    );
    assert_eq!(held[1], main[0]);
    let _ = std::fs::remove_dir_all(repo);
}

/// Alice and Bob at the first block W. Bob works (Y1, Y2); Alice works (X), takes Bob's work and merges it (M), works again (Z1, Z2, Z3); Bob takes the merge and then the three blocks in one
/// delivery. Returns what the tests ask about.
struct Pair {
    alice: Machine,
    bob: Machine,
    w: String,
    y1: String,
    y2: String,
    x: String,
    m: String,
    z: [String; 3],
    /// Bob's export before the merge exists (W, Y1, Y2), and his export after he took the merge and before the three blocks.
    bob_before_the_merge: std::path::PathBuf,
    bob_after_the_merge: std::path::PathBuf,
}

fn pair(tag: &str) -> Pair {
    let (alice, bob) = two_machines(tag);
    let w = alice.block();
    bob.work("y1.txt");
    let y1 = bob.block();
    bob.work("y2.txt");
    let y2 = bob.block();
    let from_bob = bob.export(&format!("{tag}-y"), false);
    alice.work("x.txt");
    let x = alice.block();
    support::ok(
        &alice.take(&from_bob, &["--adopt"]),
        "alice takes Bob's work",
    );
    support::ok(&alice.merge_received(), "alice merges it");
    let m = alice.block();
    let merge = alice.export(&format!("{tag}-m"), false);
    let mut z = Vec::new();
    for name in ["z1.txt", "z2.txt", "z3.txt"] {
        alice.work(name);
        z.push(alice.block());
    }
    let later = alice.export(&format!("{tag}-z"), false);
    support::ok(&bob.take(&merge, &["--adopt"]), "bob takes the merge");
    let bob_after_the_merge = bob.export(&format!("{tag}-b"), false);
    support::ok(
        &bob.take(&later, &["--adopt"]),
        "bob takes the three blocks",
    );
    Pair {
        alice,
        bob,
        w,
        y1,
        y2,
        x,
        m,
        z: [z[0].clone(), z[1].clone(), z[2].clone()],
        bob_before_the_merge: from_bob,
        bob_after_the_merge,
    }
}

/// **Cases B and C (0.71.0)**: Bob takes Alice's merge of his work, then three blocks in one delivery. `log` listed W, Y1, M and then W, Y1, M, Z3: it left out X, Z1 and Z2, and said nothing.
/// Now the two copies at one block list **one history**: Z3, Z2, Z1, M, X, W. Bob's own blocks are one command away: M's entry names the other side, and `--ref` takes it.
#[test]
fn two_copies_at_one_block_list_one_history_and_the_merged_side_is_one_command_away() {
    let p = pair("l1-case-bc");
    assert_eq!(p.alice.block(), p.z[2]);
    assert_eq!(p.bob.block(), p.z[2], "the two copies are at one block");
    let expected = [&p.z[2], &p.z[1], &p.z[0], &p.m, &p.x, &p.w];
    let (alice, bob) = (history(&p.alice, &[]), history(&p.bob, &[]));
    assert_eq!(alice, expected.map(String::as_str));
    assert_eq!(bob, alice, "the list is a function of the tip block alone");

    // The advertisement of a ref (planeter): `--limit 1` gives the tip and where the ref stands, and the number is the one the positions give.
    let one = json_of(&p.bob.run(&["log", "--limit", "1", "--format", "json"]));
    assert_eq!(one.get("blocks").as_array().len(), 1);
    assert_eq!(
        one.get("blocks").as_array()[0].get("block_id").as_str(),
        p.z[2]
    );
    let newest_position =
        json_of(
            &p.bob
                .run(&["log", "--positions", "--limit", "1", "--format", "json"]),
        );
    let state = &newest_position.get("blocks").as_array()[0];
    assert_eq!(
        one.get("position").get("update_seq"),
        state.get("update_seq")
    );
    assert_eq!(
        one.get("position").get("ref_state_id").as_str(),
        state.get("ref_state_id").as_str()
    );
    // What 0.72.0 listed on Bob's copy is still what `--positions` lists: Z1 and Z2 are not in it, and nothing says so there either.
    let held = positions(&p.bob, &[]);
    assert!(
        !held.contains(&p.z[0]) && !held.contains(&p.z[1]),
        "{held:?}"
    );
    // The same range, over the new list.
    assert_eq!(
        history(&p.bob, &["--after", &p.m]),
        [p.z[2].clone(), p.z[1].clone(), p.z[0].clone()]
    );

    // Bob's own blocks: not entries of the list; the text names where they are, and they list with `--ref`.
    assert!(!bob.contains(&p.y1) && !bob.contains(&p.y2));
    let merged_side = history(&p.bob, &["--ref", &p.y2]);
    assert_eq!(merged_side, [p.y2.clone(), p.y1.clone(), p.w.clone()]);
    let prose = String::from_utf8_lossy(
        &p.bob
            .run(&["log", "--ref", "heads/main", "--limit", "1000"])
            .stdout,
    )
    .to_string();
    assert!(
        prose.contains(&format!(
            "merged from: {} (`prikk log --ref {}` lists it)",
            p.y2, p.y2
        )),
        "{prose}"
    );
    // The mainline parent of M is X, the side the merge was made into; its other parent is Bob's.
    let (_, document) = listed(&p.bob.repo, &[]);
    let entry = document
        .get("blocks")
        .as_array()
        .iter()
        .find(|b| b.get("block_id").as_str() == p.m)
        .unwrap()
        .clone();
    assert_eq!(entry.get("mainline_parent_id").as_str(), p.x);
    assert!(
        entry
            .get("parent_block_ids")
            .as_array()
            .iter()
            .any(|id| id.as_str() == p.y2)
    );
    // `--after` a block of the merged side: a refusal that says where that side is listed, and the way to build the index again.
    let refused = p.bob.run(&["log", "--after", &p.y2, "--format", "json"]);
    assert_eq!(refused.status.code(), Some(1));
    let said = text(&refused);
    assert!(
        said.contains("not-an-ancestor")
            && said.contains(&format!("prikk log --ref {}", p.y2))
            && said.contains("prikk log --ref heads/main --paths"),
        "{said}"
    );
}

/// **A forge that held Bob's Y and takes his line after the merge** (it advances by one state): `--positions` lists Y2 and Y1 among its states, the history does not (they are the merged side).
/// The successor check of a forge (planeter: *is this delivery a successor of what I hold*) reads the positions: this is why the old list stays a command.
/// **Red control:** `--positions` printing the history makes the first assertion fail.
#[test]
fn a_forge_that_held_bobs_blocks_still_lists_them_as_positions_and_not_as_history() {
    let p = pair("l1-forge");
    let forge = Machine::new("l1-forge-f", L_KEY, &[L_KEY, D_KEY]);
    support::ok(
        &forge.take(&p.bob_before_the_merge, &["--adopt"]),
        "the forge takes Bob's work (W, Y1, Y2)",
    );
    assert_eq!(forge.block(), p.y2);
    support::ok(
        &forge.take(&p.bob_after_the_merge, &["--adopt"]),
        "the forge takes Bob's line after the merge",
    );
    assert_eq!(forge.block(), p.m);
    let held = positions(&forge, &[]);
    assert!(
        held.contains(&p.y2) && held.contains(&p.y1) && held.contains(&p.m),
        "positions: {held:?}"
    );
    let past = history(&forge, &[]);
    assert_eq!(past, [p.m.clone(), p.x.clone(), p.w.clone()], "history");
}

// ---------------------------------------------------------------------------------------------------------------------------------
// A random exchange between two machines (the shape of the architect's `histories2.py`): the list is the history, whole or not.
// ---------------------------------------------------------------------------------------------------------------------------------

/// A small deterministic generator: the runs are the same every time and a failure names its seed and step.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

fn patch_ids(document: &Value) -> std::collections::BTreeSet<String> {
    document
        .get("blocks")
        .as_array()
        .iter()
        .flat_map(|block| block.get("patch_messages").as_array().to_vec())
        .map(|patch| patch.get("patch_id").as_str().to_string())
        .collect()
}

/// What the history and the positions of `machine` must satisfy, on every state two machines reach by working and taking each other's work:
/// the list is a chain (each entry names the next as its mainline parent, the root names none); it begins at the block the positions begin at; **no patch id the positions list
/// carries is missing from it**; and **a list of positions that was whole** (each block's one parent is the next, down to a root) **is the history**.
fn judge(machine: &Machine, context: &str, seen: &mut Seen) {
    let (history, doc) = listed(&machine.repo, &[]);
    if history.is_empty() {
        return;
    }
    let (held, held_doc) = listed(&machine.repo, &["--positions"]);
    let blocks = doc.get("blocks").as_array();
    for (index, block) in blocks.iter().enumerate() {
        match history.get(index + 1) {
            Some(next) => assert_eq!(block.get("mainline_parent_id").as_str(), next, "{context}"),
            None => assert!(block.get("mainline_parent_id").is_null(), "{context}"),
        }
    }
    assert_eq!(history[0], held[0], "{context}: the same tip");
    let lost: Vec<_> = patch_ids(&held_doc)
        .difference(&patch_ids(&doc))
        .cloned()
        .collect();
    assert!(
        lost.is_empty(),
        "{context}: patch ids lost from the history: {lost:?}"
    );
    let entries = held_doc.get("blocks").as_array();
    let whole = entries.iter().enumerate().all(|(index, entry)| {
        let parents: Vec<&str> = entry
            .get("parent_block_ids")
            .as_array()
            .iter()
            .map(|id| id.as_str())
            .collect();
        match held.get(index + 1) {
            Some(next) => parents == [next.as_str()],
            None => parents.is_empty(),
        }
    });
    // **The operations of the list add up to the tree** (the architect's check): oldest first, each block's parent is the block before it, no patch stands twice, and the paths the operations
    // leave created are the paths of `tree`. A list that left out a block, or listed a merged patch twice, fails one of the three.
    let (_, with_paths) = listed(&machine.repo, &["--paths"]);
    let oldest_first: Vec<&Value> = with_paths.get("blocks").as_array().iter().rev().collect();
    for window in oldest_first.windows(2) {
        let before = window[0].get("block_id").as_str();
        assert!(
            window[1]
                .get("parent_block_ids")
                .as_array()
                .iter()
                .any(|id| id.as_str() == before),
            "{context}: a gap in the list"
        );
    }
    // The letters' promise: every merge lists a patch (a merge that took in nothing is refused, so none is empty).
    for block in &oldest_first {
        if block.get("kind").as_str() == "Merge" {
            assert!(
                !block.get("operations").as_array().is_empty(),
                "{context}: a merge lists no operation"
            );
        }
    }
    let mut net: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    let mut patches = std::collections::BTreeSet::new();
    for block in &oldest_first {
        let mut mine = std::collections::BTreeSet::new();
        for operation in block.get("operations").as_array() {
            let path = operation.get("paths").as_array()[0]
                .get("path")
                .as_str()
                .to_string();
            match operation.get("kind").as_str() {
                "create-file" => *net.entry(path).or_default() += 1,
                "delete-node" => *net.entry(path).or_default() -= 1,
                _ => {}
            }
            mine.insert(operation.get("patch_id").as_str().to_string());
        }
        for patch in mine {
            assert!(
                patches.insert(patch.clone()),
                "{context}: patch {patch} stands twice"
            );
        }
    }
    let made: Vec<String> = net
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(path, _)| path)
        .collect();
    let tree = machine.run(&["tree", "--ref", "heads/main", "--format", "json"]);
    support::ok(&tree, "tree");
    let mut tree_paths: Vec<String> = json_of(&tree)
        .get("entries")
        .as_array()
        .iter()
        .map(|entry| entry.get("path").as_str().to_string())
        .collect();
    tree_paths.sort();
    assert_eq!(
        made, tree_paths,
        "{context}: the operations of the list add up to the tree"
    );
    seen.lists += 1;
    seen.merges += usize::from(
        blocks
            .iter()
            .any(|block| block.get("kind").as_str() == "Merge"),
    );
    // A list of positions that leaves out a block of the history: what 0.72.0 got wrong (the control is that the run reaches some).
    seen.positions_short += usize::from(!whole && held != history);
    if whole {
        seen.whole += 1;
        assert_eq!(history, held, "{context}: a list that was whole changed");
    }
}

/// What a run reached, so that the test can say it judged lists worth judging.
#[derive(Default)]
struct Seen {
    lists: usize,
    whole: usize,
    merges: usize,
    positions_short: usize,
    rollbacks: usize,
}

#[test]
fn a_random_exchange_between_two_machines_never_loses_a_block_or_a_patch() {
    let mut seen = Seen::default();
    for seed in 1_u64..=16 {
        let (alice, bob) = two_machines(&format!("l1-random-{seed}"));
        let mut rng = Lcg(seed);
        let mut file = 0;
        for step in 0..14 {
            let (this, other, name) = if rng.next(2) == 0 {
                (&alice, &bob, "alice")
            } else {
                (&bob, &alice, "bob")
            };
            let context = format!("seed {seed}, step {step} ({name})");
            if rng.next(3) == 0 {
                let bundle = other.export(&format!("l1-random-{seed}-{step}"), false);
                let taken = this.take(&bundle, &["--adopt"]);
                if taken.status.success() {
                    // Both advanced: it landed as received, and the merge is the person's next step; it is refused when there is nothing to merge.
                    let _ = this.merge_received();
                }
            } else if rng.next(5) == 0
                && this
                    .run(&["rollback-draft", "--append-inverse", "-m", "undo"])
                    .status
                    .success()
            {
                // A rollback block: the inverse of the history so far, sealed, then the worktree made to match.
                if this.run(&["seal", "--allow-no-audit"]).status.success() {
                    seen.rollbacks += 1;
                }
                let _ = this.run(&["checkout", "--patch-materialize-delete"]);
            } else {
                file += 1;
                this.work(&format!("r{file}.txt"));
            }
            judge(&alice, &format!("{context}, alice"), &mut seen);
            judge(&bob, &format!("{context}, bob"), &mut seen);
            this.verify_ok(&context);
            if alice.block() == bob.block() {
                assert_eq!(
                    history(&alice, &[]),
                    history(&bob, &[]),
                    "{context}: two copies at one block"
                );
            }
        }
    }
    assert!(
        seen.merges >= 5 && seen.whole >= 5 && seen.positions_short >= 5 && seen.rollbacks >= 3,
        "the runs must reach merges, whole lists and lists the positions leave blocks out of: lists {}, whole {}, merges {}, positions short {}, rollbacks {}",
        seen.lists,
        seen.whole,
        seen.merges,
        seen.positions_short,
        seen.rollbacks
    );
}

/// **A patch sealed on both sides, then merged**: Alice commits and seals `f.txt` (B1). Bob, who has worked on his own (Y1), gets the same patch as a sync artifact and seals it himself
/// (B1', on Y1: another block, the same patch). Alice takes Bob's line and merges. The history is M, B1, W: the patch stands once, under B1; B1' is the merged side and lists on its own,
/// with Y1. The operations add up to the tree.
#[test]
fn a_patch_sealed_on_both_sides_and_then_merged_stands_once_in_the_history() {
    let (alice, bob) = two_machines("l1-both-sides");
    let w = alice.block();
    alice.work("f.txt");
    let b1 = alice.block();
    bob.work("y.txt");
    let y1 = bob.block();

    let have = std::env::temp_dir().join(format!("l1-have-{}", support::unique_suffix()));
    let artifact = std::env::temp_dir().join(format!("l1-art-{}", support::unique_suffix()));
    let claims = std::env::temp_dir().join(format!("l1-claims-{}", support::unique_suffix()));
    let path = |p: &Path| p.to_str().unwrap().to_string();
    support::ok(
        &bob.run(&["sync", "have", "heads/main", "--output", &path(&have)]),
        "sync have",
    );
    support::ok(
        &alice.run(&[
            "sync",
            "build",
            "heads/main",
            "--have",
            &path(&have),
            "--output",
            &path(&artifact),
        ]),
        "sync build",
    );
    support::ok(
        &bob.run(&[
            "sync",
            "accept",
            &path(&artifact),
            "--claims-out",
            &path(&claims),
        ]),
        "sync accept",
    );
    support::ok(
        &bob.run(&["sync", "seal", "heads/main", "--claims", &path(&claims)]),
        "bob seals the patch too",
    );
    let b1_prime = bob.block();
    assert_ne!(b1, b1_prime, "another key, another block");

    let from_bob = bob.export("l1-both-sides-b", false);
    support::ok(
        &alice.take(&from_bob, &["--adopt"]),
        "alice takes Bob's line",
    );
    let merged = alice.merge_received();
    support::ok(&merged, "alice merges: the same patch is on both sides");
    let m = alice.block();

    assert_eq!(history(&alice, &[]), [m.clone(), b1.clone(), w.clone()]);
    assert_eq!(
        history(&alice, &["--ref", &b1_prime]),
        [b1_prime.clone(), y1, w],
        "Bob's side lists on its own"
    );
    // It is the same patch in both blocks (the control that the row is what it says).
    let patches_of = |doc: &Value, block: &str| -> Vec<String> {
        doc.get("blocks")
            .as_array()
            .iter()
            .filter(|entry| entry.get("block_id").as_str() == block)
            .flat_map(|entry| entry.get("patch_messages").as_array().to_vec())
            .map(|patch| patch.get("patch_id").as_str().to_string())
            .collect()
    };
    let mine = patches_of(&listed(&alice.repo, &[]).1, &b1);
    let his = patches_of(&listed(&alice.repo, &["--ref", &b1_prime]).1, &b1_prime);
    assert!(
        !mine.is_empty() && mine == his,
        "the same patch in both blocks: {mine:?} and {his:?}"
    );
    // The patch stands once over the whole history, and the operations add up to the tree.
    let (_, with_paths) = listed(&alice.repo, &["--paths"]);
    let mut seen = std::collections::BTreeMap::new();
    for block in with_paths.get("blocks").as_array() {
        for operation in block.get("operations").as_array() {
            *seen
                .entry(operation.get("patch_id").as_str().to_string())
                .or_insert(0) += usize::from(operation.get("kind").as_str() == "create-file");
        }
    }
    assert_eq!(
        seen.values().sum::<usize>(),
        3,
        "W's file, f.txt and y.txt are each created once: {seen:?}"
    );
    alice.verify_ok("verify");
    for file in [have, artifact, claims] {
        let _ = std::fs::remove_file(file);
    }
}

/// **`trust maintainer retire --at` counts from the positions** (L1.8): a block that was a tip of the ref and is no entry of its history (Bob's Y2, after he took the merge) is a point that
/// works; a block that was never a tip (Alice's X) is refused with the sentence that names `prikk log --positions --ref heads/main`, the list that holds Y2.
/// Nothing of what a retired key counts for is changed: the same point, the same refusal, only the command named differs.
#[test]
fn retire_at_counts_from_a_position_that_the_history_does_not_list() {
    let p = pair("l1-retire");
    assert!(
        !history(&p.bob, &[]).contains(&p.y2),
        "Y2 is no entry of the history"
    );
    assert!(
        positions(&p.bob, &[]).contains(&p.y2),
        "Y2 was a tip of the ref"
    );

    let refused = p.bob.run(&[
        "trust",
        "maintainer",
        "retire",
        "--key-id",
        L_KEY,
        "--at",
        &format!("heads/main={}", p.x),
    ]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    assert!(
        said.contains(&format!("{} was never the tip of heads/main", p.x))
            && said.contains("prikk log --positions --ref heads/main"),
        "{said}"
    );

    let retired = p.bob.run(&[
        "trust",
        "maintainer",
        "retire",
        "--key-id",
        L_KEY,
        "--at",
        &format!("heads/main={}", p.y2),
    ]);
    support::ok(
        &retired,
        "retire at Y2, a position that is no entry of the history",
    );
    assert!(
        text(&retired).contains("point you named"),
        "{}",
        text(&retired)
    );
}

/// **No id stands above the first `block` line of the text** (design §6 change 1): a script that takes the first id of `prikk log` as the newest block gets that block, whatever the ref is:
/// a branch, a received ref, a tag, a block id, on a fresh repository (no id at all), and after a close.
#[test]
fn no_id_stands_above_the_first_block_line_for_any_kind_of_ref() {
    let p = pair("l1-head");
    let head_of = |machine: &Machine, args: &[&str]| -> String {
        let mut all = vec!["log", "--limit", "2"];
        all.extend_from_slice(args);
        let output = machine.run(&all);
        support::ok(&output, &format!("{all:?}"));
        let said = String::from_utf8_lossy(&output.stdout).to_string();
        let above: Vec<&str> = said
            .lines()
            .take_while(|line| !line.starts_with("block "))
            .collect();
        above.join("\n")
    };
    let id_in = |text: &str| -> bool {
        text.split(|c: char| !c.is_ascii_hexdigit())
            .any(|word| word.len() == 64)
    };
    support::ok(
        &p.bob
            .run(&["tag", "create", "tags/v1", "--target", "heads/main"]),
        "tag",
    );
    support::ok(
        &p.alice
            .take(&p.bob.export("l1-head-b", false), &["--adopt"]),
        "alice takes Bob's line",
    );
    for (machine, args) in [
        (&p.bob, vec![]),
        (&p.bob, vec!["--ref", "tags/v1"]),
        (&p.bob, vec!["--ref", p.m.as_str()]),
        (&p.bob, vec!["--ref", p.y2.as_str()]),
        (&p.alice, vec!["--ref", "remotes/heads/main"]),
    ] {
        let above = head_of(machine, &args);
        assert!(
            !id_in(&above),
            "{args:?}: an id stands above the first block line:\n{above}"
        );
        assert!(
            above.contains("history repository:") && above.contains("ref: "),
            "{above}"
        );
    }
    // A fresh repository: no block, no id, and the history says so.
    let fresh = Machine::new("l1-head-fresh", L_KEY, &[L_KEY]);
    let said = String::from_utf8_lossy(&fresh.run(&["log"]).stdout).to_string();
    assert!(said.contains("history: <empty>") && !id_in(&said), "{said}");
    // A tag lists the history behind the block it names (0.72.0 listed that one block), and its positions are that one state.
    assert_eq!(history(&p.bob, &["--ref", "tags/v1"]), history(&p.bob, &[]));
    assert_eq!(positions(&p.bob, &["--ref", "tags/v1"]).len(), 1);
    // After a close (and a reopen): the head is the same shape.
    support::ok(
        &p.bob
            .run(&["branch", "create", "heads/t", "--from", "heads/main"]),
        "create",
    );
    support::ok(&p.bob.run(&["branch", "close", "heads/t"]), "close");
    let closed = head_of(&p.bob, &["--ref", "heads/t"]);
    assert!(!id_in(&closed), "after a close: {closed}");
    support::ok(&p.bob.run(&["branch", "reopen", "heads/t"]), "reopen");
    let reopened = head_of(&p.bob, &["--ref", "heads/t"]);
    assert!(!id_in(&reopened), "after a reopen: {reopened}");
    // A branch closed and reopened lists each block once, and it is the history it was made from.
    let again = history(&p.bob, &["--ref", "heads/t"]);
    let unique: std::collections::BTreeSet<&String> = again.iter().collect();
    assert_eq!(unique.len(), again.len(), "each block once: {again:?}");
    assert_eq!(again, history(&p.bob, &[]));
}

/// **`--positions` takes `--ref`, `--limit` and `--format` and nothing else**: `--paths` and `--after` are a usage error (exit 2, nothing on stdout) that names the command that lists the history;
/// a received ref lists its history and refuses `--paths` and `--after` as before; a block id lists with `--limit` and says `truncated`.
#[test]
fn positions_take_three_flags_and_a_received_ref_and_a_block_id_list_what_they_hold() {
    let p = pair("l1-flags");
    for flag in [vec!["--paths"], vec!["--after", p.m.as_str()]] {
        let mut all = vec!["log", "--positions"];
        all.extend_from_slice(&flag);
        let refused = p.bob.run(&all);
        assert_eq!(
            refused.status.code(),
            Some(2),
            "{all:?}: {}",
            text(&refused)
        );
        assert!(refused.stdout.is_empty(), "{all:?}");
        let said = text(&refused);
        assert!(
            said.contains("log --positions lists the states a ref held")
                && said.contains("`prikk log"),
            "{said}"
        );
    }
    // A received ref (Alice holds Bob's line as he first sent it: Y2): its history, and the refusals of before.
    let received = history(&p.alice, &["--ref", "remotes/heads/main"]);
    assert_eq!(received, [p.y2.clone(), p.y1.clone(), p.w.clone()]);
    for flag in [vec!["--paths"], vec!["--after", p.m.as_str()]] {
        let mut all = vec!["log", "--ref", "remotes/heads/main"];
        all.extend_from_slice(&flag);
        assert_eq!(p.alice.run(&all).status.code(), Some(1), "{all:?}");
    }
    // A block id with a limit: the newest N of its history, and `truncated`.
    let (ids, document) = listed(&p.bob.repo, &["--ref", p.m.as_str()]);
    assert_eq!(ids.len(), 3, "M, X, W");
    let output = p
        .bob
        .run(&["log", "--ref", &p.m, "--limit", "2", "--format", "json"]);
    support::ok(&output, "log by block id with a limit");
    let limited = json_of(&output);
    assert_eq!(limited.get("blocks").as_array().len(), 2);
    assert!(limited.get("truncated").as_bool());
    assert!(!document.get("truncated").as_bool());
    assert!(limited.get("position").is_null(), "a block is not a ref");
}
