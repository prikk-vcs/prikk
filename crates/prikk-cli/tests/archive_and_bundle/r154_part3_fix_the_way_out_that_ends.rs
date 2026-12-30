//! RFC 154, 0.70.0 Part 3 review (findings 3 to 5 and the C3 change), through the compiled binary.
//!
//! Finding 3: the way out of a diverged delivery (A5) is walked **to its end**, with a key and without one: merge in a repository whose
//! `heads/main` is the chain to keep, then the other maintainer builds on that chain in a new repository. Finding 4: an adopting import that
//! extends the branch is not judged against a stale received pointer, and needs no `--allow-non-fast-forward`. Finding 5: the text of an
//! advance names the advance, and says nothing of records that were not stored. C3: a keyless forge is not told to commit.
//!
//! Both maintainers here sign with the harness's fixed maintainer key (and, for the keyed walk, the receiver's own key): which key signed
//! a state does not change the relation, which is judged on the RefState chain.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::r154_part2_advance_by_carried_records::{
    blocks, branch_bytes, export_records, grow, import, keyless_receiver, sender, sender_adopts,
    text, verify,
};
use crate::support;
use std::path::Path;
use std::process::Output;

const RECEIVER_KEY_ID: &str = "r154p3f-receiver";
const RECEIVER_SEED: [u8; 32] = [0x53; 32];

