//! `prikk trust maintainer retire` and `rotate` (RFC 172 §3C; 0.61.0 Series 3): each records **one unsigned transition** in the trust chain and **never reads a
//! seed**. In a format-6, 7 or 8 repository both refuse, naming `prikk format upgrade`, and write nothing.

use prikk_object::ObjectId;
use prikk_store::{DeparturePlan, KeyStillAdopted, RecordedTransition};

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::stdout::println;

/// `--at <ref>=<block>`, repeatable: the ref (as `prikk log --ref` names it) and the block it held at the tip.
fn parse_at(value: &str) -> Result<(String, ObjectId), CliError> {
    let usage = || {
        CliError::Usage(format!(
            "--at takes <ref>=<block> (a ref such as heads/main, then the 64-digit block id), not {value:?}"
        ))
    };
    let (ref_name, block) = value.split_once('=').ok_or_else(usage)?;
    if ref_name.is_empty() {
        return Err(usage());
    }
    let block = block.parse::<ObjectId>().map_err(|_| usage())?;
    Ok((ref_name.to_string(), block))
}

/// The point, in words: what a reader of the output needs to know about where the retirement counts from.
fn describe_point(recorded: &RecordedTransition, at: &[(String, ObjectId)]) -> String {
    let refs = recorded.point.refs.len();
    if at.is_empty() {
        format!(
            "from the current tip of {refs} ref(s): everything in this repository now stays verifying"
        )
    } else {
        format!(
            "from the point you named, {refs} ref(s): what the key signed after it stops verifying, and no command re-signs history (`prikk trust maintainer list --format json` holds the point, as `tip_block` under `point` of the key's `retire` or `move-earlier` entry in `chain`)"
        )
    }
}

/// 0.68.0 Series 1e: **the key of `key_id` is adopted as another id too** (a pair an earlier prikk allowed). What is true: the id ends, the key does not, and the other id keeps
/// sealing and what it signs keeps counting. Then the command that stops it ([`KeyStillAdopted::way_to_stop`]). `ending` is the act, as a gerund (`retiring`, `removing`).
pub(crate) fn print_still_adopted(key_id: &str, ending: &str, still: &KeyStillAdopted) {
    let ids = still.ids_in_words();
    println!(
        "note: the key of {key_id} is also adopted as {ids}: {ending} {key_id} ends only that id, and the key still seals, and what it signs counts, as {ids}"
    );
    println!("to stop it: {}", still.way_to_stop(true));
}

/// `trust maintainer retire --key-id ID [--at REF=BLOCK …] [--reason TEXT]`.
pub(crate) fn run_retire(args: &mut std::vec::IntoIter<String>) -> Result<(), CliError> {
    let mut key_id = None;
    let mut reason = None;
    let mut plan_only = false;
    let mut at = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--plan-only" => mark_seen(&mut plan_only, "--plan-only")?,
            "--key-id" => {
                let value = flag_value(args, "--key-id")?;
                key_id.set_once("--key-id", value)?;
            }
            "--reason" => {
                let value = flag_value(args, "--reason")?;
                reason.set_once("--reason", value)?;
            }
            "--at" => at.push(parse_at(&flag_value(args, "--at")?)?),
            other => return Err(unknown_argument("trust maintainer retire", other)),
        }
    }
    let key_id = key_id
        .ok_or_else(|| CliError::Usage("trust maintainer retire requires --key-id".to_string()))?;
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    if plan_only {
        // A retirement of a key that is not adopted is a refusal, as the verb's is: `plan_departure` has no `NothingToPlan` for it.
        match prikk_store::plan_departure(
            &layout,
            &key_id,
            prikk_store::Departure::Retire { at: &at },
        )
        .map_err(CliError::from)?
        {
            prikk_store::Planned::Plan(plan) => print_plan(&plan, "retire", at.is_empty()),
            prikk_store::Planned::NothingToPlan { why } => println!("nothing to plan: {why}"),
        }
        return Ok(());
    }
    let recorded = prikk_store::retire_trusted_maintainer(&layout, &key_id, &at, reason.as_deref())
        .map_err(|err| {
            CliError::from(prikk_store::refine_incomplete_publication(
                &layout, err, None,
            ))
        })?;
    match recorded.outcome {
        prikk_store::TransitionOutcome::NothingToDo => {
            println!("nothing to do: {key_id}'s point is already where --at names it");
            return Ok(());
        }
        prikk_store::TransitionOutcome::MovedEarlier => {
            println!("moved the point of retired key {key_id} earlier");
            println!(
                "what {key_id} signed after the new point stops verifying, and no command re-signs history: `prikk verify` names the way on (`prikk trust maintainer list --format json` holds the point, as `tip_block` under `point` of the key's `retire` or `move-earlier` entry in `chain`)"
            );
        }
        _ => {
            println!("retired maintainer key: {key_id}");
            println!("{}", describe_point(&recorded, &at));
        }
    }
    println!("trust tip: {}", recorded.trust_tip);
    if let Some(still) = &recorded.still_adopted {
        print_still_adopted(&key_id, "retiring", still);
    }
    Ok(())
}

