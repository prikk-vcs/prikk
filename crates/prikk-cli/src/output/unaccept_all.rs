//! 0.72.0 Series 3: the text of `prikk doctor --unaccept-all [--plan-only]`.

use prikk_store::{UnacceptAllReport, UnreadableLog};

/// What was wrong with the log, what the new one takes back, what that costs, and where the damaged file went.
///
/// **A kind of damage this prikk does not know** (the library can name more kinds than this prikk prints: `UnreadableLog` is `#[non_exhaustive]`) **is a refusal to say, exit 1, never "done"**:
/// nothing after it is printed as if the report were read.
pub(crate) fn print_unaccept_all_report(
    report: &UnacceptAllReport,
) -> std::result::Result<(), crate::commands::CliError> {
    match &report.was {
        UnreadableLog::Missing => println!(
            "the log of work taken back (.prikk/unaccepted.container) is missing, and a repository of format 12 always has it"
        ),
        UnreadableLog::Damaged(detail) => {
            println!("the log of work taken back (.prikk/unaccepted.container) {detail}")
        }
        _ => {
            return Err(crate::commands::CliError::Failure(
                "doctor --unaccept-all: the library named a kind of damage this prikk does not know (a prikk-store newer than this prikk), so this output cannot say what was wrong with the log or what was done: run `prikk verify` and `prikk sync pending`, and use the prikk that matches the library"
                    .to_string(),
            ));
        }
    }
    println!(
        "{} {} claim(s) naming {} patch(es) that are held and sealed by no block:",
        if report.plan_only {
            "would take back"
        } else {
            "took back"
        },
        report.claim_ids.len(),
        report.patch_ids.len()
    );
    for claim_id in &report.claim_ids {
        println!("  claim {claim_id}");
    }
    for patch_id in &report.patch_ids {
        println!("  patch {patch_id}");
    }
    println!(
        "this takes back more than was lost: accepted work that you still wanted is no longer pending either. An artifact that carries it brings it back (`prikk sync accept <artifact>`: the same one, or a later one from the same branch); nothing that was taken back returns by itself"
    );
    if report.plan_only {
        println!("plan only -- nothing written");
        return Ok(());
    }
    match &report.kept {
        Some(kept) => println!(
            "the damaged file is kept: {kept}; `prikk doctor --recovery-list` lists it and `--recovery-restore` puts it back"
        ),
        None => println!("there was no file to keep; a new log was written"),
    }
    println!("a new log was written; `prikk verify` reads it");
    Ok(())
}
