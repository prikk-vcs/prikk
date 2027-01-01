//! 0.60.0 J-2a: the typed repair of a way out agrees with its sentence, and a way out that adopts a key never carries an `argv`.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use super::{RepairAction, SOUND_COPY, WayOut, is_machine_repair};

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
        WayOut::UnacceptedLog,
        WayOut::ActiveMetadata,
        WayOut::AcknowledgedCommit,
        WayOut::OwnershipMismatch,
        WayOut::SubstitutedRecord,
        WayOut::SubstitutedRecordUnpublished,
        WayOut::MergeBaseline,
        WayOut::WalOrdering,
        WayOut::ReceivedRef("remotes/heads/main".to_string()),
        WayOut::CommitIndex,
        WayOut::LifecycleCache,
        WayOut::PublicationTrust,
        WayOut::TrustChain,
        WayOut::TrustChainNewer,
        WayOut::SignedAfterRetirement,
        WayOut::RetirementPointNotHeld,
        WayOut::PublicationKeyNotAdopted,
        WayOut::PublicationUnsigned,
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
        // One finding with two ways out, by whether anything is published: the one kind.
        let variant = variant.replace("SubstitutedRecordUnpublished", "SubstitutedRecord");
        if let Some(other) = seen.insert(id, variant.clone()) {
            assert_eq!(other, variant, "{id} names two variants");
        }
    }
}

/// **What a machine may run: one list, over every kind of way out, and the whole `argv`** (J-2a2 and its review). `is_machine_repair` is the list (exact
/// shapes, a ref name past its validator); this holds every sampled way out to it. **Perturb:** give any way out `["doctor", "--rebuild-caches",
/// "--discard-damaged-commits"]` (an allowed command with one more argument), `["trust", "maintainer", "add"]` or `["seal", "--allow-no-audit"]`: this fails.
#[test]
fn every_command_repair_is_an_allowed_shape() {
    for way_out in samples() {
        let repair = way_out.repair();
        if repair.action == RepairAction::Command {
            assert!(
                is_machine_repair(&repair.argv),
                "{way_out:?}: `prikk {}` is not a repair a machine may run",
                repair.argv.join(" ")
            );
        }
    }
}

/// The matcher itself: each allowed shape matches, and nothing near it does.
#[test]
fn the_allowlist_matches_whole_shapes() {
    let argv = |words: &[&str]| words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>();
    for allowed in [
        &["doctor", "--rebuild-pointer-index"][..],
        &["doctor", "--discard-damaged-commits"],
        &["doctor", "--rebuild-caches"],
        &["doctor", "--remove-ref-candidates"],
        // 0.61.0 Series 1 part 4: it removes only the temporaries whose writer is judged gone, saves nothing (the destination holds the bytes), never a live writer's.
        &["doctor", "--remove-stale-temps"],
        &["doctor", "--repair-wal-tail"],
        &["doctor", "--repair-index"],
        &["doctor", "--repair-pointer-index-tail"],
        &["doctor", "--repair-tails"],
        &["received", "remove", "remotes/heads/main"],
        &["ref", "complete", "heads/main"],
        &["ref", "complete", "tags/v1"],
    ] {
        assert!(is_machine_repair(&argv(allowed)), "{allowed:?}");
    }
    for refused in [
        &["doctor", "--rebuild-caches", "--discard-damaged-commits"][..],
        &["doctor", "--rebuild-caches", "--plan-only"],
        &["doctor"],
        // J-3b: the four `doctor` repairs are on the list, whole; with one more word, or another repair verb, they are not.
        &["doctor", "--repair-tails", "--recovery-clear"],
        &["doctor", "--repair-wal-tail", "--repair-tails"],
        &["doctor", "--repair-main-ref"],
        &["doctor", "--recovery-clear"],
        // 0.61.0 Series 1 part 4: `--force` removes the temporaries that cannot be judged: a person's decision, never a machine repair.
        &["doctor", "--remove-stale-temps", "--force"],
        &["doctor", "--force"],
        &["received", "remove", "heads/main"],
        &["received", "remove", "--plan-only"],
        &["received", "remove", "remotes/heads/main", "--force"],
        &["ref", "complete", "remotes/heads/main"],
        &["ref", "complete", "-x"],
        &["ref", "complete"],
        &["seal", "--allow-no-audit"],
        &["trust", "maintainer", "add"],
        &[],
    ] {
        assert!(!is_machine_repair(&argv(refused)), "{refused:?}");
    }
}

/// 0.61.0 Series 1 part 4: the stale-temps way out is a command repair, planned first, and the unjudgeable one is a person's decision.
#[test]
fn the_temp_way_outs_are_a_planned_command_and_a_person_s_decision() {
    let stale = WayOut::StaleTemps.repair();
    assert_eq!(stale.action, RepairAction::Command);
    assert_eq!(stale.argv, ["doctor", "--remove-stale-temps"]);
    assert!(stale.plan_first);
    let unjudgeable = WayOut::UnjudgeableTemps.repair();
    assert_eq!(unjudgeable.action, RepairAction::Manual);
    assert!(unjudgeable.argv.is_empty());
    assert_eq!(WayOut::StaleTemps.kind_id(), "stale-temps");
    assert_eq!(WayOut::UnjudgeableTemps.kind_id(), "unjudgeable-temps");
}

