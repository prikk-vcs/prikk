// SPDX-License-Identifier: Apache-2.0
//! **The real-kill sweep (0.59.0 K3).** For each writer: run it under `ptrace`, kill it with `SIGKILL` at every mutating syscall it issues (each ordinal
//! in turn, on a fresh copy of the prepared repository), then recover as a user would, and require that the repository ends sound.
//!
//! **Linux x86_64 only** (`prikk_test_support::ptrace_sweep`); the Windows and macOS gap is stated in the durability page, not hidden by a skip.
//! **Three limits, said once here and in the table:** it kills a process at a syscall boundary; it is not power loss (the failpoint rows hold fsync
//! order); and it does not tear a write inside one syscall (the direct restore tests hold that). The kill at syscall *exit* is a mode of the driver and
//! is not swept (K1 measured that it reaches no state the entry sweep does not).
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

#[path = "real_kill_sweep/advance.rs"]
mod advance;
#[path = "real_kill_sweep/checked_out.rs"]
mod checked_out;
#[path = "real_kill_sweep/g3.rs"]
mod g3;
#[path = "real_kill_sweep/harness.rs"]
mod harness;
#[path = "real_kill_sweep/imports.rs"]
mod imports;
#[path = "real_kill_sweep/inventory.rs"]
mod inventory;
#[path = "real_kill_sweep/rerun_files.rs"]
mod rerun_files;
#[path = "real_kill_sweep/routes.rs"]
mod routes;
#[path = "real_kill_sweep/s2.rs"]
mod s2;
#[path = "real_kill_sweep/shapes.rs"]
mod shapes;
#[path = "real_kill_sweep/switched.rs"]
mod switched;
#[path = "real_kill_sweep/torn_log.rs"]
mod torn_log;
#[path = "real_kill_sweep/unaccept.rs"]
mod unaccept;
#[path = "real_kill_sweep/unborn.rs"]
mod unborn;

use harness::{Ctx, Shape, run_shape};

