//! 0.70.0 fix round 4, through the compiled binary (RFC 154 §4 condition 3): **an advance brings only what `verify` accepts.**
//!
//! The bad object is made by a sender whose build forges it (`PRIKK_TEST_FORGE`, a `prikk-store` `test-support` hook: no shipped build has it). Each shape is one row of the table
//! in the round's report; each asserts: exit 1, `delivered-history-fails-verify`, the whole `.prikk` tree byte for byte as it was, the worktree untouched, `verify` 0, and the
//! preview's *would refuse* with no *applies cleanly* beside it. One of each also with the receiver's own key, with another branch current, and after a plain import of the same file.
//!
//! Each test names the perturbation that turns it red: the check it holds, left out of `advance_check::verify_advance`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::fix3_an_advance_that_does_not_replay::{
    adopt, as_receiver, assert_refused, keyed_receiver, plain_export, store_bytes, worktree,
};
use super::r154_part2_advance_by_carried_records::{
    blocks, export_records, import, keyless_receiver, preview, sender, text, verify,
};
use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

const ID: &str = "delivered-history-fails-verify";

/// `prikk` as the sender, with the forged kinds in `forge` ("" for none).
fn as_sender(repo: &Path, forge: &str, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_TEST_FORGE", forge)
        .args(args)
        .output()
        .unwrap()
}

/// One generation on `ref_name` (the current branch): write, commit, seal. `forge` is in the environment of both commands.
fn generation(repo: &Path, ref_name: &str, path: &str, forge: &str) {
    std::fs::write(repo.join(path), format!("{path}\n")).unwrap();
    support::ok(
        &as_sender(repo, forge, &["commit", "--ref", ref_name, "-m", path]),
        "commit",
    );
    support::ok(
        &as_sender(
            repo,
            forge,
            &["seal", "--allow-no-audit", "--ref", ref_name],
        ),
        "seal",
    );
}

/// A sender whose `heads/main` holds `a.txt`, with `heads/side` made from it: `s.txt` on the side (forged as `side_forge`), `b.txt` on main, then the merge (forged as `merge_forge`).
fn merged_sender(tag: &str, side_forge: &str, merge_forge: &str) -> PathBuf {
    let repo = sender(&format!("fix4-{tag}-sender"), 1);
    support::ok(
        &as_sender(
            &repo,
            "",
            &["branch", "create", "heads/side", "--from", "heads/main"],
        ),
        "branch create",
    );
    support::ok(
        &as_sender(&repo, "", &["branch", "switch", "heads/side"]),
        "switch to the side",
    );
    generation(&repo, "heads/side", "s.txt", side_forge);
    support::ok(
        &as_sender(&repo, "", &["branch", "switch", "heads/main"]),
        "switch to main",
    );
    generation(&repo, "heads/main", "b.txt", "");
    support::ok(
        &as_sender(
            &repo,
            merge_forge,
            &[
                "merge",
                "--allow-no-audit",
                "--into",
                "heads/main",
                "--from",
                "heads/side",
            ],
        ),
        "merge",
    );
    repo
}

/// The receiver holds the sender's first state (one generation), adopted; the sender's whole delivery is returned beside it.
struct Delivery {
    receiver: PathBuf,
    bundle: PathBuf,
    keyed: bool,
}

fn deliver(sender_repo: &Path, tag: &str, keyed: bool, first: &Path, forge: &str) -> Delivery {
    let receiver = if keyed {
        keyed_receiver(&format!("fix4-{tag}-receiver"))
    } else {
        keyless_receiver(&format!("fix4-{tag}-receiver"))
    };
    let landed = adopt(&receiver, first, keyed, false);
    support::ok(&landed, "the first adoption");
    let bundle = export_as_sender(sender_repo, forge, keyed, &format!("{tag}-2"));
    Delivery {
        receiver,
        bundle,
        keyed,
    }
}

