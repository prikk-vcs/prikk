//! RFC 114 §4 -- Gate B, the tripwire on `CURRENT_FORMAT_VERSION_NUMERIC`.
//!
//! The property this file protects: **bumping the current repository format must be unable to pass
//! CI without migration coverage for the format being retired.** Three layers, each closing a way to
//! cheat the one before it -- modeled on `tools/release-policy/src/boundary/rfc_naming.rs`'s own
//! self-guard (a frozen list plus a real-filesystem existence check, not just list membership) and
//! `rfc111_index_decode_cost_gate.rs`'s discipline (a gate is only trusted once it has been observed
//! failing). The watcher does not live inside the thing it watches -- this file is separate from
//! `layout.rs`, which is what it checks.
//!
//! **Format 10 exists (0.63.0, the trust anchor), and formats 6, 7, 8 and 9 are covered.** (Format 9 was 0.61.0, the trust chain; format 8, 0.57.0, Unicode repository paths.)
//! `CURRENT_FORMAT_VERSION_NUMERIC` is 10, so layer 1's range is `[6, 7, 8, 9]`; all four are listed; each fixture
//! is a real repository committed at `tests/fixtures/format-<n>-migration/repo` (layer 2), written by a
//! prikk binary that still created that format; and layer 3 carries a copy of each through the
//! documented migration — `prikk format upgrade`, in place, RFC 114 §5.2a, in one step to format 10 —
//! and asserts the result opens at format 10 and verifies. **The format-9 fixture was written by the published 0.62.0 binary** (`setup`, a commit, `seal --allow-no-audit` and a
//! second `trust maintainer add`, so that it holds a chain record and its witness, with an isolated key directory), the last prikk that created format 9. **The format-8 fixture was written by the published 0.60.0 binary** (`init`, `setup`, a commit and
//! `seal --allow-no-audit`, with an isolated key directory), the last prikk that created format 8; it is the one this bump added (the procedure above: the fixture
//! first, then the list, then layer 3's case, then the two literals at the end of this file).
//!
//! **Before format 7**, `RepositoryFormat` had one variant and every layer passed trivially; the history
//! below records how the tripwire was shown able to fire then.
//!
//! **Observed failing, per `prikk-rfc114-implementation-plan-v1.md` §3's own discipline**: layers 1
//! and 2 were both demonstrated failing in an isolated, discarded probe worktree by temporarily
//! setting `CURRENT_FORMAT_VERSION_NUMERIC` to 7 with no corresponding coverage entry -- see the
//! implementation report for the exact failure text observed. **Layer 3 could not be demonstrated then**:
//! there was no format 7, so nothing could genuinely fail to migrate. **It was, with format 7** (RFC 156
//! §5b): making the migration skip the marker write fails layer 3, because the carried repository still
//! opens at format 6.

// Test-only file: a failed fixture copy or verification is a broken test environment, not a state
// to carry as a `Result` (the same allowance other test modules here take).
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use crate::foundation::layout;

/// First format this contract covers (RFC 114 §5.3: formats 1-5 are not supported, so the contract's
/// obligation starts at format 6). An independent literal, not derived from anything else -- if a
/// future RFC changes which formats are supported, this is the one line to update, and it is reviewed
/// on its own like every other constant in this file.
const FIRST_SUPPORTED_FORMAT: u32 = 6;

/// RFC 114 §4 Gate B, layer 2's list: formats below `CURRENT_FORMAT_VERSION_NUMERIC` whose migration
/// path into the current format has a real, committed byte fixture backing it (checked by
/// `layer_2_every_listed_format_has_a_committed_fixture` below). Format 6, since format 7 (RFC 156 §5b); format 7, since format 8 (0.57.0); format 8, since format 9 (0.61.0); format 9, since format 10 (0.63.0).
/// Adding a number here without adding its fixture is caught by layer 2, distinctly from layer 1's
/// failure, so a reader knows which half is missing.
const FORMATS_WITH_MIGRATION_COVERAGE: &[u32] = &[6, 7, 8, 9];

