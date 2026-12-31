//! RFC 130 §8 controls.
//!
//! **Every one of these moves something.** A size gate that is only ever run at its production
//! threshold against its production allowlist has never been seen to fail, and "it passes" would
//! then be a statement about the repository rather than about the gate.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::{DECLARED_LARGE_FILES, DeclaredLargeFile, LINE_LIMIT, SizeReport, run, run_with};

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root")
        .to_path_buf()
}

fn details(report: &SizeReport) -> String {
    report
        .errors
        .iter()
        .map(|error| format!("[{}] {}", error.category, error.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_real_repository_passes() {
    let report = run(&repo_root()).expect("size-check");
    assert!(report.valid, "{}", details(&report));
    assert_eq!(report.line_limit, LINE_LIMIT);
    assert_eq!(
        report.over_limit.len(),
        DECLARED_LARGE_FILES.len(),
        "every file over the line is declared and every declaration is over the line"
    );
    assert!(report.over_limit.iter().all(|file| file.declared));
}

/// Control 1: **the threshold does something.** At 1,000, `foundation/layout.rs` (1,054 lines,
/// comfortably under the real limit) crosses, is undeclared, and is named.
#[test]
fn lowering_the_threshold_names_the_file_that_crosses() {
    let report = run_with(&repo_root(), 1000, DECLARED_LARGE_FILES).expect("size-check");
    assert!(
        !report.valid,
        "a 1,000-line limit must fail this repository"
    );
    let detail = details(&report);
    assert!(
        detail.contains("crates/prikk-store/src/foundation/layout.rs"),
        "{detail}"
    );
    assert!(detail.contains("1000-line limit"), "{detail}");
    assert!(
        report
            .over_limit
            .iter()
            .any(|file| file.path.ends_with("foundation/layout.rs") && !file.declared),
        "and it appears in over_limit as undeclared"
    );
}

/// Control 2a: **an undeclared large file is named.** Removing `verify.rs`'s entry is the same
/// event as a new 1,700-line file appearing, and must read the same way.
#[test]
fn removing_a_declaration_names_its_file() {
    let thinned: Vec<DeclaredLargeFile> = DECLARED_LARGE_FILES
        .iter()
        .filter(|entry| !entry.path.ends_with("verify.rs"))
        .map(|entry| DeclaredLargeFile {
            path: entry.path,
            reason: entry.reason,
            what_would_split_it: entry.what_would_split_it,
        })
        .collect();
    let report = run_with(&repo_root(), LINE_LIMIT, &thinned).expect("size-check");
    assert!(!report.valid);
    let detail = details(&report);
    assert!(
        detail.contains("crates/prikk-store/src/verify.rs"),
        "{detail}"
    );
    assert!(
        // RFC 136 increment 2b: verify records the blocks it replay-verified, 1,680 -> 1,689 lines.
        // RFC 156 Stage 1: the new publication-trust code's row in the module doc, 1,689 -> 1,690.
        // RFC 156 §5b: its format-6 match accepts format 7 too, 1,690 -> 1,691.
        // RFC 160 F3 Addendum 1: verify reports the object containers' interrupted appends (the new field and its extraction), 1,691 -> 1,699.
        // RFC 160 F3 Addendum 2: `RepositoryVerification` is `#[non_exhaustive]`, 1,699 -> 1,700.
        // RFC 162 rule 2: the ObjectConnectivity stage, ConnectivityIssue, and verify_queued_patch_connectivity, 1,700 -> 1,786.
        // RFC 162 Addendum 1: the object/pointer-index trailing-partial and interior-damage reporting fields, and
        // reusing `default`'s own WAL replay in `verify_queued_patch_connectivity` instead of redoing it, 1,786 -> 1,837.
        // RFC 162 Addendum 1 fix 1 follow-up: `ConnectivityIssue.active_session`, so `doctor` scopes the finding to
        // one active session instead of refusing the whole repair run, 1,837 -> 1,844.
        // RFC 164 Rule B: the `AppendedFileTails` stage, `AppendedFileTailStatus`, and
        // `check_appended_file_tails` reading all seven Rule-A files directly, plus folding interior
        // damage into `has_item_failure`, 1,844 -> 2,021, then a `cargo fmt` pass, 2,021 -> 2,023.
        // RFC 164 Addendum 1: `ObjectContainerTailStatus` and `object_container_tails`, wiring N7's
        // own reporting through the same pipeline `AppendedFileTails` already uses, 2,023 -> 2,058.
        // RFC 164 round 2 Rule E: `UnreferencedRemnant`, `ReachabilityClassifier`, and the
        // reachability-aware `verify_block_payload`/`ensure_object_exists` rewrite, 2,058 -> 2,148.
        // RFC 165 R5: the ref log as an eighth `AppendedFileTails` row (`ref_log_tail_status`,
        // wired into `check_appended_file_tails` and its own destructuring), 2,148 -> 2,171.
        // RFC 166 D3/D6: the `CommitWitness` stage (enum variant, its stage-running code, the
        // `commit_witness_verdict` field, `has_commit_witness_integrity_issue`/`has_commit_witness_
        // warning`, and `active_ref_metadata_from_wal_metadata_status`, the `ActiveWalMetadataStatus`
        // inverse the stage shares with `doctor.rs` rather than reading ownership twice), 2,171 ->
        // 2,273, then a `cargo fmt` pass, 2,273 -> 2,270. RFC 166 D4: the running-hash check (row 10)
        // folded into the same stage, its own `commit_witness_running_hash_agrees` field and
        // `has_commit_witness_substituted_earlier_record`, 2,270 -> 2,309.
        // RFC 167 D5: the WAL decode `Objects` (via `reachability::compute_reachable_object_ids`)
        // and `WalReplay` each used to run independently is hoisted once, ahead of both, and handed
        // to each at its original stage position, 2,309 -> 2,326.
        // 0.49.0 step 5, D11/U3: a test-only, env-gated control hook (a second WAL decode, forced on
        // by `PRIKK_VERIFY_TEST_FORCE_SECOND_WAL_DECODE`) for the command-level row's own control,
        // 2,326 -> 2,336.
        // 0.49.0 step 5 round 1 addendum F2: verify reads the ref log once and hands it to both the Refs and
        // AppendedFileTails stages, 2,336 -> 2,343.
        // 0.49.0 step 5 round 2 U3: the measure-first hook (test-only, `cfg(test)`) and the attestation check's
        // import, 2,343 -> 2,347.
        // 0.49.0 step 5 round 2 item 1: verify reads each received tip's previous state, 2,347 -> 2361.
        // 0.49.0 Addendum 1 P5: the stale "one known instance" paragraph in verify's module doc removed (the received index is read), 2,361 -> 2,358.
        // 0.50.0 step 1, A4: the `current_branch_issue` field, `has_current_branch_warning`, and the
        // unconditional `refs::current_branch` read feeding it, 2,358 -> 2,381.
        // 0.50.0 step 1, Part D1: the `current_branch_absent` field and the `refs::current_branch_
        // pointer_exists` read feeding it, 2,381 -> 2,394.
        // 0.50.0 step 1, Part E2: the `generation_log_deductions` field, `GenerationLogDeductionNote`,
        // and `check_generation_log_deductions` reading all three compacting containers' generation
        // logs directly, 2,394 -> 2,475.
        // 0.50.0 step 1, Part E3: `check_generation_log_deductions`'s three resolver calls each gained
        // a `reduce_*_entries` argument, 2,475 -> 2,479.
        // 0.50.0 P2b, F2: `GenerationLogDeductionNote` gains `compact_flag`, and each of the three
        // `deduction_note` call sites names its own container's flag, 2,479 -> 2,497.
        // 0.50.0 P3c: `ContainerInteriorDamage` and the direct `replay_*().has_item_failure()` check
        // `check_generation_log_deductions` now also makes for all three containers, 2,497 -> 2,575.
        // 0.50.0 P3d: G3's whole-`.prikk/` wording and G4's exact-command text rewrote four damage_text
        // strings in place, net 2,575 -> 2,576.
        // Handoff 165 Q1b: `ContainerGenerationAmbiguity`, the ambiguous_text argument threaded
        // through the three deduction calls, and the typed `AmbiguousGenerationLog` arm each call
        // site now matches, 2,576 -> 2,631.
        // 0.51.0 step 1 Part B: item 4's `RetiredSlotTailNote` type and `retired_slot_tail` helper,
        // `check_generation_log_deductions` switched from `resolve_live_slot_with_deduction_note` to
        // `resolve_or_deduce` directly (needing the live slot too), and item 5's two `Ambiguous
        // GenerationLog` deferral arms in `check_appended_file_tails`, 2,631 -> 2,766, then a
        // `cargo fmt` pass, 2,766 -> 2,778.
        // 0.51.0 step 1 Part C: the ambiguous-text literals name `--keep-slot` first, 2,778 -> 2,780.
        // 0.52.0 step 0 Part C1: `reachability` widened to `pub(crate)`, so `archive::verify` can
        // share `expand_frontier` instead of re-deriving a second copy of the frontier-expansion
        // step, 2,780 -> 2,783.
        // 0.52.0 step 0 Part C1 round 2: `verify_received_ref_state` extracted out of
        // `verify_received_refs` so `archive::verify` can share it too, 2,783 -> 2,789.
        // 0.52.0 step 1 Part A round 3, A-5: `pub(crate) use ref_publication::require_retained_
        // evidence;`, the one seam through the otherwise-private `ref_publication` submodule, so
        // `archive::export_archive` can share this post-processing step narrowly instead of calling
        // the whole `verify_repository` (a measured O(store) regression), 2,789 -> 2,794.
        // 0.54.0 step 3 Part 1, B1: `UnreachedObject`, `ReachabilityClassifier`'s new third field
        // (`unreached`), and the `unreached_objects` field threaded from `ObjectSummary` through to
        // `RepositoryVerification`, 2,794 -> 2,831.
        // 0.56.0 step 3h (#9): `UnreachedObject`'s own doc comment widened to document `Patch`/
        // `Blob` joining `Block`/`RefState` in `unreached_objects`, and its `object_type` field doc
        // corrected to match, 2,831 -> 2,837.
        // 0.57.0 step 3 (S3): `BlockSealers`, `RepositoryVerification::block_sealers` and
        // `ObjectVerification::block_sealers` (every reached Block's recorded sealers and per-signature
        // outcomes), 2,837 -> 2,867.
        // 0.57.0 step 3 (S5b): `UnreachedObject::has_publication_trust`, so a blob an uncommit leaves is not said to have had
        // a trust skipped, 2,867 -> 2,877. 0.57.0 U1 (format 8): the format-6/7 matches accept format 8 too (a longer
        // pattern each, re-wrapped by `cargo fmt`), 2,877 -> 2,884. 0.57.0 U3: `NonAsciiPathInOldFormat`, its warning sentence, and
        // the report field that carries it, 2,884 -> 2,929. 0.57.0 U3b: `SealedPathCollision`, its warning sentence, and the report
        // field that carries it, 2,929 -> 2,972. 0.57.0 S5d: `mod unreached_content;` and its re-export, 2,972 -> 2,974. 0.57.0 prep P1: `#[non_exhaustive]` on `BlockSealers`, 2,974 -> 2,975. 0.57.0 prep P2: `#[non_exhaustive]` on `ObjectVerification`, 2,975 -> 2,976. 0.59.0 RS2a: the ref view `verify` reads once at its top (the ref log, the pointer index, then the object snapshot), 2,976 -> 2,988. 0.59.0 RS2c: the active session read as one moment at the top, the fresh-on-miss reader for the stages that compare the snapshot with newer state, 2,988 -> 3,006. 0.59.0 RS2d: the exhausted active view reports the publication in flight, 3,006 -> 3,031. 0.59.0 RS2e: an unreached Block or RefState beside a running writer is withheld from the text (two looks at the active lock and a second reachability read), and the exhausted stages carry a note, 3,031 -> 3,098. 0.59.0 G2c: `RepositoryVerification::ref_state_missing` and its computation, 3,098 -> 3,101. 0.59.0 G2e: `RefTmpNonFile` and `RepositoryVerification::ref_tmp_non_file` with its computation, 3,101 -> 3,120. 0.60.0 J-2b: `ReceivedUnadopted`, `RepositoryVerification::received_unadopted` and the one place the trust verdict is classified by reachability, 3,120 -> 3,163. 0.61.0 Series 1 part 4: `temp_files` replaces `object_temp_paths` (its field and its computation, and the temporary files' one scan), 3,163 -> 3,165. 0.61.0 Series 2 part 3: `RepositoryFormat::V9` in the two format matches, 3,165 -> 3,171 (six lines after rustfmt). Part 4: the chain check at the top of the trust stage (the call and its comment), 3,171 -> 3,173. Part 5: the trust chain's tails row (the ninth), 3,173 -> 3,183. Release prep P6: the chain's witness's tails row (the tenth), 3,183 -> 3,193. 0.63.0 Series 2 A1: `RepositoryFormat::V10` in the two format matches, 3,193 -> 3,195. 0.63.0 Series 2 A3: the chain's anchor's tails row (the eleventh), 3,195 -> 3,205. 0.63.0 H2: `RepositoryVerification::anchor_not_read` and its computation, 3,205 -> 3,211. 0.64.0 C2: `RepositoryVerification::commit_index_stale_entries` and the baseline the commit-index check is judged against, 3,211 -> 3,221. 0.64.0 S2 0c: whether a substituted queued record sits in a repository with nothing published, for its way out, 3,221 -> 3,232. 0.64.0 Series 2b W: the substituted flag is read from the verdict, 3,232 -> 3,235.
        // 0.65.0 Series 3 part 1: `mod history_trust;` and its re-export (`branch reopen` judges a branch's whole history with the verifier `verify` uses), 3,235 -> 3,237.
        // 0.66.0 Series 4a: the merge check takes the run's one `AncestryMemo` (its import), 3,237 -> 3,238.
        // 0.66.0 Series 4c: the trust verifier and `ReceivedUnadopted` moved to `history_gate`, 3,238 -> 3,200.
        // 0.66.0 Series 4d: `closed_branch_set_aside`, the closed names for the ref log's records and `ReachabilityClassifier::closed_only`, 3,200 -> 3,216.
        // 0.66.0 Series 4 fix H1: the closed branches asked once, with the trust of each close, 3,216 -> 3,222.
        // 0.69.0 Series 1c: format 11 is one more arm in each of the two format matches of `verify_block_payload`, 3,222 -> 3,224.
        // 0.71.0 Series 1 to 3: the archive's reached-set walk, the unreached-content classes, the received-history notes of 3c (`ReceivedHistoryNote`, the classifier's three fields, the export of the type), and the 3f lost-index checks, 3,224 -> 3,304.
        // 0.71.0 Series 3 fix round §2: `NotReplayedNote` (and its reached-by word) moved to `not_replayed.rs`, and the walk-finished flag replaces the taken-away set, 3,304 -> 3,295.
        // 0.71.0 release preparation F1: `verify_queued_patch_connectivity` judges what a patch needs and what a delete only names, and asks the Blob container once for the ones the index does not list, 3,295 -> 3,325.
        // 0.72.0 Series 3: format 12 is one more arm in each of the two format matches of `verify_block_payload`, 3,325 -> 3,327.
        // 0.72.0 Series 3: the log of work taken back is the twelfth row of the appended files (`check_appended_file_tails`), 3,327 -> 3,337.
        // 0.73.0 step 1 part 9: the one sentence that says what comes first where an archive import's journal is present is carried by the report (`import_way_on`, its field and its read), 3,337 -> 3,344.
        detail.contains("3344"),
        "the line count is in the message: {detail}"
    );
    assert!(
        detail.contains("DECLARED_LARGE_FILES"),
        "and the message says where to record the decision: {detail}"
    );
}

/// Control 2b: **a stale declaration is named.** An entry for a file that is not over the line —
/// split, shrunk, moved, deleted, or never large — is a permission nobody asked for.
#[test]
fn a_declaration_for_a_file_that_is_not_over_the_line_is_stale() {
    let mut entries: Vec<DeclaredLargeFile> = DECLARED_LARGE_FILES
        .iter()
        .map(|entry| DeclaredLargeFile {
            path: entry.path,
            reason: entry.reason,
            what_would_split_it: entry.what_would_split_it,
        })
        .collect();
    entries.push(DeclaredLargeFile {
        path: "crates/prikk-store/src/nothing_like_this_exists.rs",
        reason: "A reason long enough to pass the well-formedness check, and entirely fictional.",
        what_would_split_it: "Nothing: the file does not exist, which is the point of this control.",
    });
    let report = run_with(&repo_root(), LINE_LIMIT, &entries).expect("size-check");
    assert!(!report.valid);
    let detail = details(&report);
    assert!(detail.contains("nothing_like_this_exists.rs"), "{detail}");
    assert!(
        detail.contains("may not outlive its cause"),
        "and says why a stale entry is a failure: {detail}"
    );
}

/// Control 2c: an entry that records nothing fails as surely as a missing one.
#[test]
fn a_placeholder_reason_is_not_a_recorded_decision() {
    let entries = [DeclaredLargeFile {
        path: "crates/prikk-store/src/verify.rs",
        reason: "TODO",
        what_would_split_it: "",
    }];
    let report = run_with(&repo_root(), LINE_LIMIT, &entries).expect("size-check");
    assert!(!report.valid);
    let detail = details(&report);
    assert!(
        detail.contains("reason is empty or a placeholder"),
        "{detail}"
    );
    assert!(
        detail.contains("what_would_split_it is empty or a placeholder"),
        "{detail}"
    );
}

/// Control 3: **a `#[cfg(test)]` module inside a production file is not counted.**
///
/// Asserted against the real file rather than a fixture, because the fixture that matters is the
/// one that exists: `node_authoring.rs` is 1,391 physical lines with a 49-line `mode_change_tests`
/// module at the end, and the gate must see 1,342 (RFC 136 increment 1b removed the E3 refusal;
/// increment 2a added the two-line derivation gate; the checkout-refusal round's dirty-marker refusal
/// grew by two lines; RFC 147 §2g's directory disclosure and ignore-rules argument added eight; RFC 153's
/// worktree diff added twenty-five: the shared baseline split, the existing-content rule and the child
/// module's declaration). Counting the test module would not change this
/// file's verdict — it is declared either way — but it would change `layout.rs`'s the moment
/// someone put tests beside it, which is the shape of the mistake.
#[test]
fn an_inline_test_module_is_not_production() {
    let root = repo_root();
    let path = root.join("crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring.rs");
    let physical = std::fs::read_to_string(&path)
        .expect("read")
        .lines()
        .count();
    assert_eq!(
        // RFC 164 Rule D: the author-key check moved earlier (an early, read-only call plus a
        // doc-comment explaining why), 1397 -> 1413. RFC 166 D1: `ref-name`'s pre-append write is now
        // conditional on the WAL still being empty (a doc comment plus an `if`), 1413 -> 1421.
        // RFC 166 D2: the raw `wal.append_patch` call is now the shared
        // `commit_boundary::witness::append_patch_and_witness`, a multi-line call plus its own
        // `.map_err`, 1421 -> 1427. RFC 166 D3/D6: the commit-witness pre-write check, run after the
        // ownership branch and before the WAL append, with its own doc comment, 1427 -> 1453, then a
        // `cargo fmt` pass, 1453 -> 1452. RFC 166 §13 item 13: the "no node-addressed changes"
        // refusal tells an interrupted-but-durable retry apart from a genuinely empty worktree, and
        // `commit_witness_verdict` is kept past its own block for that check, 1452 -> 1473. RFC 166
        // round 2 §0 (review v1's own required fix): the classification now speaks before the older
        // tail check, with a single fresh ownership read shared by the empty-queue branch below it,
        // 1473 -> 1471. Round 2 Addendum 1, A2: `write_refusal_reason`'s own call here now passes a
        // `RestoreRefusalContext` (§14 item 6's enriched row-9 text), 1471 -> 1479 (after `cargo
        // fmt`). 0.54.0 step 1 item 1: `author_inner`'s shared-decode merge, 1479 -> 1494 (after
        // `cargo fmt`; its own case-table/kill-sweep tests moved to the sibling
        // `step1_merged_decode_tests.rs`, following `ref_name_once_per_session_tests.rs`'s own
        // convention, so this file's line count is production only, net of that one inline
        // `mode_change_tests` module it already carried). 0.54.0 step 1 round 2, R1: the
        // precondition now takes the decode itself, so `author_inner` declares a slot and takes
        // the decode back out of it (with a fail-closed `ok_or_else`, not `expect`, to keep
        // `clippy::expect-used` clean) instead of decoding before the call, 1494 -> 1500.
        // 0.55.0 step 3 Part 2: `author_inner` now acquires the `ObjectStore` container lock once
        // (a comment plus the acquisition, plus an explicit `drop` once both blob-writing loops are
        // done) and threads a `&ContainerLockGuard` through `plan_replace_binary`/
        // `write_content_blob` to every call site, 1500 -> 1525, then `cargo fmt` joined one
        // two-line `let` back onto one line, 1525 -> 1524. 0.56.0 step 3d2: the new-file create
        // site's `RepoPath::parse` now rewords a non-ASCII refusal into the authoring sentence
        // (`.map_err(authoring_path_error)`, one extra line plus the call it was chained onto),
        // 1524 -> 1526. 0.56.0 step W2: R2's per-path "never held" deletion-inference check (R1's
        // read of the recorded baseline, the refusal message, and the record write after a
        // successful commit), 1526 -> 1621. 0.56.0 step W2b: the guard generalized from
        // deletions alone to every stale path (the `BaselinePathState`/`StalePathReason` types,
        // `path_is_stale`'s own asymmetric `require_concrete_record` parameter and the
        // `recorded_names_canonical_ref` gate its own real-suite regressions required, the
        // per-path checks threaded into the create/edit/mode-change/rename sites, and the
        // generalized refusal message), 1621 -> 1831, then a named `BaselineSplit` type alias for
        // `clippy::type_complexity` (the gate's own clippy run, not anticipated by the ruling),
        // 1831 -> 1833. 0.56.0 step W2c: the ref-name gate (`recorded_names_canonical_ref`) is
        // removed -- staleness is judged in states only, never in which ref the record names --
        // and `path_is_stale`'s own doc comment is re-derived to state, with the empirical
        // evidence, why `require_concrete_record` is kept rather than removed, 1833 -> 1862, then
        // `commit`'s own worktree-baseline write site threads the ordered queued patch ids (the
        // record's new content identity) through, 1862 -> 1871. 0.56.0 step W2d-1:
        // `require_concrete_record` is removed entirely (the asymmetry's own justification,
        // `dc67::sequence_06`, was itself not a real counter-example -- see this round's report),
        // and `path_is_stale`'s doc comment is re-derived again to state why plainly, a net
        // shrink: 1871 -> 1853. 0.56.0 step W3-0: the stale-commit refusal's own way-out
        // composition is re-derived to name the record's own ref literally (read off
        // `recorded_identity`, not the pointer) always, and the self-switch placeholder
        // additionally only when `canonical_ref` is published -- a `record_switch`/`self_switch`/
        // `ways_out` match plus its own doc comment, 1853 -> 1881. 0.56.0 P2b: a commit onto some
        // other ref than the current branch names only the switch to that ref (the two commands
        // above are no-ops there), a second match on the current branch plus its doc comment,
        // 1881 -> 1897. 0.56.0 P3b: a record naming a Block the repository does not hold reads as
        // no record (a filter at the one place `commit` reads the record, plus its comment),
        // 1897 -> 1912. 0.57.0 step 0b: `resolve_existing_file` trusts a commit-index entry unread
        // only to say "unchanged" (it now takes the baseline node and compares the recorded hash
        // with the baseline blob; a doc comment states why), 1912 -> 1926. 0.57.0 step 0c: git's
        // racy-entry rule arms the index at the one place `commit` loads it (a comment plus the call),
        // and the new `index_rebuild` child module is declared and re-exported, 1926 -> 1932. 0.57.0
        // step 1d: that module is renamed `cache_rebuild` and re-exports its public report type
        // beside the crate-private entry point, 1932 -> 1933. 0.57.0 U1 (format 8): the authoring classifier gains the
        // `format` parameter and the non-ASCII format gate (`non_ascii_path_needs_upgrade`, with its doc comment), 1933 -> 1955. 0.57.0 U2: the NFC authoring
        // rule (`non_nfc_path_refusal`, with its doc comment) joins the classifier and the upgrade gate learns to stay silent for a
        // character the decode table refuses, 1955 -> 1983. 0.59.0 step W2: `commit`'s stale-worktree refusal counts the live
        // queue on its own side of the sentence, says when only the queue differs, and names `seal` before the switch, 1983 -> 2010. 0.59.0 step G2b: the same refusal names the two ways past a stale record when the user holds a change of their own, 2010 -> 2035.
        // 0.63.0 Series 3d H1: where the worktree already holds the current branch's files over a stale record, `commit` names the switch
        // to that branch (the stale refusal and the empty-worktree one) and offers no commit of what a command wrote, 2035 -> 2084.
        // 0.63.0 Series 3e J1: `commit` refuses a new file that is a worktree temporary, before the first write, 2084 -> 2092.
        // 0.64.0 C1: the four places that build a commit-index entry or the stat it is held to carry the change stamp, 2092 -> 2096.
        // 0.64.0 Series 2d C1: the authoring takes the active lock a caller already holds, 2096 -> 2104.
        // 0.65.0 Series 3 part 2 (A1): a closed branch takes no commit, the check under the active lock beside the other refusals before the first write, 2,101 -> 2,104.
        // 0.66.0 Series 4b (Q3): nothing is queued over a damaged trust chain, the check beside it, 2,104 -> 2,106.
        // 0.67.0 Series 3 A5: `commit --ref` onto a ref that does not exist names what the switch's own refusal names, then the switch, and
        // where an independent first commit is made, 2,106 -> 2,134.
        // 0.70.0 Series 4c (4.4): the walk returns the nested repositories it skipped, and the *no node-addressed changes* sentence names them, 2,134 -> 2,142.
        // 0.70.0 fix 14: the `test-support` hook that leaves an author key's material unrecorded (`unrecorded-author`, one call and an `if`), 2,142 -> 2,149.
        // 0.71.0 release preparation F1: two more `test-support` hooks (`blob-not-stored`, `delete-wrong-preimage`: a call and an `if`, and a short block), 2,149 -> 2,166.
        // 0.72.0 Series 3: no authoring signs with an AUTHOR key this repository retired, the check beside the others before the first write, 2,166 -> 2,169. The review's H2 (the refusal compares the key as well as the id: the call takes the signer's public key), 2,169 -> 2,173.
        // 0.73.0 step 1, part 6: `commit` says when a file is too large to share (the list the report carries, a call at the create site, one in `plan_replace_binary`, what each text edit carries, and the call that judges the patch; the judgement is in the child module `too_large`), 2,173 -> 2,198.
        // 0.73.0 step 1, part 15: the incomplete end of the queue is refused with the words `WalReplay::incomplete_end_refusal` gives, the same ones `status` warns with (a call, not a `format!`), 2,198 -> 2,194.
        physical,
        2194,
        "the fixture moved; re-read it before trusting this"
    );

    let report = run(&root).expect("size-check");
    let counted = report
        .over_limit
        .iter()
        .find(|file| file.path.ends_with("node_authoring.rs"))
        .expect("node_authoring.rs is over the line");
    // 0.59.0 step W2: the stale-worktree refusal counts the live queue and names `seal` first, 1934 -> 1961 (production lines; the 49
    // lines of the inline test module stay excluded); 0.59.0 step G2b: 1961 -> 1986.
    // 0.63.0 Series 3d H1: 1986 -> 2035. 3e J1: 2035 -> 2043. 0.64.0 C1: 2043 -> 2047. 0.64.0 Series 2d C1: 2047 -> 2052. 0.65.0 Series 3 part 2 (A1): 2052 -> 2055.
    // 0.66.0 Series 4b (Q3): 2055 -> 2057. 0.67.0 Series 3 A5: 2057 -> 2085. 0.70.0 Series 4c (4.4): 2085 -> 2093.
    // 0.70.0 fix 14: the `unrecorded-author` hook, 2093 -> 2100. 0.71.0 release preparation F1: the two hooks, 2100 -> 2117.
    // 0.72.0 Series 3: no authoring signs with a retired AUTHOR key, 2117 -> 2120; the review's H2 (the key as well as the id), 2120 -> 2124.
    // 0.73.0 step 1, part 6: `commit` says when a file is too large to share (the judgement itself is in `node_authoring/too_large.rs`), 2124 -> 2149.
    // 0.73.0 step 1, part 15: the incomplete end of the queue is refused with the words `WalReplay::incomplete_end_refusal` gives, 2149 -> 2145.
    assert_eq!(counted.production_lines, 2145);
    assert_eq!(
        physical - counted.production_lines,
        49,
        "exactly the inline test module's own lines are excluded"
    );
}

/// Control 3b: a `#[cfg(test)]` subtree is invisible, not merely uncounted.
///
/// `test_gates/signature_contract_tests/vectors.rs` is 1,085 lines and would be the fourth-largest
/// "production" file under any directory-shaped scan. It is not in the report at all.
///
/// RFC 149 §6b briefly made `test_gates::test_support` feature-reachable, which put it in the walk
/// (131 -> 135 files); path B3 returned it to `cfg(test)`, so the whole subtree is invisible again.
#[test]
fn a_cfg_test_subtree_is_never_walked() {
    let report = run(&repo_root()).expect("size-check");
    assert!(
        !report
            .over_limit
            .iter()
            .any(|file| file.path.contains("test_gates")),
        "test_gates must not appear"
    );
    let store = report
        .crates
        .iter()
        .find(|entry| entry.name == "prikk-store")
        .expect("prikk-store");
    // 130 graph nodes plus `lib.rs`, which is a file the gate weighs and not a node the graph has.
    // RFC 151 increment 2 added `branch_switch.rs`, the store's one new production file: 131 -> 132.
    // The DC-75 two-edits fix added `patch_algebra/fold.rs`: 132 -> 133. RFC 136 increment 2a added
    // `patch_replay/anchor.rs`: 133 -> 134. RFC 136 increment 2b added `verified_blocks.rs`: 134 -> 135.
    // RFC 147 §2f added `declaration_resolution.rs`: 135 -> 136. RFC 156 §5b added `format_upgrade.rs`:
    // 136 -> 137. RFC 156 §4 added `signature_admission.rs`: 137 -> 138. The RFC 132 refusal sweep added
    // `ref_resolution.rs`: 138 -> 139. RFC 153's point resolver added `point.rs`: 139 -> 140.
    // RFC 157 added `point_reading.rs`: 140 -> 141. RFC 153's `diff` added `diff.rs` and `line_diff.rs`:
    // 141 -> 143. Its worktree side added `worktree_read.rs`: 143 -> 144. RFC 136 increment 2c added
    // `anchor_fallback.rs` and `lifecycle_cache/anchored_text.rs`: 144 -> 146. RFC 159 added `anchor_trust.rs` and
    // `block_state/anchored_parent.rs`: 146 -> 148. RFC 163 added `foundation/tail_guard.rs`: 148 -> 149.
    // RFC 164 Rule C added `doctor/repair_tails.rs`: 149 -> 150.
    // RFC 164 round 2 Rule E added `verify/reachability.rs`: 150 -> 151.
    // RFC 165 R4 added `ref_completion.rs` and `ref_completion/tests.rs` is `cfg(test)`-invisible: 151 -> 152.
    // RFC 165 R5 added `pointer_rebuild.rs`; `pointer_rebuild/tests.rs` is `cfg(test)`-invisible: 152 -> 153.
    // RFC 166 D2 added `commit_boundary/witness.rs`; its own `tests.rs` and `worktree_patch`'s new
    // `ref_name_once_per_session_tests.rs` are both `cfg(test)`-invisible: 153 -> 154.
    // RFC 166 D3 added `commit_boundary/classification.rs`; its own `tests.rs` is `cfg(test)`-invisible: 154 -> 155.
    // RFC 166 round 2 §1 added `doctor/discard_damaged_commits.rs` (D5): 155 -> 156.
    // RFC 166 round 2 §2 added `doctor/restore_queue_target.rs` (D5): 156 -> 157.
    // RFC 168 §3.1 added `recovery_log.rs`, whose own `tests` module is `cfg(test)`-invisible: 157 -> 158.
    // RFC 168 A1 split `recovery_log::restore` out as its own file: 158 -> 159.
    // 0.50.0 step 1 (019 §5.2) split `refs::rebuild_discovery` out of `refs.rs` (over the size-check
    // limit after the tail-offset field): 159 -> 160.
    // RFC 155 implementation Part E added `archive.rs`; its own `tests.rs` is `cfg(test)`-invisible: 160 -> 161.
    // RFC 155 implementation Part V added `archive/verify.rs`; its own `verify/tests.rs` and
    // `test_gates/archive_decoder_fuzz.rs` (itself `cfg(test)`-gated at the `mod` declaration) are
    // both `cfg(test)`-invisible: 161 -> 162.
    // RFC 155 implementation Part I-A added `archive/import.rs`; its own `import/tests.rs` is
    // `cfg(test)`-invisible: 162 -> 163.
    // RFC 155 implementation Part I-A added `foundation/import_journal_marker.rs` (the layer-rule
    // fix for a first version's `archive -> lock` cycle): 163 -> 164.
    // 0.52.0 step 2 Part 2A added `foundation/frame_source.rs`; its own `frame_source/tests.rs` is
    // `cfg(test)`-invisible: 164 -> 165.
    // 0.54.0 step 3 Part 2 added `extract.rs` and `patch_replay/extract.rs`; their own `extract/tests.rs`
    // and `patch_replay/extract/tests.rs` are both `cfg(test)`-invisible: 165 -> 167.
    // 0.54.0 step 3 Part 5 added `received/remove.rs`; its own `received/remove/tests.rs` is
    // `cfg(test)`-invisible: 167 -> 168.
    // 0.54.0 step 3 Part 5d added `extract_refusal.rs`; its own `extract_refusal/tests.rs` is
    // `cfg(test)`-invisible: 168 -> 169.
    // 0.56.0 step 3d (A6) split `lifecycle_cache/replay/classify.rs` out of `replay.rs` (over the
    // size-check limit after the outside-version-rule classifier); its own `replay/tests.rs` was
    // already `cfg(test)`-invisible: 169 -> 170.
    // 0.56.0 step 3e added `claim_chain.rs`; its own `claim_chain/tests.rs` is `cfg(test)`-invisible:
    // 170 -> 171.
    // 0.56.0 step W2 added `worktree_baseline.rs` (its own tests are an inline `#[cfg(test)] mod
    // tests` at the end, `cfg(test)`-invisible, not a separate file) and `patch_replay/recorded_
    // baseline.rs` (split out of `patch_replay.rs`, over the size-check limit, same reason as A6
    // above): 171 -> 173.
    // 0.56.0 step W2c added `patch_replay/folded_materialize.rs` (the self-switch resync's own
    // whole-manifest materializer, kept as its own small file for the identical reason): 173 -> 174.
    // 0.56.0 step W2d-2 deleted `patch_replay/folded_materialize.rs` entirely (the self-switch
    // fold-materializing branch it existed for is removed; zero remaining callers): 174 -> 173.
    // 0.56.0 step W3b added `worktree_materialize.rs` (its own tests are an inline `#[cfg(test)]
    // mod tests;` pointing at `worktree_materialize/tests.rs`, `cfg(test)`-invisible, not a
    // separate production file): 173 -> 174.
    // 0.57.0 step 0c added `node_authoring/cache_rebuild.rs` (`doctor --rebuild-caches`; `index_rebuild.rs` until 0.57.0 step 1d): 174 -> 175.
    // 0.57.0 step 1e added `way_out.rs`: 175 -> 176.
    // 0.57.0 step 2 (L1) added `lock_holder.rs`: 176 -> 177. 0.57.0 step 3 (S5b) added `uncommit.rs` (`prikk uncommit`): 177 -> 178.
    // 0.57.0 U1 (format 8) split `foundation/layout/format_marker.rs` (the marker reader) out of `layout.rs`, which format 8 had pushed past
    // the 1,200-line limit: 178 -> 179.
    // 0.57.0 U4 added `artifact_format.rs` (what an artifact's declared repository format means to a receiver; its `tests.rs` is
    // `cfg(test)`-invisible): 179 -> 180.
    // 0.57.0 S1b added `bundle/adopt.rs` (`bundle import --adopt`) and `bundle/adopt_local_ref.rs` (the halves both importers share): 180 -> 182.
    // 0.57.0 S5d added `verify/unreached_content.rs` (the one count line for unreached content): 182 -> 183.
    // 0.58.0 P2a added `foundation/fsutil/anchored/held_directories.rs` (the table of held directories on `MutationRoot`): 183 -> 184.
    // 0.58.0 S2b added `block_state/batch_fold.rs` (the batch fold of `sync seal`, split out of `block_state.rs`, which it would have pushed past 1,200 lines): 184 -> 185.
    // 0.58.0 S3 added `seal_from_accepted/batch.rs` (the batch plan of `sync seal`, split out of `seal_from_accepted.rs` for the same limit): 185 -> 186.
    // 0.58.0 S4 added `object_store/index_snapshot.rs` (the decoded object index a hold keeps, split out of `object_store.rs` for the same limit): 186 -> 187.
    // 0.58.0 S5 added `foundation/kept_file.rs` (the proof every kept decode shares) and `refs/kept_pointer_index.rs` (the pointer index a hold keeps): 187 -> 189.
    // 0.58.0 S5 added `refs/kept_ref_log.rs` (the ref log a hold keeps): 189 -> 190.
    // 0.58.0 F2 added `refs/in_flight.rs` (is a pointer lead a publication in flight, or an interrupted one): 190 -> 191.
    // 0.58.0 R2 added `confirmed_history.rs` (the history this repository confirmed by replay and records) and `block_state/confirm_lineage.rs` (the root-checking walk it uses): 191 -> 193. 0.58.0 P3b added `framed_source.rs` (hoisted out of `bundle.rs`): 193 -> 194. 0.58.0 B′b added `bundle/decision.rs` (the one decision `bundle import` and `bundle preview` share): 194 -> 195. 0.59.0 RS2b added `refs/pointer_fresh.rs` (an id a pointer named is looked up again before it is called missing): 195 -> 196. 0.59.0 RS2c added `commit_boundary/active_view.rs` (the active session's three stores, read as one moment): 196 -> 197.
    // 0.59.0 step W2 added `branch_switch/queue_held.rs` (the switch's refusal of a path the target's own queue holds): 197 -> 198.
    // 0.59.0 step G2a added `refs/blocked.rs`: 198 -> 199.
    // 0.59.0 step G2d added `doctor/remove_ref_candidates.rs`, and split `recovery_log/remove.rs` and `recovery_log/run.rs` out of `recovery_log.rs` (1,200-line limit): 199 -> 202.
    // 0.59.0 step K4 added `foundation/layout/init_set.rs` (what `init` creates, as one list, and the question that list answers) and `foundation/layout/lost_marker.rs` (the sentence for an absent or empty format marker): 202 -> 204. 0.59.0 P5a1b added `block_state/collision_index.rs`: 204 -> 205. 0.59.0 P5a2 added `refs/ref_log_summary.rs`: 205 -> 206. 0.59.0 P5a3 added `seal_from_accepted/stored_claims.rs`: 206 -> 207.
    // 0.60.0 J-2a added `verify_summary.rs` (the warning counts and trailing partial containers `verify --format json` adds, from `RepositoryVerification`'s typed fields): 207 -> 208.
    // 0.60.0 J-2c added `history/operations.rs` (`log --paths`: the operations of each listed block, one fold shared with `show`): 208 -> 209. 0.60.0 J-2d added `history/ancestry.rs` (is this block in this ref's history, a local ref only): 209 -> 210. 0.60.0 J-3b added `doctor/advice.rs` (a finding's text and its typed repair, decided at one site): 210 -> 211.
    // 0.61.0 Series 1 part 4 added `foundation/temp_files.rs` and `doctor/remove_stale_temps.rs`: 211 -> 213.
    // 0.61.0 Series 2 part 1 added `trust_chain.rs`, `trust_chain/container.rs` and `trust_chain/derive.rs`: 213 -> 216; part 3 added `archive/carried_trust.rs`: 216 -> 217; part 4 added `trust_chain/view.rs`: 217 -> 218. Series 3 part 1 added `trust_retirement.rs` and `trust_retirement/point.rs`: 218 -> 220; part 2 added `trust/retired.rs` and `trust_chain/point_reach.rs`: 220 -> 222; part 3 added `trust_retirement/plan.rs`: 222 -> 223. Series 4 part 1 added `trust_chain/statement.rs`: 223 -> 224; part 2 added `trust_retirement/apply.rs`: 224 -> 225. Series 5 part 0 added `trust_chain/record_file.rs` and `trust_retirement/transfer.rs`: 225 -> 227. Release prep P0 item 1 added `trust/rules.rs`: 227 -> 228. Release prep P6 added `trust_chain/framed.rs` and `trust_chain/witness.rs`: 228 -> 230, and `foundation/layout/trust_paths.rs`: 230 -> 231; 0.62.0 Series 1 part 0 added `foundation/layout/init_run.rs`: 231 -> 232. 0.63.0 Series 2 A2 added `trust_chain/anchor.rs`: 232 -> 233. 0.63.0 Series 3 added `refs/routes.rs` (split out of `refs.rs` for the line limit): 233 -> 234; Series 3b removed it: 234 -> 233. 0.64.0 Series 2c added `refs/pointed.rs` (`refs.rs` is at the line limit): 233 -> 234.
    // 0.64.0 Series 2h added `file_mode.rs` (the one permission rule): 234 -> 235.
    // 0.64.0 Series 2i added `foundation/fsutil/anchored/keeps_modes.rs` (whether the filesystem under a root keeps an executable bit): 235 -> 236.
    // 0.65.0 Series 3 added `ref_extension.rs` (the one question every writer asks of a ref: may it be extended) and `verify/history_trust.rs` (`branch reopen`'s judgement of a branch's whole history): 236 -> 238.
    // 0.66.0 Series 3 (R) added `patch_replay/lazy_point.rs` and `patch_replay/classify.rs`: 238 -> 240.
    // 0.66.0 Series 4a added `bundle/write_order.rs`: 240 -> 241.
    // 0.66.0 Series 4c added `history_gate.rs` and its `ancestry.rs` and `cache.rs`, and moved `verify/trust.rs` and
    // `verify/history_trust.rs` into it: 241 -> 244.
    // 0.67.0 Series 1 added `foundation/test_hooks.rs`: 244 -> 245.
    // 0.68.0 Series 1d added `trust/signer.rs` (`trust.rs` is at the line limit): 245 -> 246.
    // 0.68.0 Series 1e added `trust_chain/key_pairs.rs` and `doctor/ended_key.rs`: 246 -> 248.
    // 0.68.0 Series 1f added `new_key_route.rs`: 248 -> 249.
    // 0.69.0 Series 1b added `trust_retirement/removal.rs` (`remove` with the plan of the derivation it acted on, in the upper layer): 249 -> 250.
    // 0.69.0 Series 2 added `archive/import/worktree_cut.rs` (what a cancel does to the worktree an import wrote): 250 -> 251.
    // 0.70.0 R1 Part 1 added `bundle/carried_records.rs` (the ref-log records a `--with-ref-log` bundle carries): 251 -> 252.
    // 0.70.0 Series 4a added `stderr.rs` (the one writer for standard error): 252 -> 253.
    // 0.70.0 fix 14 added `bundle/advance_check.rs` (what an advance brings, judged with `verify`'s own checks before the first write): 253 -> 254.
    // 0.70.0 fix 5 added `bundle/reach.rs` (what a bundle's own ref reaches: an object nothing names, and a Block or RefState with no maintainer signature, are refused): 254 -> 255.
    // 0.71.0 Series 2 added `archive/reached.rs` and `trust_chain/named_objects.rs`: 255 -> 257.
    // 0.71.0 Series 4 added `bundle/adopt_meet.rs` and `bundle/adopt_reasons.rs`: 257 -> 259.
    // 0.71.0 Series 3a added `foundation/index/container_scan.rs` (the scan of every container for the index's rebuild, split from `index.rs` for its size): 259 -> 260.
    // 0.71.0 Series 3 fix round §2 added `not_replayed.rs` (the note of a block that does not replay and that nothing local reaches, and the excuse): 260 -> 261.
    // 0.72.0 Series 3 added `author/author_retirement.rs` (what a retired AUTHOR key does to a patch's outcome), `trust_retirement/author_key.rs` (the verbs) and `foundation/layout/repository_format.rs` (moved out of `layout.rs`, which the format step took over the line limit): 261 -> 264.
    // 0.72.0 Series 3 added `unaccepted_log.rs`, `patch_exchange/unaccept.rs` and `doctor/unaccept_all.rs`: 264 -> 267.
    // 0.73.0 step 1, part 1 added `bundle/adopt_holds.rs` (an advance never leaves out work; `adopt.rs` is at the limit): 267 -> 268.
    // 0.73.0 step 1, part 6 added `object_bound.rs` (the one place that decides whether an object travels, for the note, the bundle and the archive) and `node_authoring/too_large.rs` (what `commit` says of a file too large to share): 268 -> 270.
    // 0.73.0 step 1, part 2 added `bundle/adopt_received.rs` (`received adopt`): 270 -> 271.
    // 0.73.0 step 1, `log` lists the history: `history/blocks.rs`: 271 -> 272.
    // 0.73.0 step 1, part 17 added `refs/judged_reads.rs` (what the pointer index says, judged by the ref log; `refs.rs` is at the limit): 272 -> 273.
    assert_eq!(store.production_files, 273);
}

/// Control 4: the report serialises, and its verdict is the one the exit code is taken from.
#[test]
fn the_json_is_valid_and_carries_the_verdict() {
    let report = run(&repo_root()).expect("size-check");
    let rendered = serde_json::to_string_pretty(&report).expect("serialise");
    let parsed: serde_json::Value = serde_json::from_str(&rendered).expect("valid JSON");
    assert_eq!(parsed["schema_version"], "release-policy-size-v1");
    assert_eq!(parsed["valid"], report.valid);
    assert_eq!(parsed["line_limit"], LINE_LIMIT);
    assert!(parsed["crates"].as_array().expect("crates").len() >= 11);
    assert!(parsed["errors"].as_array().expect("errors").is_empty());
}

/// Every workspace member is scanned. A member added to `Cargo.toml` and not to `MEMBERS` would be
/// silently unmeasured, which is the failure this gate is least able to notice about itself.
#[test]
fn every_workspace_member_is_covered() {
    let root = repo_root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace manifest");
    let members: Vec<String> = manifest
        .lines()
        .skip_while(|line| !line.starts_with("members = ["))
        .skip(1)
        .take_while(|line| !line.starts_with(']'))
        .filter_map(|line| line.trim().trim_end_matches(',').strip_prefix('"'))
        .filter_map(|line| line.strip_suffix('"'))
        .map(str::to_owned)
        .collect();
    assert!(members.len() >= 11, "parsed {members:?}");
    for member in &members {
        assert!(
            super::MEMBERS.contains(&member.as_str()),
            "{member} is a workspace member but is not scanned by size-check"
        );
    }
    assert_eq!(members.len(), super::MEMBERS.len());
}

/// The per-crate delta is not always zero: measured across a release it reports real movement.
///
/// Pinned against `0.40.0`, which is behind the current tag, so this asserts the mechanism rather
/// than today's happens-to-be-zero. A repository with no tags reports `None` and fails nothing.
#[test]
fn the_line_delta_measures_something() {
    let root = repo_root();
    let cli = root.join("crates/prikk-cli/src/key_status.rs");
    let delta = super::line_delta(
        &root,
        "0.40.0",
        &["crates/prikk-cli/src/key_status.rs".to_owned()],
    );
    match delta {
        Some(value) => {
            let lines = std::fs::read_to_string(&cli).expect("read").lines().count();
            assert_eq!(
                value,
                i64::try_from(lines).expect("line count fits"),
                "key_status.rs did not exist at 0.40.0, so its whole length is the delta"
            );
        }
        None => panic!("0.40.0 must be readable in this repository"),
    }
}
