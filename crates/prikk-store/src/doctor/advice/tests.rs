//! The agreement of every recommendation with its typed repair, in both directions (RFC 174 Amendment 2 §3).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::{Advice, mentions, samples};
use crate::way_out::{RepairAction, is_machine_repair};

/// `prikk <argv…>` as the prose spells a command.
fn spelled(argv: &[String]) -> String {
    format!("prikk {}", argv.join(" "))
}

/// **Both directions, for every named advice.**
/// * a `command` repair's `argv` appears in the prose (the prose says what the repair does);
/// * every command the prose names is that repair's own, or the advice gives a reason it is not (a person chooses a value, a read, "refuses in this state").
#[test]
fn every_advice_agrees_with_its_repair_in_both_directions() {
    for (name, advice) in samples() {
        let named = mentions(&advice.text);
        match &advice.repair {
            Some(repair) if repair.action == RepairAction::Command => {
                let own = spelled(&repair.argv);
                assert!(
                    named.contains(&own),
                    "{name}: the repair `{own}` is not in its prose: {}",
                    advice.text
                );
                assert!(
                    is_machine_repair(&repair.argv),
                    "{name}: `{own}` is a command repair, so it is on the machine-repair list"
                );
                for other in named.iter().filter(|mention| **mention != own) {
                    assert!(
                        advice.exception.is_some_and(|reason| !reason.is_empty()),
                        "{name}: the prose names `{other}`, which is not the repair, and no reason is given: {}",
                        advice.text
                    );
                }
            }
            _ => {
                if !named.is_empty() {
                    assert!(
                        advice.exception.is_some_and(|reason| !reason.is_empty()),
                        "{name}: the prose names {named:?} and types no command repair, and no reason is given: {}",
                        advice.text
                    );
                }
            }
        }
        // A `manual` repair carries no argv; a `command` repair carries one.
        if let Some(repair) = &advice.repair {
            assert_eq!(
                repair.action == RepairAction::Command,
                !repair.argv.is_empty(),
                "{name}"
            );
        }
    }
}

/// **planeter's four are `command` repairs, and `plan_first` is true only for `--repair-tails`.**
#[test]
fn the_four_planeter_repairs_are_commands_and_only_repair_tails_plans_first() {
    let by_name: std::collections::BTreeMap<_, _> = samples().into_iter().collect();
    for (name, flag, plan_first) in [
        ("repair_wal_tail", "--repair-wal-tail", false),
        (
            "repair_wal_tail_of_an_active_session",
            "--repair-wal-tail",
            false,
        ),
        (
            "rebuild_the_object_index_if_desired",
            "--repair-index",
            false,
        ),
        (
            "repair_pointer_index_tail",
            "--repair-pointer-index-tail",
            false,
        ),
        ("repair_appended_file_tails", "--repair-tails", true),
        ("rebuild_the_acknowledgment_history", "--repair-tails", true),
    ] {
        let repair = by_name[name].repair.as_ref().unwrap();
        assert_eq!(repair.action, RepairAction::Command, "{name}");
        assert_eq!(repair.argv, ["doctor", flag], "{name}");
        assert_eq!(repair.plan_first, plan_first, "{name}");
    }
}

/// **No recommendation that adopts a key, seals, or names a value a person chooses is a `command`.**
#[test]
fn what_a_person_decides_is_never_a_command() {
    for (name, advice) in samples() {
        let spells = advice.text.contains("`prikk trust")
            || advice.text.contains("`prikk seal")
            || advice.text.contains("--keep-slot a|b")
            || advice.text.contains("<the current branch>");
        if spells {
            assert!(
                advice
                    .repair
                    .as_ref()
                    .is_none_or(|repair| repair.action != RepairAction::Command),
                "{name}: {}",
                advice.text
            );
        }
    }
}

/// **`doctor.rs` names no command in a string it prints.** Every sentence that names a command lives in `advice.rs`, so a new one cannot be written without choosing
/// its repair. (A line in a comment is not a string; the one refusal message that says *see `prikk doctor`'s own issue list* is a refusal, not a recommendation.)
#[test]
fn doctor_rs_holds_no_text_that_names_a_command() {
    let source = include_str!("../../doctor.rs");
    let mut offenders = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with("//") {
            continue;
        }
        if code.contains("`prikk ") && !code.contains("doctor repair refused because") {
            offenders.push(format!("{}: {code}", index + 1));
        }
    }
    assert!(
        offenders.is_empty(),
        "a command named in doctor.rs, not in advice.rs:\n{}",
        offenders.join("\n")
    );
}

/// Advice built from a plain string names no command (the constructor checks it in debug builds; this is the same check, for the sentences `doctor` has).
#[test]
fn prose_advice_names_no_command() {
    for text in [
        "preserve the repository and inspect its layout before attempting repair",
        "no repair is needed: this path is outside what this version of prikk accepts",
    ] {
        assert!(mentions(text).is_empty(), "{text}");
        assert_eq!(Advice::prose(text).repair, None);
    }
}
