// SPDX-License-Identifier: Apache-2.0
//! **The writer inventory (K3 ruling 6).** Every top-level verb of the CLI, each either swept (by tests that exist in `real_kill_sweep.rs`) or named with
//! the reason it is not. It is checked against the CLI's own verb list (`prikk --help`), so **a new verb fails this test until it is placed**.
//!
//! A `NotSwept` reason is a statement, not a promise: where the reason is "not measured", it says so, and the verb is listed under the crash-points
//! row of the ROADMAP rather than left out.

pub enum Status {
    /// Swept in full: the verb's writing paths (those named) have their tests.
    Swept(&'static [&'static str]),
    /// Some of the verb's paths are swept (the tests), the rest are not (the reason).
    Partly(&'static [&'static str], &'static str),
    /// Not swept, and why.
    NotSwept(&'static str),
}

use Status::{NotSwept, Partly, Swept};

const READS: &str = "reads: it writes no history, ref, queue or worktree byte; like the W2 refusal it may take a lock or rewrite a derived cache, whose kill states (a stale lock, a temp file) the sweep measures there (classes L, F and the leftover-temp count) and not again per read command";
const OUTPUT_ONLY: &str = "not measured: it writes a file the user names, outside `.prikk`, and may take a lock; a kill leaves a partial output file, which the durable-output tests (`dc44_bundle_export_durability`, `durable_output`) hold";