/// The first export of a sender that has one generation on `heads/main` (the same bytes whatever is made after).
fn export_as_sender(repo: &Path, forge: &str, keyed: bool, tag: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("fix4-{tag}-{}.pbndl", support::unique_suffix()));
    let mut args = vec!["bundle", "export", "--ref", "heads/main"];
    if !keyed {
        args.push("--with-ref-log");
    }
    args.push("--output");
    let out_text = out.to_str().unwrap().to_string();
    args.push(&out_text);
    support::ok(&as_sender(repo, forge, &args), "bundle export");
    out
}

fn first_export(sender_repo: &Path, keyed: bool, tag: &str) -> PathBuf {
    if keyed {
        plain_export(sender_repo, &format!("{tag}-1"))
    } else {
        export_records(sender_repo, &format!("{tag}-1"))
    }
}

/// A sender with `a.txt`; its first export is taken; then `make` grows it; the delivery is its whole second export.
fn delivery_after(
    tag: &str,
    keyed: bool,
    export_forge: &str,
    make: impl FnOnce(&Path),
) -> Delivery {
    let repo = sender(&format!("fix4-{tag}-sender"), 1);
    let first = first_export(&repo, keyed, tag);
    make(&repo);
    deliver(&repo, tag, keyed, &first, export_forge)
}

/// The side shape: the first export, then the side branch and the merge.
fn side_delivery(tag: &str, keyed: bool, side_forge: &str, merge_forge: &str) -> Delivery {
    let repo = sender(&format!("fix4-{tag}-sender"), 1);
    let first = first_export(&repo, keyed, tag);
    support::ok(
        &as_sender(
            &repo,
            "",
            &["branch", "create", "heads/side", "--from", "heads/main"],
        ),
        "branch create",
    );
    support::ok(
        &as_sender(&repo, "", &["branch", "switch", "heads/side"]),
        "switch to the side",
    );
    generation(&repo, "heads/side", "s.txt", side_forge);
    support::ok(
        &as_sender(&repo, "", &["branch", "switch", "heads/main"]),
        "switch to main",
    );
    generation(&repo, "heads/main", "b.txt", "");
    support::ok(
        &as_sender(
            &repo,
            merge_forge,
            &[
                "merge",
                "--allow-no-audit",
                "--into",
                "heads/main",
                "--from",
                "heads/side",
            ],
        ),
        "merge",
    );
    deliver(&repo, tag, keyed, &first, "")
}

impl Delivery {
    fn adopt(&self, json: bool) -> Output {
        adopt(&self.receiver, &self.bundle, self.keyed, json)
    }

    /// Refused as the round says, whatever the shape: the id, the store and the worktree as they were, `verify` 0, and the preview.
    fn assert_refused(&self, what: &str) {
        self.assert_refused_with(what, true);
    }

    /// `verify_clean` is false after a plain import of the bad file: that import stored what `verify` reads from `remotes/`, so `verify` is 1 before the adoption and must be the same after it.
    fn assert_refused_with(&self, what: &str, verify_clean: bool) {
        let verify_before = verify(&self.receiver).status.code();
        let json = text(&self.adopt(true));
        assert!(
            json.contains(&format!("\"refusal\": \"{ID}\"")),
            "{what}: {json}"
        );
        if verify_clean {
            assert_refused(&self.receiver, || self.adopt(false), what);
        } else {
            let (store, files) = (store_bytes(&self.receiver), worktree(&self.receiver));
            let out = self.adopt(false);
            assert_eq!(out.status.code(), Some(1), "{what}: {}", text(&out));
            assert_eq!(
                store_bytes(&self.receiver),
                store,
                "{what}: the store changed"
            );
            assert_eq!(
                worktree(&self.receiver),
                files,
                "{what}: a file was written"
            );
            assert_eq!(
                verify(&self.receiver).status.code(),
                verify_before,
                "{what}: verify"
            );
        }
        let before = store_bytes(&self.receiver);
        let said = text(&if self.keyed {
            as_receiver(
                &self.receiver,
                &[
                    "bundle",
                    "preview",
                    "--input",
                    self.bundle.to_str().unwrap(),
                    "--adopt",
                ],
            )
        } else {
            preview(&self.receiver, &self.bundle, false)
        });
        assert!(
            said.contains(&format!(
                "bundle import of this delivery would refuse: {ID}"
            )),
            "{what}: {said}"
        );
        assert!(!said.contains("applies cleanly"), "{what}: {said}");
        assert_eq!(
            store_bytes(&self.receiver),
            before,
            "{what}: a preview writes nothing"
        );
    }