/// `trust maintainer rotate --from ID --to ID --public-key HEX [--at REF=BLOCK …]`.
pub(crate) fn run_rotate(args: &mut std::vec::IntoIter<String>) -> Result<(), CliError> {
    let (mut from, mut to, mut public_key) = (None, None, None);
    let mut at = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--from" => {
                let value = flag_value(args, "--from")?;
                from.set_once("--from", value)?;
            }
            "--to" => {
                let value = flag_value(args, "--to")?;
                to.set_once("--to", value)?;
            }
            "--public-key" => {
                let value = flag_value(args, "--public-key")?;
                public_key.set_once("--public-key", value)?;
            }
            "--at" => at.push(parse_at(&flag_value(args, "--at")?)?),
            other => return Err(unknown_argument("trust maintainer rotate", other)),
        }
    }
    let from =
        from.ok_or_else(|| CliError::Usage("trust maintainer rotate requires --from".to_string()))?;
    let to =
        to.ok_or_else(|| CliError::Usage("trust maintainer rotate requires --to".to_string()))?;
    let public_key: String = public_key.ok_or_else(|| {
        CliError::Usage("trust maintainer rotate requires --public-key".to_string())
    })?;
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    let recorded = prikk_store::rotate_trusted_maintainer(&layout, &from, &to, &public_key, &at)
        .map_err(|err| {
            CliError::from(prikk_store::refine_incomplete_publication(
                &layout, err, None,
            ))
        })?;
    println!("rotated maintainer key: {from} to {to}");
    println!("{from} is retired {}", describe_point(&recorded, &at));
    println!("{to} is adopted from this record on");
    println!("trust tip: {}", recorded.trust_tip);
    if let Some(still) = &recorded.still_adopted {
        print_still_adopted(&from, "rotating away", still);
    }
    Ok(())
}

/// The branches among the refs a departure's objects are held by: what a writer builds on.
fn branches_of(plan: &DeparturePlan) -> Option<String> {
    let branches: Vec<&str> = plan
        .refs
        .iter()
        .filter(|name| name.starts_with("heads/"))
        .map(String::as_str)
        .collect();
    (!branches.is_empty()).then(|| branches.join(", "))
}

/// 0.66.0 (owner ruling Q4): what `remove` says after it removed a key, from the plan read before the key left. A plan that could not be
/// read says so; it never stops a removal.
pub(crate) fn print_after_removal(plan: Option<Result<DeparturePlan, prikk_error::PrikkError>>) {
    match plan {
        Some(Ok(plan)) => {
            if let Some(branches) = branches_of(&plan) {
                println!("writers will now refuse to build on: {branches}");
                if plan.retired_as.is_none() {
                    println!(
                        "to keep what it signed and still refuse what it signs next, add it back and `prikk trust maintainer retire` it"
                    );
                }
            }
        }
        Some(Err(error)) => println!("the branches this affects could not be listed: {error}"),
        None => {}
    }
}