fn sweep(tag: &str, build: impl FnOnce(&Ctx) -> Shape) {
    let ctx = Ctx::new(tag);
    let shape = build(&ctx);
    run_shape(&ctx, &shape);
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// 0.71.0 Series 3b: the three importers that wait once for a chunk.
#[test]
fn bundle_import() {
    sweep("bundle-import", imports::bundle_import);
}

#[test]
fn archive_import() {
    sweep("archive-import", imports::archive_import);
}

/// 0.73.0 step 1, part 2: `received adopt`.
#[test]
fn received_adopt() {
    sweep("received-adopt", imports::received_adopt);
}

#[test]
fn sync_accept() {
    sweep("sync-accept", imports::sync_accept);
}

#[test]
fn commit() {
    sweep("commit", shapes::commit);
}

#[test]
fn seal() {
    sweep("seal", shapes::seal);
}

#[test]
fn seal_checkpoint() {
    sweep("seal_checkpoint", shapes::seal_checkpoint);
}

#[test]
fn sync_seal_batch() {
    sweep("sync_seal_batch", shapes::sync_seal);
}

/// `sync seal` of a batch that crosses a checkpoint (0.59.0 P5a1): a base of 62 sealed blocks and three claims.
#[test]
fn sync_seal_checkpoint() {
    sweep("sync_seal_checkpoint", shapes::sync_seal_checkpoint);
}

#[test]
fn uncommit() {
    sweep("uncommit", shapes::uncommit);
}

#[test]
fn repair_wal_tail() {
    sweep("repair_wal_tail", shapes::repair_wal_tail);
}

#[test]
fn repair_tails() {
    sweep("repair_tails", shapes::repair_tails);
}

#[test]
fn repair_pointer_index_tail() {
    sweep(
        "repair_pointer_index_tail",
        shapes::repair_pointer_index_tail,
    );
}

#[test]
fn repair_index() {
    sweep("repair_index", shapes::repair_index);
}

#[test]
fn tag_create() {
    sweep("tag_create", shapes::tag_create);
}

#[test]
fn branch_create() {
    sweep("branch_create", shapes::branch_create);
}

#[test]
fn branch_reopen() {
    sweep("branch_reopen", shapes::branch_reopen);
}

#[test]
fn remove_ref_candidates() {
    sweep("remove_ref_candidates", shapes::remove_ref_candidates);
}

#[test]
fn recovery_restore_cut() {
    sweep("recovery_restore_cut", shapes::restore_cut);
}

#[test]
fn recovery_restore_remove() {
    sweep("recovery_restore_remove", shapes::restore_remove);
}

#[test]
fn recovery_clear() {
    sweep("recovery_clear", shapes::recovery_clear);
}

#[test]
fn rebuild_pointer_index() {
    sweep("rebuild_pointer_index", shapes::rebuild_pointer_index);
}

#[test]
fn rebuild_caches() {
    sweep("rebuild_caches", shapes::rebuild_caches);
}

#[test]
fn ref_complete() {
    sweep("ref_complete", shapes::ref_complete);
}

/// 0.73.0 step 1, part 7: `ref complete` over the torn end of its own publication saves it in the recovery log and cuts it: the save and the cut are writes of their own.
#[test]
fn ref_complete_over_its_own_torn_end_of_12_bytes() {
    sweep("ref_complete_torn_12", |ctx| {
        shapes::ref_complete_over_a_torn_end(ctx, "ref-complete-torn-12", Some(12))
    });
}

#[test]
fn ref_complete_over_its_own_torn_end_of_one_byte_less_than_the_record() {
    sweep("ref_complete_torn_m1", |ctx| {
        shapes::ref_complete_over_a_torn_end(ctx, "ref-complete-torn-m1", None)
    });
}

#[test]
fn discard_damaged_commits() {
    sweep("discard_damaged_commits", shapes::discard_damaged_commits);
}

#[test]
fn restore_queue_target() {
    sweep("restore_queue_target", shapes::restore_queue_target);
}

#[test]
fn compact_pointer_index() {
    sweep("compact_pointer_index", shapes::compact_pointer_index);
}

#[test]
fn switch_refused_w2() {
    sweep("switch_refused_w2", shapes::switch_refused);
}

#[test]
fn cancel_import() {
    sweep("cancel_import", shapes::cancel_import);
}

#[test]
fn cancel_import_of_a_published_tip() {
    sweep(
        "cancel_import_of_a_published_tip",
        s2::cancel_import_published,
    );
}

#[test]
fn recovery_restore_of_uncommit() {
    sweep("recovery_restore_of_uncommit", shapes::restore_of_uncommit);
}

#[test]
fn recovery_restore_of_discard() {
    sweep("recovery_restore_of_discard", shapes::restore_of_discard);
}

#[test]
fn recovery_restore_of_rebuild_shortened_slot() {
    sweep(
        "recovery_restore_of_rebuild_shortened_slot",
        shapes::restore_of_rebuild_shortened_slot,
    );
}

#[test]
fn recovery_restore_of_restore_queue_target() {
    sweep(
        "recovery_restore_of_restore_queue_target",
        shapes::restore_of_restore_queue_target,
    );
}

#[test]
fn compact_received_index() {
    sweep("compact_received_index", shapes::compact_received_index);
}

/// 0.61.0 Series 2 part 5 (RFC 172 §4): a trust change in a format-9 repository is one append to the chain; every ordinal of `trust maintainer add` and `remove`.
#[test]
fn trust_maintainer_add() {
    sweep("trust_maintainer_add", shapes::trust_maintainer_add);
}

#[test]
fn trust_maintainer_remove() {
    sweep("trust_maintainer_remove", shapes::trust_maintainer_remove);
}

/// 0.61.0 Series 3 part 5 (RFC 172 §4): the same append for a `Retire` and a `Rotate` record; every ordinal.
#[test]
fn trust_maintainer_retire() {
    sweep("trust_maintainer_retire", shapes::trust_maintainer_retire);
}

/// 0.69.0 Series 1d (ruling 5 of the 1c review): the move of a retired key's point is the same append, of a `MovePointEarlier` record, in a format-11 repository; every ordinal.
#[test]
fn trust_maintainer_move_earlier() {
    sweep(
        "trust_maintainer_move_earlier",
        shapes::trust_maintainer_move_earlier,
    );
}

/// 0.72.0 Series 3: the retirement of an AUTHOR key is the same append, of a `RetireAuthor` record, in a format-12 repository; every ordinal.
/// 0.72.0 Series 3: the verbs that write the log of work taken back.
#[test]
fn sync_unaccept() {
    sweep("sync_unaccept", unaccept::sync_unaccept);
}

#[test]
fn sync_accept_again() {
    sweep("sync_accept_again", unaccept::sync_accept_again);
}

#[test]
fn doctor_unaccept_all() {
    sweep("doctor_unaccept_all", unaccept::doctor_unaccept_all);
}

#[test]
fn trust_author_retire() {
    sweep("trust_author_retire", shapes::trust_author_retire);
}

/// 0.72.0 Series 3: the step to format 12 rewrites the marker alone; every ordinal.
#[test]
fn format_upgrade_to_12() {
    sweep("format_upgrade_to_12", shapes::format_upgrade_to_12);
}

/// 0.73.0 part 8: the step to 12 keeps the log it finds, whatever it holds; every ordinal, over an incomplete end and over damage inside.
#[test]
fn format_upgrade_to_12_over_a_torn_log() {
    sweep(
        "format_upgrade_to_12_over_a_torn_log",
        unaccept::format_upgrade_over_a_torn_log,
    );
}

#[test]
fn format_upgrade_to_12_over_a_damaged_log() {
    sweep(
        "format_upgrade_to_12_over_a_damaged_log",
        unaccept::format_upgrade_over_a_damaged_log,
    );
}

#[test]
fn trust_maintainer_rotate() {
    sweep("trust_maintainer_rotate", shapes::trust_maintainer_rotate);
}

/// 0.61.0 Series 4 part 4 (RFC 172 §4): `trust apply` is one append of a signed record; every ordinal.
#[test]
fn trust_apply() {
    sweep("trust_apply", shapes::trust_apply);
}

/// 0.61.0 Series 5 part 2 (RFC 172 §4): `trust import` is several writes; every ordinal leaves nothing or a prefix of the file's record, and the rerun completes it.
#[test]
fn trust_import() {
    sweep("trust_import", shapes::trust_import);
}

#[test]
fn compact_trust_policy() {
    sweep("compact_trust_policy", shapes::compact_trust_policy);
}

/// The W3 producers' refusals: each of the four, for each shape of held path (a queued new file, an edit, a deletion). An adoption of `n.txt` leaves a
/// queued deletion of `p.txt` as it was (nothing to refuse), so that row is not a refusal and is not swept.
fn w3(tag: &str, build: fn(&Ctx, shapes::Held) -> Shape, skip_deletion: bool) {
    for held in shapes::HELD {
        if skip_deletion && held == shapes::Held::Deletion {
            continue;
        }
        let ctx = Ctx::new(&format!("{tag}-{held:?}"));
        let shape = build(&ctx, held);
        run_shape(&ctx, &shape);
        let _ = std::fs::remove_dir_all(&ctx.root);
    }
}

#[test]
fn w3_merge_refusal() {
    w3("w3-merge", shapes::w3_merge, false);
}

#[test]
fn w3_archive_adopt_refusal() {
    w3("w3-archive", shapes::w3_archive_adopt, true);
}

#[test]
fn w3_bundle_adopt_refusal() {
    w3("w3-bundle", shapes::w3_bundle_adopt, true);
}

#[test]
fn w3_branch_create_refusal() {
    w3("w3-branch", shapes::w3_branch_create, false);
}

/// 0.63.0 Series 3c G1: the first `bundle import --adopt` into a repository `setup` made, killed at every ordinal. Where the kill leaves the marker,
/// the command `commit` names is run first and must work; then the adoption again leaves the tree a clean run leaves, and `commit` works.
#[test]
fn bundle_adopt_onto_the_unborn_current_branch() {
    sweep(
        "bundle_adopt_onto_the_unborn_current_branch",
        unborn::bundle_adopt,
    );
}

/// RFC 154 (0.70.0 Part 4): `bundle import --adopt` of a bundle that carries the sender's records, onto a branch the receiver already holds, on a
/// receiver with **no maintainer key**, killed at every ordinal. The same import again ends complete, `verify` 0, and the repository works. The
/// current branch: the publication, the files, and the switch marker between them.
#[test]
fn bundle_advance_of_the_current_branch_on_a_keyless_receiver() {
    sweep(
        "bundle_advance_of_the_current_branch_on_a_keyless_receiver",
        |ctx| advance::advance(ctx, true),
    );
}

/// **The same `bundle import --adopt` again writes the files** (0.70.0 fix round): killed at every mutating syscall, the locks cleared, `ref complete` run where the import
/// names it, and then **only** the same import again: every file of the tip is in the worktree, `verify` is 0 and a commit works. A receiver with no key and a bundle
/// with the sender's records, and a receiver with its own key and a plain bundle; each for a first adoption and for an advance.
#[test]
fn bundle_import_again_writes_the_files_keyless_first_adoption() {
    sweep(
        "bundle_import_again_writes_the_files_keyless_first_adoption",
        |ctx| rerun_files::rerun(ctx, true, false, rerun_files::Delivery::Creates),
    );
}

#[test]
fn bundle_import_again_writes_the_files_keyless_advance() {
    sweep(
        "bundle_import_again_writes_the_files_keyless_advance",
        |ctx| rerun_files::rerun(ctx, true, true, rerun_files::Delivery::Creates),
    );
}

#[test]
fn bundle_import_again_writes_the_files_own_key_first_adoption() {
    sweep(
        "bundle_import_again_writes_the_files_own_key_first_adoption",
        |ctx| rerun_files::rerun(ctx, false, false, rerun_files::Delivery::Creates),
    );
}

#[test]
fn bundle_import_again_writes_the_files_own_key_advance() {
    sweep(
        "bundle_import_again_writes_the_files_own_key_advance",
        |ctx| rerun_files::rerun(ctx, false, true, rerun_files::Delivery::Creates),
    );
}

/// **The same import again finishes a delivery that edits, deletes and creates** (0.70.0 fix 5, review 100 §2.2): the earlier rows delivered files that were only created, so a file the
/// stopped run wrote was never one the receiver already held. Here the delivery edits `g1.txt`, deletes `g2.txt` and creates `g3.txt`; killed at every mutating syscall, the same import
/// again (and nothing else) ends with the delivery's files, `verify` 0, no marker and a commit that works.
#[test]
fn bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_keyless() {
    sweep(
        "bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_keyless",
        |ctx| rerun_files::rerun(ctx, true, true, rerun_files::Delivery::EditsDeletesCreates),
    );
}

#[test]
fn bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_own_key() {
    sweep(
        "bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_own_key",
        |ctx| rerun_files::rerun(ctx, false, true, rerun_files::Delivery::EditsDeletesCreates),
    );
}

/// **A file the user changed is kept; a worktree no interruption left is not the import's business** (0.70.0 fix round).
#[test]
fn bundle_import_again_keeps_a_changed_file_and_leaves_a_clean_import_alone() {
    let ctx = harness::Ctx::new("bundle_import_again_keeps_a_changed_file");
    rerun_files::changed_file_is_kept(&ctx);
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// **Each way the sentence names works for the kind of file it is named for** (0.70.0 fix 5, review 100 §2.4): a file the new state holds, changed or moved aside, and one it does not hold.
#[test]
fn bundle_import_again_the_ways_its_sentence_names_work_for_each_kind_of_file() {
    let ctx = harness::Ctx::new("bundle_import_again_ways_for_each_kind");
    rerun_files::the_ways_the_sentence_names_work_for_each_kind(&ctx);
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// **A rerun that only finishes a publication says so** (0.70.0 fix round), and writes the files.
#[test]
fn bundle_import_again_says_it_finished_an_interrupted_publication() {
    let ctx = harness::Ctx::new("bundle_import_again_says_finished");
    rerun_files::finished_publication_is_said_so(&ctx);
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// **The archive route on a receiver with no key** (0.70.0 Part 5): a cut inside the publication leaves the pointer ahead of the log at some ordinals; `verify`
/// names the same import again and `prikk doctor --cancel-import` (the import's own journal is present), and the same import again ends as a clean adoption does.
#[test]
fn archive_adopt_into_a_new_repository_cut_inside_its_publication_is_finished_by_the_same_import() {
    let ctx = Ctx::new("archive-adopt-leads");
    let found = advance::archive_adopt_leads(&ctx);
    eprintln!(
        "ARCHIVE-ADOPT: {} ordinals, pointer ahead of the log at {:?}",
        found.total, found.leads
    );
    let _ = std::fs::remove_dir_all(&ctx.root);
    assert!(
        found.total > 100,
        "the trace is too short to mean anything: {}",
        found.total
    );
    assert!(
        !found.leads.is_empty(),
        "no ordinal leaves a lead: the sentence's archive clause would be unreachable"
    );
    assert!(found.problems.is_empty(), "{:#?}", found.problems);
}

/// The same, for a branch that is not the current one: the publication alone.
#[test]
fn bundle_advance_of_another_branch_on_a_keyless_receiver() {
    sweep(
        "bundle_advance_of_another_branch_on_a_keyless_receiver",
        |ctx| advance::advance(ctx, false),
    );
}

/// 0.63.0 Series 3c, the state G1 must not change, and Series 3d's two windows: `branch switch heads/main` (unborn, current) from a record behind it
/// deletes the files of the branch the record names; killed at every ordinal, the same switch again finishes, and the repository works.
#[test]
fn self_switch_from_a_record_behind() {
    sweep(
        "self_switch_from_a_record_behind",
        unborn::self_switch_from_a_record_behind,
    );
}

/// 0.63.0 Series 3d H4: `branch switch` between two published branches, killed at every ordinal, in both directions. After the kill no advice, followed,
/// queues anything (the user changed nothing), nor does a plain commit after it; then the way out `commit` and `doctor` name, and the switch again,
/// leave a clean switch's tree.
#[test]
fn switch_to_a_branch_with_more() {
    sweep(
        "switch_to_a_branch_with_more",
        switched::to_a_branch_with_more,
    );
}

#[test]
fn switch_to_a_branch_with_less() {
    sweep(
        "switch_to_a_branch_with_less",
        switched::to_a_branch_with_less,
    );
}

/// 0.63.0 Series 3e J2: the writers that record and then clear, killed at every ordinal (see `checked_out`).
#[test]
fn checkout_patch_materialize() {
    sweep("checkout_patch_materialize", checked_out::checkout);
}

#[test]
fn checkout_patch_materialize_delete() {
    sweep(
        "checkout_patch_materialize_delete",
        checked_out::checkout_deleting,
    );
}

#[test]
fn checkout_snapshot_materialize() {
    sweep(
        "checkout_snapshot_materialize",
        checked_out::snapshot_checkout,
    );
}

#[test]
fn merge_onto_the_current_branch() {
    sweep(
        "merge_onto_the_current_branch",
        checked_out::merge_onto_the_current_branch,
    );
}

/// **A control that can fail.** The sweep, run over a "writer" that is unsound between two of its own syscalls, ends red at exactly those ordinals (the
/// WAL is empty after the first `open(..., "wb")` and until the `write`), and sound at the others. If this test goes green with the harness's checks
/// weakened, the sweep cannot see damage.
#[test]
fn the_sweep_flags_a_writer_that_is_unsound_between_its_syscalls() {
    let ctx = Ctx::new("control");
    let shape = shapes::control_destroyer(&ctx);
    let outcome = harness::sweep(&ctx, &shape);
    eprintln!("{}", harness::summary(&shape, &outcome));
    assert_eq!(outcome.ordinals, 4, "{:?}", outcome.x);
    let unsound: Vec<&str> = outcome
        .x
        .iter()
        .map(|line| line.split_whitespace().nth(1).unwrap())
        .collect();
    assert_eq!(
        unsound,
        ["2", "3"],
        "the two ordinals between the emptying and the write: {:?}",
        outcome.x
    );
    assert_eq!(
        outcome.a + outcome.l + outcome.f + outcome.n,
        2,
        "the other two ordinals are sound"
    );
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// `init`'s sweep. It was red at ordinal 221 of 228 until 0.59.0 step K4 (K3's finding: a kill between creating `.prikk/FORMAT` and writing the format
/// number left an empty marker that every command refused and none cleared); the marker is now written last, through a temporary and a rename.
#[test]
fn init() {
    sweep("init", shapes::init);
}

/// `init --repository-format 8`'s sweep (0.62.0 Series 1): every ordinal, the rerun with the same flag leaves a format-8 repository that verifies.
#[test]
fn init_at_format_8() {
    sweep("init_at_format_8", shapes::init_at_format_8);
}

/// `init --repository-format 9` and `10` (0.63.0 Series 3 D1: every format `init` writes has its row, and each judges "the repository works").
#[test]
fn init_at_format_9() {
    sweep("init_at_format_9", shapes::init_at_format_9);
}

#[test]
fn init_at_format_10() {
    sweep("init_at_format_10", shapes::init_at_format_10);
}

/// `format upgrade` over a format-7 repository (the marker overwritten in place); 6 and 8 beside it (0.64.0, A1: no kill leaves a trust record below format 9).
#[test]
fn format_upgrade() {
    sweep("format upgrade", shapes::format_upgrade);
}

#[test]
fn format_upgrade_from_6() {
    sweep("format upgrade from 6", shapes::format_upgrade_from_6);
}

#[test]
fn format_upgrade_from_8() {
    sweep("format upgrade from 8", shapes::format_upgrade_from_8);
}

/// `format upgrade` over a populated repository whose marker is lost (the marker written through a temporary and a rename).
#[test]
fn format_upgrade_lost_marker() {
    sweep(
        "format upgrade (lost marker)",
        shapes::format_upgrade_lost_marker,
    );
}

/// The same where the chain is two records ahead of its anchor: the anchor is written, then the marker.
#[test]
fn format_upgrade_lost_marker_behind_anchor() {
    sweep(
        "format upgrade (lost marker, anchor behind)",
        shapes::format_upgrade_lost_marker_behind_anchor,
    );
}

/// `setup` in an empty directory with no keys (a temporary `HOME`, test keys only). Red at 271 of 273 ordinals until 0.59.0 step K6 (K5's finding: a kill
/// left a `.prikk` that a rerun refused, naming a command that could not work, and a part-written key file in the user's key directory). Now a rerun
/// finishes, or refuses naming the files to remove (which the sweep removes) or the one `trust maintainer add` that adopts the keys.
#[test]
fn setup() {
    sweep("setup", shapes::setup);
}

/// `key generate --out` (a temporary `HOME`; the seed is a test key). Red at 5 of 14 ordinals until K6: the seed and its key-id file are now published whole
/// by a no-replace rename, so a kill leaves a file absent or whole, and the key-id file with no seed beside it names the file to remove.
#[test]
fn key_generate() {
    sweep("key generate --out", shapes::key_generate);
}

/// **The inventory against the CLI's own verb list.** Every verb `prikk --help` lists is in the table, every table verb is listed, every swept test
/// named in the table exists in this file, and every `NotSwept` reason says something. A new verb fails here until it is placed.
#[test]
fn every_verb_of_the_cli_is_swept_or_named_with_its_reason() {
    let ctx = Ctx::new("inventory");
    let help = harness::text(&ctx.out(&ctx.root, &["--help"]));
    let listed: std::collections::BTreeSet<&str> = help
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("  ")?;
            let (verb, description) = rest.split_once(' ')?;
            (!verb.is_empty()
                && !verb.starts_with(' ')
                && description.starts_with(' ')
                && !line.starts_with("   "))
            .then_some(verb)
        })
        .collect();
    let table: std::collections::BTreeSet<&str> =
        inventory::VERBS.iter().map(|(verb, _)| *verb).collect();
    assert!(listed.len() > 30, "the verb list was not read: {help}");
    assert_eq!(
        listed.difference(&table).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "a verb of `prikk --help` is not in the inventory (add it, swept or with its reason)"
    );
    assert_eq!(
        table.difference(&listed).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "the inventory names a verb `prikk --help` does not list"
    );
    let source = include_str!("real_kill_sweep.rs");
    for (verb, status) in inventory::VERBS {
        match status {
            inventory::Status::Swept(tests) | inventory::Status::Partly(tests, _) => {
                if let inventory::Status::Partly(_, rest) = status {
                    assert!(rest.len() > 40, "{verb}: the unswept part needs a reason");
                }
                assert!(!tests.is_empty(), "{verb}: no tests named");
                for test in *tests {
                    assert!(
                        source.contains(&format!("{test} =>"))
                            || source.contains(&format!("fn {test}(")),
                        "{verb}: the swept test `{test}` does not exist in real_kill_sweep.rs"
                    );
                }
            }
            inventory::Status::NotSwept(reason) => {
                assert!(reason.len() > 40, "{verb}: a reason is a sentence");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// **The driver's two refusals, each with its reason in the message.** A traced process that creates a task ends the run (the ordinal is counted across
/// tasks in arrival order, deterministic only for a single-threaded writer), and one that issues a syscall the closed table does not classify ends it
/// naming the number and the name.
#[test]
fn the_driver_refuses_a_created_task_and_an_unclassified_syscall() {
    use prikk_test_support::ptrace_sweep::{TraceError, When, trace};
    let ctx = Ctx::new("driver-refusals");
    let sink = ctx.root.join("out.txt");

    let mut forks = std::process::Command::new("sh");
    forks
        .args(["-c", "/bin/true; /bin/true"])
        .current_dir(&ctx.root);
    match trace(&forks, &sink, None, When::Entry) {
        Err(TraceError::TaskCreated { event }) => {
            assert!([1, 2, 3].contains(&event), "clone, fork or vfork: {event}")
        }
        other => panic!("a command that forks must be refused: {other:?}"),
    }

    let mut unclassified = std::process::Command::new("python3");
    unclassified
        .args(["-I", "-c", "import os; os.sync()"])
        .current_dir(&ctx.root);
    match trace(&unclassified, &sink, None, When::Entry) {
        Err(error @ TraceError::Unclassified(_)) => {
            let message = error.to_string();
            assert!(
                message.contains("162 (sync"),
                "the number and the name: {message}"
            );
        }
        other => panic!("`sync` is not in the table and must stop the run: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// **The reference (K3 item 8): the reviewer's kit's seven commands, counted by the Rust driver.** The kit (`sctrace.c`, a hand list of mutating
/// syscalls) counts 708 ordinals: 67, 105, 94, 187, 37, 91 and 127 (the 94 is a seal of the 64th Block, which the kit calls a checkpoint seal and is not one: see `seal_the_64th_block_as_the_kit_has_it`). The driver's closed table counts the same, **plus one**: `sync seal` issues one
/// `fchmod` (it materialises a file's mode), which the kit's list does not contain. Seven commands, 709 ordinals; the one extra is a chmod, and it is
/// why the table is closed. **Perturb:** take `fchmod` out of the mutating list and `sync seal` loses one ordinal (the kit counted 187 without it).
/// **0.59.0 P5b3a (option C) moved every count down by the lock syncs it removed** (a lock's creation and removal no longer sync a directory, and `fsync` is
/// one of the driver's mutating syscalls): the kit's 67, 105, 94, 188, 37, 91, 127 (709 with the chmod) are 63, 89, 80, 154, 35, 89, 117 (627). The classes
/// are the control, not the totals: every sweep's X is 0, and the F class (a lock whose body was not written) is unchanged in every sweep.
#[test]
fn the_driver_counts_what_the_kit_counted_and_the_chmod_the_kit_missed() {
    let ctx = Ctx::new("kit-reference");
    let counts: Vec<(&str, u64, u64)> = vec![
        (
            "commit",
            harness::dry_count(&ctx, &shapes::commit(&ctx)),
            // 0.64.0 Series 2i: 63 -> 66. A command that reads a worktree file's mode first asks the filesystem whether it keeps one: an anonymous file
            // (`O_TMPFILE`) made and set `0700` and `0600`, three mutating syscalls that leave nothing behind (a kill at one is a kill before the command began).
            // The same three in `sync seal` (154 -> 157) and `uncommit` (35 -> 38); the commands that read no worktree file's mode keep their count (the commit-index
            // check that `doctor` and `verify` make compares a stat and reads no mode, so it asks nothing).
            // 0.67.0 Series 3 D: 66 -> 65, the `note:` line that only promised is no longer written to the standard output (one `write`).
            65,
        ),
        // 0.66.0: 89 -> 94. This seal is the repository's first with a trusted-history cache, so it creates it (a replace: create, write, sync, rename,
        // sync). A seal that finds one appends to it, one `write` (the 64th below, 80 -> 81). `sync seal` creates it at its first claim and appends after
        // (157 -> 164). The total: 637 -> 650.
        // 0.67.0 Series 3 D: each seal 1 fewer (94 -> 93, 81 -> 80): `note: audit plugins remain later PRs` is no longer written. 650 -> 647.
        ("seal", harness::dry_count(&ctx, &shapes::seal(&ctx)), 93),
        (
            "seal of the 64th block (the kit's \"checkpoint seal\": it is not one, checkpoints are the 1st and the 65th)",
            harness::dry_count(&ctx, &shapes::seal_the_64th_block_as_the_kit_has_it(&ctx)),
            80,
        ),
        (
            "sync seal (the kit: 187; plus one fchmod; less the lock syncs)",
            harness::dry_count(&ctx, &shapes::sync_seal(&ctx)),
            164,
        ),
        (
            "uncommit",
            harness::dry_count(&ctx, &shapes::uncommit(&ctx)),
            38,
        ),
        // 0.61.0 Series 1 part 4: 89 and 117 before, one fewer each: `doctor` prints `verify`'s text, and the retired `object temp warnings: 0` line was one `write`
        // of the standard output (a mutating syscall the driver counts), which a repository with no temporary file no longer prints.
        (
            "--repair-wal-tail",
            harness::dry_count(&ctx, &shapes::repair_wal_tail(&ctx)),
            // 0.63.0 Series 2 A3 made it 89 (a `trailing partial trust anchor bytes: 0` line on every clean repository); Series 2b: the anchor's row is quiet while whole, as the chain's and the witness's are: 88 again.
            88,
        ),
        (
            "--repair-tails",
            harness::dry_count(&ctx, &shapes::repair_tails(&ctx)),
            // 0.61.0 Series 2 part 5: 116 -> 117: `--repair-tails` prints one line per file it covers, and the trust chain is the eleventh. P6: 117 -> 118, the chain's witness is the twelfth.
            // 0.63.0 Series 2 A3: 118 -> 120; Series 2b: 119: the anchor is the thirteenth file (`trust anchor: nothing to repair`), and `verify`'s text carries no line for it while it is whole.
            // 0.72.0 Series 3: 119 -> 120: the log of work taken back is the fourteenth file (`unaccepted log: nothing to repair`, a line on every repository).
            120,
        ),
    ];
    for (name, got, _) in &counts {
        eprintln!("KIT {name}: {got}");
    }
    for (name, got, want) in &counts {
        assert_eq!(got, want, "{name}");
    }
    // 0.72.0 Series 3: 647 -> 648 (`--repair-tails` prints one line more).
    assert_eq!(counts.iter().map(|c| c.1).sum::<u64>(), 648);
    let _ = std::fs::remove_dir_all(&ctx.root);
}

/// **0.73.0 step 1, part 7: the kill sweeps gain leftovers.** Where a kill lands between a publication's pointer write and its log write, the log gets a torn record
/// of 1 byte, of 12 bytes and of one byte less than the record, and the person goes on: what `verify` names works, the command again or the command it names works, and the
/// repository ends sound. The shapes publish a ref: `seal`, `branch create`, `tag create`, and the two adopting imports.
fn torn(tag: &str, resumes: bool, build: impl FnOnce(&Ctx) -> Shape) {
    let ctx = Ctx::new(tag);
    let shape = build(&ctx);
    let leftovers = torn_log::sweep(&ctx, &shape, resumes);
    eprintln!("TORN {:<30} leftovers {leftovers}", shape.name);
    assert!(
        leftovers >= 3,
        "{}: the sweep met no state that a pointer leads the log in ({leftovers} leftover(s))",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&ctx.root);
}

#[test]
fn torn_log_seal() {
    torn("torn-seal", false, shapes::seal);
}

#[test]
fn torn_log_branch_create() {
    torn("torn-branch-create", false, shapes::branch_create);
}

#[test]
fn torn_log_tag_create() {
    torn("torn-tag-create", false, shapes::tag_create);
}

#[test]
fn torn_log_bundle_adopt() {
    torn("torn-bundle-adopt", false, torn_log::bundle_adopt);
}

#[test]
fn torn_log_archive_adopt() {
    torn("torn-archive-adopt", true, torn_log::archive_adopt);
}

/// 0.73.0, round 2 item 3.1: an adopting `archive import` of two branches stopped at each write, with a 12-byte end on each appended file (or none): `verify` and `doctor` name the stopped import
/// first, and every command either names, run on a copy, exits 0 or is named in a sentence that says the import comes first. Fails where a writer is named without it (0.73.0 before this item: `branch
/// switch`, `doctor --repair-index` and `--repair-pointer-index-tail` refused beside the journal), and where no state names a writer at all (the control would then judge nothing).
#[test]
fn a_stopped_import_comes_first_in_every_sentence_that_names_a_writer() {
    let ctx = harness::Ctx::new("import-comes-first");
    let shape = torn_log::archive_adopt_two_branches(&ctx);
    let said = torn_log::import_comes_first_sweep(&ctx, &shape);
    assert!(
        said > 0,
        "no state of the stopped import named a writer: the control judged nothing"
    );
}

#[test]
fn torn_log_archive_adopt_two_branches() {
    torn(
        "torn-archive-adopt-two",
        true,
        torn_log::archive_adopt_two_branches,
    );
}
