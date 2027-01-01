//! `prikk received remove <remotes/…> [--plan-only]` (0.54.0 step 3 Part 5, B2a): removes one
//! received ref's own pointer from the received-index container. The objects it reached are not
//! removed, only the pointer -- `prikk verify` reports what nothing reaches any more as an
//! **unreached object** warning, 0.54.0 step 3 Part 1's own mechanism (B1).
//!
//! `received` is a dispatcher, the same shape `sync`'s own sub-command parsing uses, even though
//! `remove` is its only verb today -- the received-index container's own other operations
//! (`compact --received-index`, the recovery-log restore) already live under `compact`/`doctor`,
//! so there is no obvious second verb planned for this group yet; kept as a dispatcher anyway
//! since a "received" verb group reads more naturally for an operator than a single flat command
//! would if a sibling verb is ever added.

use std::path::PathBuf;

use prikk_store::ReceivedRemoveReport;

use crate::arg_scan::{mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::stderr::eprintln;
use crate::stdout::println;

pub(crate) fn run_received(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut iter = args.into_iter();
    let Some(verb) = iter.next() else {
        return Err(CliError::Usage(
            "received requires a sub-command: adopt, remove".to_string(),
        ));
    };
    match verb.as_str() {
        "adopt" => run_adopt(root, iter.collect()),
        "remove" => run_remove(root, iter.collect()),
        other if other.starts_with('-') => Err(CliError::Usage(
            "received requires a sub-command before any flags: adopt, remove".to_string(),
        )),
        other => Err(CliError::Usage(format!(
            "received has no sub-command {other:?}; expected: adopt, remove"
        ))),
    }
}

/// `prikk received adopt <remotes/heads/…> [--allow-non-fast-forward] [--format json]` (0.73.0): **the decision of `bundle import --adopt` over history that is already here**, without the bundle or archive file. A plain
/// import stores none of the sender's ref-log records, so the branch is published under this repository's own key; where there is none the command refuses before its first write and names the
/// import with a records-carrying bundle.
fn run_adopt(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut ref_name = None;
    let mut allow_non_fast_forward = false;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--allow-non-fast-forward" => {
                mark_seen(&mut allow_non_fast_forward, "--allow-non-fast-forward")?;
            }
            "--format" => {
                let value = crate::arg_scan::flag_value(&mut iter, "received adopt --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "received adopt --format only accepts \"json\", got {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("received adopt", other));
            }
            _ => {
                if ref_name.is_some() {
                    return Err(CliError::Usage(
                        "received adopt accepts exactly one ref name".to_string(),
                    ));
                }
                ref_name = Some(arg);
            }
        }
    }
    let Some(ref_name) = ref_name else {
        return Err(CliError::Usage(
            "received adopt requires a received branch: prikk received adopt <remotes/heads/…> [--allow-non-fast-forward] [--format json]"
                .to_string(),
        ));
    };
    let layout = crate::open_repository(root)?;
    // The branch is published under this repository's own key: none usable is a refusal before anything is read or written, naming the way meant for a forge and the way for a personal repository.
    let signer = crate::maintainer_signer_from_env().map_err(|_| {
        CliError::Failure(format!(
            "received adopt: this repository has no usable maintainer key of its own, and a plain import did not store the sender's ref-log records, which would publish {ref_name} without one: \
             run `prikk bundle import --input <file> --adopt` with a bundle made by `prikk bundle export --with-ref-log`, or make a key: {}, then run `prikk trust maintainer add --key-id <id> --public-key <hex>` with them (`prikk key status --role maintainer` says where prikk looks for the seed, and what is missing)",
            prikk_store::new_key_makes(prikk_store::NewKeyRole::Maintainer)
        ))
    })?;
    let adoption = prikk_store::BundleAdoption {
        signer: Some(&signer as &dyn prikk_store::MaintainerSigner),
        open_signer: None,
        has_own_key: true,
        current_branch: crate::current_branch::defaulted_current_branch,
    };
    let retired_baseline = prikk_store::RetiredWorkBaseline::take(&layout);
    let report =
        prikk_store::adopt_received_branch(&layout, &ref_name, &adoption, allow_non_fast_forward)
            .map_err(|error| {
            crate::bundle::classified_importer_error(
                &error,
                "received-adopt",
                CliError::from(error.clone()),
            )
        })?;
    if format_json {
        crate::output::print_bundle_import_json(&report);
    } else {
        let key_adopted = prikk_store::load_maintainer_trust_policy(&layout).is_ok();
        crate::bundle::print_bundle_import_plain(&report, key_adopted, true);
        // A branch that already held what the pointer names adopts nothing, and the pointer is then said to be redundant: the import's own line is printed for an adoption only.
        if !report.adopted {
            if let Some(removed) = report.removed_received_pointer {
                println!(
                    "removed the received pointer {}: {} now holds what it names (RefState {removed})",
                    report.ref_name, report.landed_as
                );
            }
        }
    }
    if report.adopted {
        for line in
            crate::trust_author::retired_work_lines(&layout, &report.landed_as, &retired_baseline)
        {
            eprintln!("{line}");
        }
    }
    Ok(())
}

fn run_remove(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut ref_name = None;
    let mut plan_only = false;
    for arg in args {
        match arg.as_str() {
            "--plan-only" => mark_seen(&mut plan_only, "--plan-only")?,
            other if other.starts_with('-') => {
                return Err(unknown_argument("received remove", other));
            }
            _ => {
                if ref_name.is_some() {
                    return Err(CliError::Usage(
                        "received remove accepts exactly one ref name".to_string(),
                    ));
                }
                ref_name = Some(arg);
            }
        }
    }
    let Some(ref_name) = ref_name else {
        return Err(CliError::Usage(
            "received remove requires a ref name: prikk received remove <remotes/…> [--plan-only]"
                .to_string(),
        ));
    };

    let layout = crate::open_repository(root)?;
    let report = if plan_only {
        prikk_store::plan_remove_received_pointer(&layout, &ref_name)
    } else {
        prikk_store::remove_received_pointer(&layout, &ref_name)
    }
    .map_err(CliError::from)?;
    print_report(&report, plan_only);
    Ok(())
}

fn print_report(report: &ReceivedRemoveReport, plan_only: bool) {
    let verb = if plan_only { "would remove" } else { "removed" };
    match &report.removed {
        Some(pointer) => println!(
            "received {verb}: {} (was {})",
            report.ref_name, pointer.ref_state_id
        ),
        None => println!("received {verb}: nothing named {}", report.ref_name),
    }
    println!(
        "received index: {} -> {} live record(s)",
        report.entries_before, report.entries_after
    );
    if report.removed.is_some() && !plan_only {
        println!(
            "the received history stays in this repository's store, and no command removes it: `prikk verify` lists what nothing else reaches as unreached, and `prikk archive export` leaves it out of a copy. A password that was in it should be changed"
        );
    }
    if let Some(run_id) = &report.run_id {
        println!(
            "recovery: saved as run {run_id} -- `prikk doctor --recovery-restore {run_id}` undoes \
             this, if the slot it would overwrite has not changed since"
        );
    }
}

#[cfg(test)]
mod tests;