    /// **A new Patch's author signature that does not verify** (0.70.0 fix 6): refused **earlier than the advance**, by the check every import and preview makes (id `refused`, the
    /// sentence *bundle carries patch … whose author signature does not verify*), before the first write: the store and the worktree as they were, `verify` as it was. The advance's own check
    /// (this file's id) stays for what is already held.
    fn assert_refused_by_the_author_check(&self, what: &str) {
        let (store, files, verify_before) = (
            store_bytes(&self.receiver),
            worktree(&self.receiver),
            verify(&self.receiver).status.code(),
        );
        let out = self.adopt(false);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{what}: {said}");
        assert!(
            said.contains("whose author signature does not verify")
                && said.contains("ask the sender for it again"),
            "{what}: {said}"
        );
        assert_eq!(
            store_bytes(&self.receiver),
            store,
            "{what}: the store changed"
        );
        assert_eq!(
            worktree(&self.receiver),
            files,
            "{what}: a file was written"
        );
        assert_eq!(
            verify(&self.receiver).status.code(),
            verify_before,
            "{what}: verify"
        );
        let preview = text(&if self.keyed {
            as_receiver(
                &self.receiver,
                &[
                    "bundle",
                    "preview",
                    "--input",
                    self.bundle.to_str().unwrap(),
                    "--adopt",
                ],
            )
        } else {
            preview(&self.receiver, &self.bundle, false)
        });
        assert!(
            preview.contains("would refuse: admission-refused")
                && preview.contains("whose author signature does not verify"),
            "{what}: {preview}"
        );
        assert_eq!(
            store_bytes(&self.receiver),
            store,
            "{what}: a preview writes nothing"
        );
    }

    /// Adopted, and `verify` still 0 (the property: an advance that exits 0 leaves `verify` at 0).
    fn assert_advances(&self, what: &str) {
        let out = self.adopt(false);
        assert_eq!(out.status.code(), Some(0), "{what}: {}", text(&out));
        assert!(text(&out).contains("advanced by"), "{what}: {}", text(&out));
        support::ok(
            &verify(&self.receiver),
            &format!("{what}: verify after the advance"),
        );
    }
}

#[test]
fn a_bad_root_on_the_side_a_merge_took_in_is_refused_by_either_way_of_publishing() {
    // Perturbation: follow the mainline only (judge no side Block's root).
    for keyed in [false, true] {
        let delivery = side_delivery(if keyed { "side-k" } else { "side-r" }, keyed, "root", "");
        assert_eq!(blocks(&delivery.receiver), 1);
        delivery.assert_refused(if keyed {
            "own key, side root"
        } else {
            "records, side root"
        });
    }
}

#[test]
fn a_bad_side_root_is_refused_where_another_branch_is_current_and_after_a_plain_import_of_the_same_file()
 {
    // Perturbation: refuse only for the current branch; or judge only what is not stored (a plain import stores it first).
    let delivery = side_delivery("side-other", true, "root", "");
    support::ok(
        &as_receiver(
            &delivery.receiver,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "branch create",
    );
    support::ok(
        &as_receiver(&delivery.receiver, &["branch", "switch", "heads/other"]),
        "branch switch",
    );
    delivery.assert_refused("another branch is current");

    let delivery = side_delivery("side-plain", false, "root", "");
    let plain = import(&delivery.receiver, &delivery.bundle, &[]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain));
    assert_eq!(
        blocks(&delivery.receiver),
        1,
        "a plain import moves no branch"
    );
    delivery.assert_refused_with("after a plain import of the same file", false);
}

#[test]
fn a_bad_side_root_is_refused_when_a_verify_has_recorded_the_mainline_of_the_tip() {
    // `verify` records the Blocks whose root it confirmed. The mainline of the new tip is then recorded and not walked again, and the side Block, which is not, is judged from genesis.
    // Perturbation: judge no side Block that the walk did not pass.
    let delivery = side_delivery("side-verified", false, "root", "");
    let plain = import(&delivery.receiver, &delivery.bundle, &[]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain));
    let _ = verify(&delivery.receiver);
    delivery.assert_refused_with("after a plain import and a verify of it", false);
}