pub const VERBS: &[(&str, Status)] = &[
    ("setup", Swept(&["setup"])),
    (
        "init",
        Swept(&[
            "init",
            "init_at_format_8",
            "init_at_format_9",
            "init_at_format_10",
        ]),
    ),
    (
        "key",
        Partly(
            &["key_generate"],
            "`key generate` without `--out` prints a seed and writes nothing, and `key public` and `key status` read",
        ),
    ),
    (
        "config",
        NotSwept("not measured: writes one setting, and no sweep has been built for it"),
    ),
    ("status", NotSwept(READS)),
    ("worktree-status", NotSwept(READS)),
    ("commit", Swept(&["commit"])),
    (
        "uncommit",
        Swept(&["uncommit", "recovery_restore_of_uncommit"]),
    ),
    (
        "mv",
        NotSwept("not measured: one append of a rename declaration"),
    ),
    ("seal", Swept(&["seal", "seal_checkpoint"])),
    ("log", NotSwept(READS)),
    ("show", NotSwept(READS)),
    ("diff", NotSwept(READS)),
    ("tree", NotSwept(READS)),
    ("cat", NotSwept(OUTPUT_ONLY)),
    ("extract", NotSwept(OUTPUT_ONLY)),
    (
        "checkout",
        Partly(
            &[
                "checkout_patch_materialize",
                "checkout_patch_materialize_delete",
                "checkout_snapshot_materialize",
            ],
            "`--patch-materialize` (a file added and a file's mode changed), `--patch-materialize-delete` (a file added and a file deleted) and `--snapshot-materialize` are swept; the plan modes read",
        ),
    ),
    (
        "branch",
        Partly(
            &[
                "branch_create",
                "branch_reopen",
                "switch_refused_w2",
                "self_switch_from_a_record_behind",
                "switch_to_a_branch_with_more",
                "switch_to_a_branch_with_less",
                "w3_branch_create_refusal",
            ],
            "`branch close` is not measured, since no sweep has been built for it; `branch list` reads",
        ),
    ),
    ("tag", Swept(&["tag_create"])),
    ("ref", Swept(&["ref_complete"])),
    (
        "bundle",
        Partly(
            &[
                "bundle_adopt_onto_the_unborn_current_branch",
                "bundle_advance_of_the_current_branch_on_a_keyless_receiver",
                "bundle_advance_of_another_branch_on_a_keyless_receiver",
                "bundle_import_again_writes_the_files_keyless_first_adoption",
                "bundle_import_again_writes_the_files_keyless_advance",
                "bundle_import_again_writes_the_files_own_key_first_adoption",
                "bundle_import_again_writes_the_files_own_key_advance",
                "bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_keyless",
                "bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_own_key",
                "bundle_import_again_keeps_a_changed_file_and_leaves_a_clean_import_alone",
                "bundle_import_again_says_it_finished_an_interrupted_publication",
                "bundle_import_again_the_ways_its_sentence_names_work_for_each_kind_of_file",
                "w3_bundle_adopt_refusal",
            ],
            "`bundle import` killed mid-import has its own real-kill row; `bundle export` is an output file",
        ),
    ),
    (
        "archive",
        Partly(
            &[
                "cancel_import",
                "cancel_import_of_a_published_tip",
                "w3_archive_adopt_refusal",
                "archive_adopt_into_a_new_repository_cut_inside_its_publication_is_finished_by_the_same_import",
            ],
            "`archive import` end to end has its own real-kill row; `archive export` is an output file",
        ),
    ),
    (
        "sync",
        Partly(
            &[
                "sync_seal_batch",
                "sync_seal_checkpoint",
                "sync_accept",
                "sync_unaccept",
                "sync_accept_again",
            ],
            "`sync adopt-tag` and the rest are not measured; `sync accept` (also of an artifact that brings taken-back work back, 0.72.0), `sync unaccept` and `sync seal` rows have their own real-kill tests",
        ),
    ),
    (
        "received",
        Partly(
            &["received_adopt"],
            "`received adopt` is swept; `received remove` is not measured: it removes a received ref's pointer record",
        ),
    ),
    (
        "trust",
        Partly(
            &[
                "trust_maintainer_add",
                "trust_maintainer_remove",
                "trust_maintainer_retire",
                "trust_maintainer_move_earlier",
                "trust_author_retire",
                "trust_maintainer_rotate",
                "trust_apply",
                "trust_import",
            ],
            "`trust maintainer add`, `remove`, `retire` and `rotate`, `trust author retire` (0.72.0, format 12), `trust apply` and `trust import` (several writes, each a prefix of the file's record), in a format-9 repository (one append to the chain, 0.61.0) are swept, and so is the move of a retired key's point (`retire --at` of a retired key) in a format-11 repository (0.69.0); the same verbs in a format-6, 7 or 8 repository (a snapshot appended to the policy and its generation log) are not measured",
        ),
    ),
    ("merge-plan", NotSwept(READS)),
    ("merge-evidence", NotSwept(READS)),
    (
        "merge",
        Partly(
            &["w3_merge_refusal", "merge_onto_the_current_branch"],
            "a merge into the published current branch is swept; a merge into a branch that is not current writes no worktree file and is not measured",
        ),
    ),
    ("inverse-plan", NotSwept(READS)),
    ("rollback-preview", NotSwept(READS)),
    (
        "rollback-draft",
        NotSwept("not measured: queues a patch (the append the `commit` sweep measures)"),
    ),
    ("rollback-draft-verify", NotSwept(READS)),
    ("verify", NotSwept(READS)),
    (
        "doctor",
        Swept(&[
            "repair_wal_tail",
            "repair_tails",
            "repair_pointer_index_tail",
            "repair_index",
            "rebuild_pointer_index",
            "rebuild_caches",
            "discard_damaged_commits",
            "restore_queue_target",
            "remove_ref_candidates",
            "recovery_restore_cut",
            "recovery_restore_remove",
            "recovery_clear",
            "cancel_import",
            "cancel_import_of_a_published_tip",
            "recovery_restore_of_uncommit",
            "recovery_restore_of_discard",
            "recovery_restore_of_rebuild_shortened_slot",
            "recovery_restore_of_restore_queue_target",
            "doctor_unaccept_all",
        ]),
    ),
    (
        "unlock",
        NotSwept(
            "not measured: removes lock files, the one write the sweep's own recovery uses at every ordinal",
        ),
    ),
    (
        "compact",
        Swept(&[
            "compact_pointer_index",
            "compact_received_index",
            "compact_trust_policy",
        ]),
    ),
    (
        "format",
        Swept(&[
            "format_upgrade",
            "format_upgrade_from_6",
            "format_upgrade_from_8",
            "format_upgrade_lost_marker",
            "format_upgrade_lost_marker_behind_anchor",
            "format_upgrade_to_12",
            "format_upgrade_to_12_over_a_torn_log",
            "format_upgrade_to_12_over_a_damaged_log",
        ]),
    ),
];
