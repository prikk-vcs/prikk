//! 0.61.0 Series 1 part 4: the text of the temporary files `verify` finds and of `prikk doctor --remove-stale-temps`.

use prikk_store::{RemoveStaleTempsReport, StaleTempAction, TempFindings};

use crate::stdout::println;

/// `verify`'s warnings for the temporary files (nothing is printed when there are none). **One `warning:` line per file**, so `warning_counts` agrees with the text.
pub(crate) fn print_stale_temp_warnings(temp_files: &TempFindings) {
    for file in &temp_files.stale {
        println!(
            "warning: stale temporary file .prikk/{}: its writer (pid {}, on this machine) is gone; `prikk doctor --remove-stale-temps --plan-only` shows what removes it",
            file.relative, file.pid
        );
    }
    for file in &temp_files.unjudgeable {
        let why = file
            .unjudgeable
            .map_or("", prikk_store::TempUnjudgeable::sentence);
        println!(
            "warning: temporary file .prikk/{} cannot be judged: {why}; `prikk doctor --remove-stale-temps --force` removes it",
            file.relative
        );
    }
}

/// `prikk doctor --remove-stale-temps`: one line per temporary, then what a person may still do.
pub(crate) fn print_remove_stale_temps_report(report: &RemoveStaleTempsReport, force: bool) {
    if report.files.is_empty() {
        println!("no temporary file remains");
        return;
    }
    let mut kept_unjudgeable = 0_usize;
    for file in &report.files {
        let (verb, why) = match &file.action {
            // 0.67.0 Series 3 E: a temporary `--force` removed had a writer that could not be judged; the line says so, and why.
            StaleTempAction::Removed => (
                "removed",
                match &file.unjudgeable {
                    None => "its writer is gone; the destination holds the real bytes, so nothing was saved"
                        .to_string(),
                    Some(reason) => format!(
                        "by --force; its writer could not be judged: {}; the destination holds the real bytes, so nothing was saved",
                        reason.sentence()
                    ),
                },
            ),
            StaleTempAction::WouldRemove => (
                "would be removed",
                "nothing is saved: the destination holds the real bytes".to_string(),
            ),
            StaleTempAction::AlreadyAbsent => ("already absent", "nothing to remove".to_string()),
            StaleTempAction::KeptLiveWriter => ("kept", "its writer is running".to_string()),
            // 0.71.0 Series 3e: a temporary in the worktree whose writer cannot be judged. It is the person's file: listed here, and `--force` does not remove it.
            StaleTempAction::KeptInWorktree(reason) => (
                "kept",
                format!(
                    "{}; it is in your worktree beside a tracked file, so prikk lists it and removes nothing it cannot prove is a stopped write's: delete it yourself if it is a leftover",
                    reason.sentence()
                ),
            ),
            StaleTempAction::KeptUnjudgeable(reason) => {
                kept_unjudgeable += 1;
                (
                    "kept",
                    format!("{}; `--force` removes it", reason.sentence()),
                )
            }
            _ => (
                "not changed",
                "an outcome this version of prikk does not name".to_string(),
            ),
        };
        // A worktree file is named by its repository path; the others are below `.prikk`.
        if file.in_worktree {
            println!("{}: {verb} ({why})", file.relative);
        } else {
            println!(".prikk/{}: {verb} ({why})", file.relative);
        }
    }
    if kept_unjudgeable > 0 && !force {
        println!(
            "{kept_unjudgeable} temporary file(s) could not be judged and were kept: when nothing else is writing this repository, `prikk doctor --remove-stale-temps --force` removes them"
        );
    }
}