#[test]
fn a_patch_whose_author_signature_does_not_verify_is_refused() {
    // Perturbation: leave a new Patch's AUTHOR signature unjudged (the check in `bundle/decision.rs` pass 1; 0.70.0 fix 6: it is that check that refuses, for `--adopt` too).
    for keyed in [false, true] {
        let delivery = delivery_after(
            if keyed { "author-k" } else { "author-r" },
            keyed,
            "",
            |repo| {
                generation(repo, "heads/main", "b.txt", "author");
            },
        );
        delivery.assert_refused_by_the_author_check(if keyed {
            "own key, author signature"
        } else {
            "records, author signature"
        });
    }
}

#[test]
fn a_checkpoint_that_does_not_describe_its_block_is_refused() {
    // Perturbation: leave the snapshot manifest unjudged (`verify_block_payload`'s `validate_snapshot_manifest`).
    let delivery = delivery_after("checkpoint", false, "checkpoint", |repo| {
        generation(repo, "heads/main", "b.txt", "checkpoint");
    });
    delivery.assert_refused("checkpoint");
}

#[test]
fn a_merge_naming_a_baseline_that_is_not_a_common_ancestor_is_refused() {
    // Perturbation: leave the merge baseline unjudged (`verify_merge_baseline`).
    let delivery = side_delivery("baseline", false, "", "baseline");
    delivery.assert_refused("merge baseline");
}

#[test]
fn a_sound_delivery_with_a_merge_in_it_advances_and_leaves_verify_at_0() {
    // Control: the checks above are not a refusal of every merge.
    for keyed in [false, true] {
        let delivery = side_delivery(if keyed { "ok-k" } else { "ok-r" }, keyed, "", "");
        delivery.assert_advances(if keyed {
            "own key, sound merge"
        } else {
            "records, sound merge"
        });
        assert!(
            delivery.receiver.join("s.txt").exists() && delivery.receiver.join("b.txt").exists()
        );
    }
}

#[test]
fn a_first_adoption_of_a_bad_history_is_refused_like_an_advance() {
    // 0.71.0 Series 3c: the rule was for an advance, and a backup came back with a line (0.70.0). It is refused now, before the first write, and the plain import brings the same history
    // as a received branch (`series3c_*` walks that to the end).
    let repo = merged_sender("first", "root", "");
    let whole = export_records(&repo, "first-all");
    let fresh = keyless_receiver("fix4-first-fresh");
    let before = store_bytes(&fresh);
    let out = adopt(&fresh, &whole, false, false);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("nothing was written"), "{}", text(&out));
    assert_eq!(store_bytes(&fresh), before);
    support::ok(&verify(&fresh), "verify");
}

#[test]
fn an_author_key_nobody_recorded_is_a_warning_not_a_refusal() {
    // Control: `verify` only warns of a Patch whose author key is recorded nowhere, so the advance does not refuse it.
    let delivery = delivery_after("author-unrecorded", false, "", |repo| {
        std::fs::write(repo.join("b.txt"), "b.txt\n").unwrap();
        // An author key of its own, whose material is recorded nowhere (the hook leaves it out), so the delivery carries none.
        support::ok(
            &support::prikk(repo)
                .env("PRIKK_AUTHOR_KEY_ID", "fix4-unrecorded-author")
                .env(
                    "PRIKK_AUTHOR_SEED_FILE",
                    support::seed_file(&support::hex(&[0x77; 32])),
                )
                .env("PRIKK_TEST_FORGE", "unrecorded-author")
                .args(["commit", "--ref", "heads/main", "-m", "b.txt"])
                .output()
                .unwrap(),
            "commit by an unrecorded author",
        );
        support::ok(
            &as_sender(
                repo,
                "",
                &["seal", "--allow-no-audit", "--ref", "heads/main"],
            ),
            "seal",
        );
    });
    delivery.assert_advances("an author key nobody recorded");
}
