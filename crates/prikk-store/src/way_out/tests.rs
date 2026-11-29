//! 0.60.0 J-2a: the typed repair of a way out agrees with its sentence, and a way out that adopts a key never carries an `argv`.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use super::{RepairAction, SOUND_COPY, WayOut};

/// One sample of every way out (a variant with data gets a value of its own).
fn samples() -> Vec<WayOut> {
    let ref_issue = |code: &str, ref_name: Option<&str>| WayOut::RefPublication {
        code: code.to_string(),
        ref_name: ref_name.map(str::to_string),
    };
    vec![
        WayOut::StageIncomplete,
        WayOut::StoredObject,
        WayOut::BlockState,
        WayOut::RefFile,
        WayOut::WalRecord,
        WayOut::Connectivity,
        WayOut::AppendedFileInterior,
        WayOut::ActiveMetadata,
        WayOut::AcknowledgedCommit,
        WayOut::OwnershipMismatch,
        WayOut::SubstitutedRecord,
        WayOut::MergeBaseline,
        WayOut::WalOrdering,
        WayOut::ReceivedRef("remotes/heads/main".to_string()),
        WayOut::CommitIndex,
        WayOut::LifecycleCache,
        WayOut::PublicationTrust,
        WayOut::PublicationKeyNotAdopted,
        WayOut::RefLogLeadsPointer,
        WayOut::RefStateMissing,
        WayOut::RefTmpNonFile {
            name: "x".to_string(),
            removable: true,
        },
        WayOut::RefTmpNonFile {
            name: "x".to_string(),
            removable: false,
        },
        WayOut::RefLeadUnproved,
        WayOut::RefLeadWithSealedQueue("heads/main".to_string()),
        ref_issue("PRIKK-VERIFY-REF-POINTER-LEADS-LOG", Some("heads/main")),
        ref_issue("PRIKK-VERIFY-REF-POINTER-LEADS-LOG", None),
        ref_issue("PRIKK-VERIFY-REF-LEGACY-LOG-LEADS", Some("heads/main")),
        ref_issue(
            "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING",
            Some("heads/main"),
        ),
        ref_issue("PRIKK-VERIFY-REF-POINTER-MISSING", Some("heads/main")),
        ref_issue("PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT", Some("tags/t")),
        ref_issue("PRIKK-VERIFY-REF-LEGACY-TIMESTAMP", None),
        ref_issue("PRIKK-VERIFY-REF-DIVERGENCE", Some("heads/main")),
        ref_issue("PRIKK-VERIFY-REF-CANDIDATE-DEBRIS", None),
        ref_issue("PRIKK-VERIFY-REF-SOMETHING-NEW", None),
    ]
}

/// **The typed repair and the sentence are two renderings of one decision.** For a `command`: the sentence names the command (`prikk <first two
/// arguments>`), and says `--plan-only` exactly when `plan_first`; for a `sound-copy`: the sentence holds the sequence; for a `wait`: the sentence says
/// there is nothing to do. **Perturb:** change one `argv` in `repair()` (say `--rebuild-caches` to `--rebuild-cache`): the sentence no longer names it.
#[test]
fn the_typed_repair_agrees_with_the_sentence() {
    for way_out in samples() {
        let repair = way_out.repair();
        let sentence = way_out.sentence();
        let label = format!("{way_out:?}");
        match repair.action {
            RepairAction::Command => {
                assert!(repair.argv.len() >= 2, "{label}: {repair:?}");
                let named = format!("`prikk {} {}", repair.argv[0], repair.argv[1]);
                assert!(
                    sentence.contains(&named),
                    "{label}: the sentence does not name {named}: {sentence}"
                );
                assert_eq!(
                    repair.plan_first,
                    sentence.contains("--plan-only"),
                    "{label}: plan_first against the sentence: {sentence}"
                );
            }
            other => {
                assert!(
                    repair.argv.is_empty() && !repair.plan_first,
                    "{label}: {repair:?}"
                );
                match other {
                    RepairAction::SoundCopy => {
                        assert!(sentence.contains(SOUND_COPY), "{label}: {sentence}")
                    }
                    RepairAction::Wait => {
                        assert!(sentence.contains("nothing to do"), "{label}: {sentence}")
                    }
                    _ => {}
                }
            }
        }
    }
}

/// **Adopting a key is never an `argv`.** The two ways out whose sentence names `prikk trust maintainer add` are `manual`, with nothing to run.
#[test]
fn a_way_out_that_adopts_a_key_is_never_handed_as_an_argv() {
    for way_out in [WayOut::PublicationKeyNotAdopted, WayOut::PublicationTrust] {
        assert!(way_out.sentence().contains("trust maintainer add"));
        let repair = way_out.repair();
        assert_eq!(repair.action, RepairAction::Manual);
        assert!(repair.argv.is_empty());
    }
}

/// Every kind id is lower-case kebab, and two different variants never share one.
#[test]
fn kind_ids_are_kebab_and_distinct_per_variant() {
    let mut seen = std::collections::BTreeMap::new();
    for way_out in samples() {
        let id = way_out.kind_id();
        assert!(
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
            "{id}"
        );
        let variant = format!("{way_out:?}");
        let variant = variant.split(['(', ' ', '{']).next().unwrap().to_string();
        if let Some(other) = seen.insert(id, variant.clone()) {
            assert_eq!(other, variant, "{id} names two variants");
        }
    }
}