/// Layer 2's fixture-location convention: a directory per retired format, named after the format it
/// migrates *from*. Mirrors `dc55_identity_evidence.rs`'s own fixture placement
/// (`crates/prikk-cli/tests/fixtures/dc55_pre_swap_repo`) -- a real byte fixture on disk, not
/// generated at test time.
fn migration_fixture_dir(format: u32) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(format!("format-{format}-migration"))
}

/// RFC 114 §4 Gate B, layer 1: the range check. Fires the instant `CURRENT_FORMAT_VERSION_NUMERIC`
/// moves past `FIRST_SUPPORTED_FORMAT` without a matching entry in `FORMATS_WITH_MIGRATION_COVERAGE`.
/// The range is `6..10` since format 10 (0.63.0); formats 6, 7, 8 and 9 are listed. The `#[expect]` that silenced
/// clippy's empty-range lint while the range was `6..6` retired itself exactly as designed: the lint
/// stopped firing and the expectation had to go.
#[test]
fn layer_1_every_retired_format_below_current_has_migration_coverage_listed() {
    for format in FIRST_SUPPORTED_FORMAT..layout::CURRENT_FORMAT_VERSION_NUMERIC {
        assert!(
            FORMATS_WITH_MIGRATION_COVERAGE.contains(&format),
            "format {format} is below the current format ({}) but is not listed in \
             FORMATS_WITH_MIGRATION_COVERAGE -- RFC 114 §4 requires a tested migration path to \
             exist before a format bump ships (§5.2: forward-only, before it ships, not after)",
            layout::CURRENT_FORMAT_VERSION_NUMERIC
        );
    }
}

/// RFC 114 §4 Gate B, layer 2: list membership alone must not be satisfiable by editing the list.
/// Every entry in `FORMATS_WITH_MIGRATION_COVERAGE` must correspond to a real, committed fixture
/// directory on disk -- exactly the discipline `rfc_naming.rs`'s own self-guard applies to lifecycle
/// directories, checked against the filesystem rather than trusted from the list.
#[test]
fn layer_2_every_listed_format_has_a_committed_fixture() {
    for &format in FORMATS_WITH_MIGRATION_COVERAGE {
        let fixture_dir = migration_fixture_dir(format);
        assert!(
            fixture_dir.is_dir(),
            "format {format} is listed in FORMATS_WITH_MIGRATION_COVERAGE but has no committed \
             fixture directory at {} -- adding a number to the list is not migration coverage; \
             the fixture must actually exist",
            fixture_dir.display()
        );
    }
}

/// RFC 114 §4 Gate B, layer 3: the real migration-conformance test. Load each committed fixture, carry it
/// through the documented migration path, and assert the result opens and verifies — the layer a
/// placeholder fixture cannot pass, since garbage bytes fail to decode for real.
///
/// **Formats 6, 7, 8 and 9 → 10 (RFC 156 §5b; RFC 114 §5.2a; 0.57.0; 0.61.0; 0.63.0):** the migration is `upgrade_repository_format`, the
/// function `prikk format upgrade` runs. A copy of the committed repository is opened at its own format,
/// verified clean, upgraded, and must then open at format 10 and verify clean again with the same object
/// count — nothing was carried because nothing moved, and this proves nothing was lost either.
#[test]
fn layer_3_every_listed_format_migrates_to_a_repository_that_opens_and_verifies() {
    for &format in FORMATS_WITH_MIGRATION_COVERAGE {
        match format {
            6..=9 => format_migrates_in_place(format),
            other => panic!(
                "format {other} is listed in FORMATS_WITH_MIGRATION_COVERAGE but layer 3 has no \
                 migration-conformance case for it -- extend this test before the bump ships"
            ),
        }
    }
}

