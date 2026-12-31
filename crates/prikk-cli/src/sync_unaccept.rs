//! `prikk sync unaccept <patch-id>… [--format json]` (0.72.0, repository format 12; RFC 175 §3): take accepted, unsealed work back -- **exactly the patches named, or nothing**.
//!
//! The rule and its refusals live in the store (`prikk_store::unaccept_patches`); this file reads the ids, prints, and gives each refusal the id and the `details` its
//! sentence is built from. **A refusal over missing ids prints the whole command that works** (the ids given and the ids needed, in id order), so the next step is one paste.

use std::path::PathBuf;

use prikk_object::ObjectId;
use prikk_store::{UnacceptDone, UnacceptOutcome, UnacceptRefusal, WhyNeeded, unaccept_patches};

use crate::arg_scan::{flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::refusal::{Refusal, object, string};
use crate::stdout::println;

/// `unaccept-incomplete`: the ids given are not all the patches that go with them; `details` names the ids given, each id missing with the claim and the reason, and the command.
const INCOMPLETE: &str = "unaccept-incomplete";
/// `unaccept-sealed`: an id given is sealed; `details` names each with the branches that reach it.
const SEALED: &str = "unaccept-sealed";
/// `unaccept-not-accepted`: an id given is no accepted, unsealed patch here; `details` names them.
const NOT_ACCEPTED: &str = "unaccept-not-accepted";

struct Parsed {
    ids: Vec<ObjectId>,
    format_json: bool,
}

fn parse(args: Vec<String>) -> std::result::Result<Parsed, CliError> {
    let mut ids = Vec::new();
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "sync unaccept --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "sync unaccept --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("sync unaccept", other));
            }
            other => {
                let id = other.parse::<ObjectId>().map_err(|err| {
                    CliError::Usage(format!("{other:?} is not a valid patch id: {err}"))
                })?;
                ids.push(id);
            }
        }
    }
    if ids.is_empty() {
        return Err(CliError::Usage(
            "sync unaccept requires one or more patch ids (`prikk sync pending` lists them)"
                .to_string(),
        ));
    }
    Ok(Parsed { ids, format_json })
}

fn id_array(ids: &[ObjectId]) -> String {
    let items: Vec<String> = ids.iter().map(|id| string(&id.to_string())).collect();
    format!("[{}]", items.join(", "))
}

fn why_sentence(why: WhyNeeded) -> &'static str {
    match why {
        WhyNeeded::SameClaim => "it is in the same claim as a patch you named",
        WhyNeeded::AnotherClaim => {
            "it is in another claim that holds a patch of the claims you named"
        }
        WhyNeeded::BuildsOn => "it is in a pending claim that builds on work you named",
        // `WhyNeeded` is `#[non_exhaustive]`: a reason this prikk does not know is said as such, inside a refusal (exit 1), and the command printed beside it is still the one that works.
        _ => {
            "it is needed too, for a reason this prikk does not know (a prikk-store newer than this prikk)"
        }
    }
}

/// `prikk sync unaccept`.
pub(crate) fn run_unaccept(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse(args)?;
    let layout = crate::open_repository(root)?;
    match unaccept_patches(&layout, &parsed.ids).map_err(CliError::from)? {
        UnacceptOutcome::Done(done) => {
            print_done(&done, parsed.format_json);
            Ok(())
        }
        UnacceptOutcome::Refused(refusal) => Err(refused(&refusal)),
        // `UnacceptOutcome` is `#[non_exhaustive]`: an outcome this prikk does not know is a refusal to say, exit 1, never "taken back".
        _ => Err(CliError::Failure(
            "sync unaccept: the library returned an outcome this prikk does not know (a prikk-store newer than this prikk), so nothing is said to be taken back: `prikk sync pending` lists what is accepted and not yet sealed, and the prikk that matches the library knows what happened"
                .to_string(),
        )),
    }
}