/// What a departure would stop, by object kind, with every ref that holds such an object. **Written for `--plan-only`: nothing was written.**
pub(crate) fn print_plan(plan: &DeparturePlan, verb: &str, default_point: bool) {
    let key = &plan.key_id;
    if plan.stops.is_empty() {
        match (verb, default_point) {
            ("retire", true) => println!(
                "plan: retiring {key} from the current tips stops nothing verifying: everything {key} signed is before the point"
            ),
            ("retire", false) => println!(
                "plan: retiring {key} from the point you named stops nothing verifying: everything {key} signed is reached by it, or another adopted key signed it too"
            ),
            _ => println!(
                "plan: removing {key} stops nothing verifying: no object a local ref reaches depends on {key}"
            ),
        }
    } else {
        let total: usize = plan.stops.values().sum();
        let what = if verb == "retire" {
            format!("retiring {key} from the point you named")
        } else {
            format!("removing {key} (its signatures never count)")
        };
        println!("plan: {what} stops {total} object(s) verifying, by kind:");
        for (kind, count) in &plan.stops {
            println!("  {kind}: {count}");
        }
        if plan.noted > 0 {
            println!(
                "of these, {} only closed branches reach: `prikk verify` will list them as set aside and not fail on them",
                plan.noted
            );
        }
        println!("refs that hold them: {}", plan.refs.join(", "));
        if verb == "remove" {
            if let Some(branches) = branches_of(plan) {
                println!("writers will then refuse to build on: {branches}");
            }
            println!(
                "`prikk trust maintainer retire --key-id {key}` instead keeps what {key} signed and refuses what it signs next"
            );
        }
        if verb == "retire" {
            // 0.69.0 Series 1c: what other keys' work sits after the point (a new branch from the point leaves it out), then the way on, in place.
            if !plan.others_after_the_point.is_empty() {
                let parts: Vec<String> = plan
                    .others_after_the_point
                    .iter()
                    .map(|entry| {
                        let keys: Vec<String> = entry
                            .by_key
                            .iter()
                            .map(|(id, count)| format!("{id}: {count}"))
                            .collect();
                        format!(
                            "{} block(s) on {} ({})",
                            entry.blocks,
                            entry.ref_name,
                            keys.join(", ")
                        )
                    })
                    .collect();
                println!(
                    "blocks of other keys after the point, which a new branch from the point leaves out: {}",
                    parts.join(", ")
                );
            }
            println!(
                "work {key} signed after the point stays in those refs' history and nothing re-signs it. The way on is in place: `prikk branch create heads/<new> --from <point block>` (the block the point names: `prikk verify` names it as `<ref>=<block>`, and `prikk trust maintainer list --format json` holds the point, as `tip_block` under `point` of the key's `retire` or `move-earlier` entry in `chain`); `prikk branch close <ref>` for each ref above; `prikk diff --from <point block> --to <old tip>` shows what came after the point, and you commit on the new branch only what you trust"
            );
        }
    }
    if plan.needs_format_11 {
        println!(
            "this move needs repository format 11: `prikk format upgrade --to 11` moves this repository there (a prikk older than 0.69.0 then cannot open it, and says `unsupported format version: 11`)"
        );
    }
    if let Some(other) = &plan.retired_as {
        println!(
            "{key} would not be added back: its key was retired as {other}, and a retired key is not adopted again"
        );
    }
    if !plan.statement_point.is_empty() {
        let at: Vec<String> = plan
            .statement_point
            .iter()
            .map(|entry| format!("--at {entry}"))
            .collect();
        println!("for a statement: {}", at.join(" "));
    }
    if let Some(still) = &plan.still_adopted {
        print_still_adopted(
            key,
            if verb == "retire" {
                "retiring"
            } else {
                "removing"
            },
            still,
        );
    }
    println!("nothing was written");
}