/// `prikk verify`'s blocking conditions, read through the same public predicates its declaration
/// (`crates/prikk-cli/src/verify_verdict.rs`) names — a check in a test, not a second authority.
fn verifies_clean(report: &crate::RepositoryVerification) -> std::result::Result<(), String> {
    let conditions: [(&str, bool); 9] = [
        ("stage-failure", report.has_stage_failure()),
        ("item-failure", report.has_item_failure()),
        (
            "active-wal-metadata",
            report.has_active_wal_metadata_integrity_issue(),
        ),
        (
            "ref-publication",
            report.has_blocking_ref_publication_issues(),
        ),
        ("publication-trust", report.has_publication_trust_issues()),
        ("commit-index", report.has_commit_index_divergence()),
        ("lifecycle-cache", report.has_lifecycle_cache_divergence()),
        (
            "active-wal-ordering",
            report.has_active_wal_ordering_issue(),
        ),
        ("merge-baseline", report.has_merge_baseline_divergence()),
    ];
    let failing: Vec<&str> = conditions
        .iter()
        .filter(|(_, failed)| *failed)
        .map(|(id, _)| *id)
        .collect();
    if failing.is_empty() {
        Ok(())
    } else {
        Err(failing.join(", "))
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create fixture copy");
    for entry in std::fs::read_dir(from).expect("read fixture") {
        let entry = entry.expect("fixture entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("entry type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy fixture file");
        }
    }
}

fn format_migrates_in_place(format: u32) {
    use crate::foundation::layout::{RepositoryFormat, RepositoryLayout};

    let copy =
        crate::test_gates::test_support::unique_temp_dir(&format!("format-{format}-migration"));
    copy_tree(&migration_fixture_dir(format).join("repo"), &copy);
    // Git keeps no empty directory, and these fixtures have empty ones (`refs/locks`, `refs/tmp`).
    // Recreated from the layout's own list — empty by definition, so nothing is invented.
    let layout = RepositoryLayout::open(copy.clone()).expect("the fixture opens");
    for dir in layout
        .required_repository_directories()
        .expect("required directories")
    {
        std::fs::create_dir_all(layout.prikk_dir().join(&dir)).expect("recreate directory");
    }
    assert_eq!(
        std::fs::read(copy.join(".prikk").join("FORMAT")).expect("marker"),
        format!("{format}\n").into_bytes(),
        "the committed fixture must be a format-{format} repository"
    );
    assert_eq!(
        layout.format().number(),
        format,
        "the fixture opens at its own format"
    );

    let before = crate::verify_repository(&layout).expect("verify before");
    verifies_clean(&before)
        .unwrap_or_else(|reason| panic!("the format-{format} fixture does not verify: {reason}"));

    let outcome = crate::upgrade_repository_format(&layout, verifies_clean).expect("migration");
    assert_eq!(
        outcome,
        crate::FormatUpgradeOutcome::Upgraded {
            from: format,
            to: 10,
            wrote_unaccepted_log: false,
        }
    );

    let upgraded = RepositoryLayout::open(copy.clone()).expect("reopens after the migration");
    assert_eq!(upgraded.format(), RepositoryFormat::V10);
    let after = crate::verify_repository(&upgraded).expect("verify after");
    verifies_clean(&after).expect("the migrated repository verifies clean");
    assert_eq!(
        after.checked_objects, before.checked_objects,
        "every object is still there"
    );
    let _ = std::fs::remove_dir_all(copy);
}

/// Refinement 1 from `RFC-114-implementation-plan-review-v1.md`: `CURRENT_FORMAT_VERSION`'s byte
/// form and `CURRENT_FORMAT_VERSION_NUMERIC` are pinned with literals on both sides, as two
/// independent assertions -- never one derived from the other, matching the vectors' own "committed
/// literal, never generated at test time" discipline. A format bump must update both `layout.rs`
/// constants *and* both literals in this test, side by side, forcing a human to see both change
/// together rather than one drifting while only the other's own use site notices.
#[test]
fn current_format_version_byte_and_numeric_forms_agree() {
    assert_eq!(layout::CURRENT_FORMAT_VERSION, b"10\n");
    assert_eq!(layout::CURRENT_FORMAT_VERSION_NUMERIC, 10);
}