fn refused(refusal: &UnacceptRefusal) -> CliError {
    match refusal {
        UnacceptRefusal::Sealed(sealed) => {
            let mut lines = Vec::new();
            for patch in sealed {
                if patch.branches.is_empty() {
                    lines.push(format!(
                        "  {}: sealed (no local branch reaches it now)",
                        patch.patch_id
                    ));
                } else {
                    lines.push(format!(
                        "  {}: sealed, reached by {}",
                        patch.patch_id,
                        patch.branches.join(", ")
                    ));
                }
            }
            let message = format!(
                "refusing to take back sealed work: a patch that a sealed block names is history, not accepted work waiting.\n{}\n`prikk rollback-draft` undoes a whole branch, not one change, and removes nothing (the guide \"Undoing Sealed Work\"). Nothing was taken back",
                lines.join("\n")
            );
            let details = object(&[(
                "patches",
                format!(
                    "[{}]",
                    sealed
                        .iter()
                        .map(|patch| {
                            let branches: Vec<String> =
                                patch.branches.iter().map(|b| string(b)).collect();
                            object(&[
                                ("patch_id", string(&patch.patch_id.to_string())),
                                ("branches", format!("[{}]", branches.join(", "))),
                            ])
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )]);
            CliError::Refused(Refusal::new(SEALED, message).with_details(Some(details)))
        }
        UnacceptRefusal::NotAccepted(ids) => {
            let list: Vec<String> = ids.iter().map(|id| format!("  {id}")).collect();
            let message = format!(
                "refusing: no accepted, unsealed patch here has these ids (not held, not named by an accepted claim, queued here, or not a patch's id):\n{}\n`prikk sync pending` lists the patches that can be taken back. Nothing was taken back",
                list.join("\n")
            );
            let details = object(&[("patch_ids", id_array(ids))]);
            CliError::Refused(Refusal::new(NOT_ACCEPTED, message).with_details(Some(details)))
        }
        UnacceptRefusal::Incomplete { named, missing } => {
            let mut all: Vec<ObjectId> = named.clone();
            all.extend(missing.iter().map(|m| m.patch_id));
            all.sort_unstable();
            all.dedup();
            let command = format!(
                "prikk sync unaccept {}",
                all.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            let mut lines = Vec::new();
            for item in missing {
                lines.push(format!(
                    "  {}: {} (claim {})",
                    item.patch_id,
                    why_sentence(item.why),
                    item.claim_id
                ));
            }
            let message = format!(
                "refusing to take back only some of this work: taking back works on whole claims, and on the pending claims that build on them, and these patches are needed too:\n{}\nNothing was taken back. The command that takes back all of it:\n  {command}",
                lines.join("\n")
            );
            let missing_json: Vec<String> = missing
                .iter()
                .map(|item| {
                    object(&[
                        ("patch_id", string(&item.patch_id.to_string())),
                        ("why", string(item.why.word())),
                        ("claim_id", string(&item.claim_id.to_string())),
                    ])
                })
                .collect();
            let details = object(&[
                ("named", id_array(named)),
                ("missing", format!("[{}]", missing_json.join(", "))),
                ("command", string(&command)),
            ]);
            CliError::Refused(Refusal::new(INCOMPLETE, message).with_details(Some(details)))
        }
        // `UnacceptRefusal` is `#[non_exhaustive]`: a refusal this prikk does not know is still a refusal, exit 1, and says that nothing was written (every refusal of the library writes nothing).
        _ => CliError::Failure(
            "refusing: the library refused this with a reason this prikk does not know (a prikk-store newer than this prikk). Nothing was taken back (a refusal writes nothing): `prikk sync pending` lists what is accepted and not yet sealed"
                .to_string(),
        ),
    }
}

fn print_done(done: &UnacceptDone, format_json: bool) {
    if format_json {
        println!(
            "{}",
            object(&[
                ("schema_version", string("sync-unaccept-v1")),
                ("taken_back", done.patch_ids.len().to_string()),
                (
                    "already_taken_back",
                    done.already_taken_back.len().to_string()
                ),
                ("patch_ids", id_array(&done.patch_ids)),
                ("claim_ids", id_array(&done.claim_ids)),
                (
                    "already_taken_back_patch_ids",
                    id_array(&done.already_taken_back)
                ),
            ])
        );
        return;
    }
    println!(
        "taken back: {} patch(es) in {} claim(s)",
        done.patch_ids.len(),
        done.claim_ids.len()
    );
    for patch_id in &done.patch_ids {
        println!("  {patch_id}");
    }
    if !done.already_taken_back.is_empty() {
        println!(
            "already taken back, counted as named: {}",
            done.already_taken_back.len()
        );
    }
    if done.patch_ids.is_empty() {
        return;
    }
    println!(
        "what was taken back stays on this disk (`prikk verify` calls it unreached, as after `prikk uncommit`), and an archive made before this still holds it"
    );
    println!(
        "the same work comes back when you accept an artifact that carries it (`prikk sync accept <artifact>`): the same one, or a later one from the same branch; keep the artifact if you may want it, and to keep the work away, do not accept from that branch, and look at `prikk sync pending` before you seal"
    );
}