/// **`seal` is never a machine repair** (it signs queued commits into history with the user's key, and `--allow-no-audit` waives a check), whatever the code
/// and whether or not the ref is named; the sentence still names it for a person.
#[test]
fn seal_is_manual() {
    for code in [
        "PRIKK-VERIFY-REF-LEGACY-LOG-LEADS",
        "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING",
    ] {
        for ref_name in [Some("heads/main".to_string()), None] {
            let way_out = WayOut::RefPublication {
                code: code.to_string(),
                ref_name,
            };
            let repair = way_out.repair();
            assert_eq!(repair.action, RepairAction::Manual, "{code}");
            assert!(repair.argv.is_empty());
            assert!(
                way_out.sentence().contains("prikk seal --allow-no-audit"),
                "the sentence still names it"
            );
        }
    }
}

/// **A ref name enters an `argv` only past `prikk`'s rule for its kind of ref.** A name read from a record `verify` has just found damaged is not trusted:
/// one that starts with `-` would be read as a flag. Each of these is `manual` with no `argv`; the valid names are `command`. **Perturb:** skip the check:
/// `--plan-only` becomes an argument.
#[test]
fn a_ref_name_that_fails_the_rule_makes_the_repair_manual() {
    for name in [
        "--plan-only",
        "",
        "-x",
        "heads/main",
        "remotes/",
        "remotes/../x",
    ] {
        let repair = WayOut::ReceivedRef(name.to_string()).repair();
        assert_eq!(repair.action, RepairAction::Manual, "received {name:?}");
        assert!(repair.argv.is_empty(), "received {name:?}");
    }
    for name in [
        "--plan-only",
        "",
        "-x",
        "remotes/heads/main",
        "heads/",
        "heads/../x",
    ] {
        let repair = WayOut::RefPublication {
            code: "PRIKK-VERIFY-REF-POINTER-LEADS-LOG".to_string(),
            ref_name: Some(name.to_string()),
        }
        .repair();
        assert_eq!(repair.action, RepairAction::Manual, "local {name:?}");
        assert!(repair.argv.is_empty(), "local {name:?}");
    }
    assert_eq!(
        WayOut::ReceivedRef("remotes/heads/main".to_string())
            .repair()
            .argv,
        ["received", "remove", "remotes/heads/main"]
    );
    for name in ["heads/main", "tags/v1"] {
        let repair = WayOut::RefPublication {
            code: "PRIKK-VERIFY-REF-POINTER-LEADS-LOG".to_string(),
            ref_name: Some(name.to_string()),
        }
        .repair();
        assert_eq!(repair.argv, ["ref", "complete", name]);
    }
}

/// 0.73.0 (part 17 round 3 review): **every ref-publication issue `archive export` can refuse over has a command in its line**, or says there is nothing to do. The
/// refusal's head says *see the remedy named below for each ref*; for a log that leads the pointer by one record none was named.
#[test]
fn every_issue_the_archive_export_refuses_over_names_its_way_out() {
    use crate::refs::RefPublicationIssue;
    let issue = |code: &'static str,
                 message: &str,
                 log_leads: bool,
                 unproved_lead: bool,
                 seal_due: bool| {
        RefPublicationIssue {
            code,
            ref_name: Some("heads/main".to_string()),
            message: message.to_string(),
            blocking: true,
            log_leads,
            unproved_lead,
            seal_due,
            during_import: None,
        }
    };
    let cases = [
        // the codes a ref-log/pointer pair can carry, with each flag that changes the way out
        issue(
            "PRIKK-VERIFY-REF-DIVERGENCE",
            "format-2 ref log leads the authoritative pointer",
            true,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-DIVERGENCE",
            "format-2 ref pointer is missing while committed log history exists",
            true,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-DIVERGENCE",
            "pointer/log divergence is not proved by matching retained active state and trust",
            false,
            true,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-DIVERGENCE",
            "pointer and log disagree",
            false,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-POINTER-LEADS-LOG",
            "format-2 ref pointer leads the log",
            false,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-POINTER-LEADS-LOG",
            "format-2 ref pointer leads the log",
            false,
            false,
            true,
        ),
        issue(
            "PRIKK-VERIFY-REF-LEGACY-LOG-LEADS",
            "a legacy log leads",
            false,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-POINTER-MISSING",
            "the pointer is missing",
            false,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING",
            "pointer and log agree but matching active publication state remains",
            false,
            false,
            false,
        ),
        issue(
            "PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT",
            "a publication is in flight",
            false,
            false,
            false,
        ),
    ];
    for case in &cases {
        let line = super::archive_refusal_line(case);
        assert!(line.contains("ref heads/main"), "{line}");
        assert!(line.contains(case.code), "{line}");
        assert!(
            line.contains("`prikk ") || line.contains("nothing to do"),
            "a line of the refusal names a command, or that there is nothing to do: {line}"
        );
    }
    // the one the review named: a log one record ahead of the pointer names the rebuild
    let one_behind = super::archive_refusal_line(&cases[0]);
    assert!(
        one_behind.contains("prikk doctor --rebuild-pointer-index --plan-only"),
        "{one_behind}"
    );
}