/// `prikk` in `repo` signing as the harness's fixed maintainer.
fn as_fixed(repo: &Path, args: &[&str]) -> Output {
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

/// `prikk` in `repo` signing as a second maintainer key, adopted by whoever adopted it.
fn as_second(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", RECEIVER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&RECEIVER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

const MERGE: [&str; 6] = [
    "merge",
    "--allow-no-audit",
    "--into",
    "heads/main",
    "--from",
    "remotes/heads/main",
];

fn has_file(repo: &Path, name: &str) -> bool {
    repo.join(name).exists()
}

#[test]
fn a_keyless_forges_way_out_of_a_diverged_delivery_ends_with_the_forge_advanced() {
    // Perturbations: (1) the class refusal judges an adopting extension against the stale received pointer again (Finding 4): step (e) refuses;
    // (2) `bring_in_sentence` names `merge` for a forge, or the old "sender takes ... into theirs" route (Finding 3): the sentence asserts fail.
    let s = sender("r154p3f-kl-s", 1);
    let first = export_records(&s, "kl-1");
    let f = keyless_receiver("r154p3f-kl-f");
    sender_adopts(&f, RECEIVER_KEY_ID, &RECEIVER_SEED);
    support::ok(
        &import(&f, &first, &["--adopt"]),
        "F adopts S's first state",
    );
    let t = keyless_receiver("r154p3f-kl-t");
    sender_adopts(&t, RECEIVER_KEY_ID, &RECEIVER_SEED);
    support::ok(
        &import(&t, &first, &["--adopt"]),
        "T adopts S's first state",
    );

    // S advances and F follows; T advances on its own from the shared state.
    grow(&s, 2);
    let from_s = export_records(&s, "kl-s");
    support::ok(&import(&f, &from_s, &["--adopt"]), "F follows S");
    // T is a second maintainer: its state is signed by its own key.
    std::fs::write(t.join("b.txt"), b"two\n").unwrap();
    support::ok(&support::commit(&t, "heads/main", "b"), "T commits");
    support::ok(
        &as_second(&t, &["seal", "--allow-no-audit", "--ref", "heads/main"]),
        "T seals with its own key",
    );
    let from_t = export_records(&t, "kl-t");

    // F imports T's sibling: A5, with the way a forge can take. It names the commands, in order, and no `merge` here.
    let f_before = branch_bytes(&f);
    let diverged = import(&f, &from_t, &["--adopt"]);
    let said = text(&diverged);
    support::ok(&diverged, "F imports T's sibling");
    assert!(said.contains("both advanced from RefState"), "{said}");
    assert!(
        said.contains("no maintainer key of its own, so it cannot merge")
            && said.contains("in a new repository")
            && said.contains("in a new, empty directory they have created: `prikk init`")
            && said.contains("`prikk bundle import --adopt` of this repository's `prikk bundle export --with-ref-log --ref heads/main` bundle")
            && said.contains("`prikk merge --allow-no-audit --into heads/main --from remotes/heads/main`")
            && said.contains(" there, and a bundle made with `prikk bundle export --with-ref-log`")
            && said.contains("which this repository adopts")
            && said.contains("cannot follow this one again, stays as it is"),
        "{said}"
    );
    assert!(!said.contains("Bring it in with"), "{said}");
    // The commands that make the new repository, run as the sentence names them (the directory is made first only where it says so).
    support::run_new_repository_commands_as_named(&said, "p5fix-a5-keyless");
    assert_eq!(branch_bytes(&f), f_before, "nothing moved");

    // T does not wait: it advances once more and sends again before the new repository exists. That is A5 again, and the received pointer now
    // names T's newest state, a state the merged chain built below will not contain.
    std::fs::write(t.join("d.txt"), b"four\n").unwrap();
    support::ok(&support::commit(&t, "heads/main", "d"), "T commits again");
    support::ok(
        &as_second(&t, &["seal", "--allow-no-audit", "--ref", "heads/main"]),
        "T seals again",
    );
    let from_t_more = export_records(&t, "kl-t-more");
    let again = import(&f, &from_t_more, &["--adopt"]);
    support::ok(&again, "F imports T's second bundle");
    assert!(
        text(&again).contains("both advanced from RefState"),
        "{}",
        text(&again)
    );
    assert_eq!(branch_bytes(&f), f_before, "still nothing moved");

    // The sentence, followed: F exports (keyless works); T builds on F's chain in a NEW repository.
    let from_f = export_records(&f, "kl-f");
    let t2 = keyless_receiver("r154p3f-kl-t2");
    sender_adopts(&t2, RECEIVER_KEY_ID, &RECEIVER_SEED);
    let adopted = import(&t2, &from_f, &["--adopt"]);
    support::ok(&adopted, "T2 adopts F's chain");
    assert!(
        text(&adopted).contains("heads/main: adopted as a local branch"),
        "{}",
        text(&adopted)
    );
    support::ok(
        &import(&t2, &from_t, &[]),
        "T2 receives T's own work (plain import)",
    );
    support::ok(&as_fixed(&t2, &MERGE), "T2 merges it");
    support::ok(&verify(&t2), "T2 verifies after the merge");
    let from_t2 = export_records(&t2, "kl-t2");

    // The preview says the same as the import: no refusal for an adoption that extends the branch.
    let previewed = text(&super::r154_part2_advance_by_carried_records::preview(
        &f, &from_t2, true,
    ));
    assert!(previewed.contains("\"import_refusals\": []"), "{previewed}");

    // F adopts it: **no `--allow-non-fast-forward`** (Finding 4), and the stale received pointer is kept and named, not rewritten.
    let adopted = import(&f, &from_t2, &["--adopt"]);
    let said = text(&adopted);
    assert_eq!(adopted.status.code(), Some(0), "{said}");
    assert!(said.contains("heads/main: advanced by"), "{said}");
    assert!(
        said.contains("published with the sender's records") && !said.contains("none stored"),
        "{said}"
    );
    assert!(
        said.contains("kept the received pointer remotes/heads/main"),
        "{said}"
    );
    assert!(!said.contains("--allow-non-fast-forward"), "{said}");
    // The class of the delivery against a pointer this import did not write is not printed beside a successful advance (§2.1).
    assert!(
        !said.contains("class:") && !said.contains("ref state chain:"),
        "{said}"
    );
    assert!(
        has_file(&f, "b.txt"),
        "T's work reached the forge's worktree"
    );
    assert_eq!(
        blocks(&f),
        3,
        "S's two, then the merge (which holds T's work)"
    );
    support::ok(&verify(&f), "F verifies after adopting the merge");

    // T's original repository cannot follow F again: the sentence said so, and it is so.
    let again = text(&import(&t, &from_f, &["--adopt"]));
    assert!(again.contains("both advanced from RefState"), "{again}");
}

#[test]
fn a_key_holders_way_out_of_a_diverged_delivery_ends_with_the_other_maintainer_following() {
    // Perturbation: the keyed A5 sentence loses its order (`bring_in_sentence` keyed arm back to "Bring it in with ... merge"): the asserts fail.
    let s = sender("r154p3f-kd-s", 1);
    let first = export_records(&s, "kd-1");
    sender_adopts(&s, RECEIVER_KEY_ID, &RECEIVER_SEED);
    let f = keyless_receiver("r154p3f-kd-f");
    sender_adopts(&f, RECEIVER_KEY_ID, &RECEIVER_SEED);
    support::ok(
        &import(&f, &first, &["--adopt"]),
        "F adopts S's first state",
    );
    let t = keyless_receiver("r154p3f-kd-t");
    support::ok(
        &import(&t, &first, &["--adopt"]),
        "T adopts S's first state",
    );
    grow(&t, 1);
    let from_t = export_records(&t, "kd-t");
    // F signs here with its own key and commits one state of its own, so that F and T both advanced.
    std::fs::write(f.join("c.txt"), b"three\n").unwrap();
    support::ok(
        &support::commit(&f, "heads/main", "c"),
        "F commits (author key)",
    );
    support::ok(
        &as_second(&f, &["seal", "--allow-no-audit", "--ref", "heads/main"]),
        "F seals",
    );

    let diverged = import_as_second(&f, &from_t, &["--adopt"]);
    let said = text(&diverged);
    support::ok(&diverged, "F imports T's sibling");
    assert!(said.contains("both advanced from RefState"), "{said}");
    assert!(
        said.contains("Merge it here, where heads/main is the chain to keep: `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main`")
            && said.contains("the other maintainer makes a new repository (in a new, empty directory they have created: `prikk init`")
            && said.contains("moves its heads/main to it by one state of its own")
            && said.contains("`prikk bundle import --adopt`")
            && said.contains("their original repository cannot follow this one again and stays as it is"),
        "{said}"
    );
    assert!(
        !said.contains("which the other side adopts"),
        "no claim that a merge made here extends the other repository: {said}"
    );
    support::run_new_repository_commands_as_named(&said, "p5fix-a5-keyed");

    // The sentence, followed: merge here, then the other maintainer adopts F's bundle in a new repository.
    support::ok(&as_second(&f, &MERGE), "F merges");
    support::ok(&verify(&f), "F verifies after the merge");
    let from_f = export_records(&f, "kd-f");
    let t2 = keyless_receiver("r154p3f-kd-t2");
    sender_adopts(&t2, RECEIVER_KEY_ID, &RECEIVER_SEED);
    let adopted = import(&t2, &from_f, &["--adopt"]);
    support::ok(&adopted, "T2 adopts F's bundle in a new repository");
    assert!(has_file(&t2, "b.txt") && has_file(&t2, "c.txt"));
    support::ok(&verify(&t2), "T2 verifies");

    // T's original repository cannot follow F again. (0.73.0: T adopts F's key first. A delivery under a key this repository never adopted is told to adopt the key, not to merge,
    // so the sentence asserted here is the one for a key that counts.)
    sender_adopts(&t, RECEIVER_KEY_ID, &RECEIVER_SEED);
    let again = text(&import(&t, &from_f, &["--adopt"]));
    assert!(again.contains("both advanced from RefState"), "{again}");
}

fn import_as_second(repo: &Path, bundle: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["bundle", "import", "--input", bundle.to_str().unwrap()];
    args.extend_from_slice(extra);
    as_second(repo, &args)
}

#[test]
fn an_advance_says_how_far_and_with_what_and_stored_records_are_not_called_unstored() {
    // Perturbation: print the A1 line for an advance, or print "none stored" on an adopting import (Finding 5).
    let s = sender("r154p3f-text-s", 2);
    let first = export_records(&s, "text-1");
    grow(&s, 2);
    let one = export_records(&s, "text-2");
    grow(&s, 3);
    grow(&s, 4);
    let two = export_records(&s, "text-3");
    let r = keyless_receiver("r154p3f-text-r");

    // A1: a branch the receiver did not have is "adopted as a local branch".
    let created = text(&import(&r, &first, &["--adopt"]));
    assert!(
        created.contains("heads/main: adopted as a local branch"),
        "{created}"
    );
    assert!(!created.contains("none stored"), "{created}");

    // A2: one state, then two.
    let said = text(&import(&r, &one, &["--adopt"]));
    assert!(
        said.contains("heads/main: advanced by 1 state, published with the sender's records"),
        "{said}"
    );
    assert!(
        !said.contains("adopted as a local branch") && !said.contains("none stored"),
        "{said}"
    );
    let said = text(&import(&r, &two, &["--adopt"]));
    assert!(
        said.contains("heads/main: advanced by 2 states, published with the sender's records"),
        "{said}"
    );

    // A plain import of the same bundle moves no branch, and says its records were not stored.
    let plain = keyless_receiver("r154p3f-text-plain");
    let said = text(&import(&plain, &one, &[]));
    assert!(
        said.contains("ref-log records:") && said.contains("none stored"),
        "{said}"
    );
    assert!(
        said.contains("class:"),
        "a plain import still prints its class: {said}"
    );

    // D3: a bundle with no records, under the receiver's own key.
    let p = sender("r154p3f-text-p", 1);
    let own_first = plain_export(&p, "own-1");
    grow(&p, 1);
    let own_second = plain_export(&p, "own-2");
    let k = keyless_receiver("r154p3f-text-k");
    sender_adopts(&k, RECEIVER_KEY_ID, &RECEIVER_SEED);
    support::ok(
        &as_second(
            &k,
            &[
                "bundle",
                "import",
                "--input",
                own_first.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "adopt the first",
    );
    let said = text(&as_second(
        &k,
        &[
            "bundle",
            "import",
            "--input",
            own_second.to_str().unwrap(),
            "--adopt",
        ],
    ));
    assert!(
        said.contains("heads/main: advanced by 1 state, published with your own key"),
        "{said}"
    );
}

fn plain_export(repo: &Path, tag: &str) -> std::path::PathBuf {
    let out =
        std::env::temp_dir().join(format!("r154p3f-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(repo)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&out)
            .output()
            .unwrap(),
        "bundle export",
    );
    out
}

#[test]
fn a_forge_with_a_dirty_worktree_is_told_to_restore_and_a_key_holder_to_commit_or_restore() {
    // Perturbation: `for_the_key_holder_or_not` returns `merge`'s sentence unchanged: the forge is told to commit.
    let s = sender("r154p3f-c3-s", 2);
    let first = export_records(&s, "c3-1");
    grow(&s, 2);
    let second = export_records(&s, "c3-2");

    let forge = keyless_receiver("r154p3f-c3-forge");
    support::ok(&import(&forge, &first, &["--adopt"]), "adopt first");
    std::fs::write(forge.join("a.txt"), b"edited\n").unwrap();
    let said = text(&import(&forge, &second, &["--adopt"]));
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("restore those files") && said.contains("prikk worktree-status"),
        "{said}"
    );
    assert!(
        !said.contains("commit it"),
        "a repository that cannot sign is not told to commit: {said}"
    );

    // A repository that can sign is told both.
    let keyed = keyless_receiver("r154p3f-c3-keyed");
    sender_adopts(&keyed, RECEIVER_KEY_ID, &RECEIVER_SEED);
    support::ok(&import(&keyed, &first, &["--adopt"]), "adopt first");
    std::fs::write(keyed.join("a.txt"), b"edited\n").unwrap();
    let said = text(&import_as_second(&keyed, &second, &["--adopt"]));
    assert!(said.contains("commit it, or restore those files"), "{said}");
}
