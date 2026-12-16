//! `prikk trust statement` and `prikk trust apply` (RFC 172 §3B; 0.61.0 Series 4).
//!
//! **`trust statement` opens no repository and reads no ref.** Every value it signs is given on its command line, copied from a read-only command run in the repository the
//! statement is meant for: `--trust-tip` and `--in-history` from `trust maintainer list`'s `for a statement:` line, a retire or rotate point from the same repository's
//! `retire --plan-only` (`for a statement: --at …`). It signs with the local maintainer seed, as `seal` finds it, and writes a statement file.
//!
//! **`trust apply` reads no seed.** It opens the repository, checks in the order `apply_statement` documents, appends one signed record, and prints what it did.

use prikk_object::ObjectId;
use prikk_store::{
    AppliedStatement, PointRef, StatementFile, TransitionAction, TrustPoint, apply_statement,
};

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::output::verification::escape_json_string;
use crate::stdout::println;

/// What a statement covers, in words (RFC 172 §3B, as settled in Series 4: `statement` prints only what it was given and signs).
fn coverage(block: &ObjectId) -> String {
    format!(
        "applies where the trust record is this one and a local branch or tag holds block {block}: this repository and its copies"
    )
}

fn parse_tip(value: &str) -> Result<[u8; 32], CliError> {
    let usage = || {
        CliError::Usage(format!(
            "--trust-tip takes the 64 lowercase hex digits `prikk trust maintainer list` prints, not {value:?}"
        ))
    };
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(usage());
    }
    let mut out = [0_u8; 32];
    for (slot, pair) in out.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| usage())?, 16)
            .map_err(|_| usage())?;
    }
    Ok(out)
}

fn parse_public_key(value: &str) -> Result<[u8; 32], CliError> {
    let bytes = parse_tip(value).map_err(|_| {
        CliError::Usage(format!(
            "--public-key takes 64 lowercase hex digits, not {value:?}"
        ))
    })?;
    Ok(bytes)
}

/// `--at <ref>=<block>:<ref-state>`, as `retire --plan-only` prints it: the ref, its tip block and its tip ref-state, all three fixed under the signature.
fn parse_point_ref(value: &str) -> Result<PointRef, CliError> {
    let usage = || {
        CliError::Usage(format!(
            "--at takes <ref>=<block>:<ref-state> (the `for a statement:` line of `prikk trust maintainer retire --plan-only`), not {value:?}"
        ))
    };
    let (ref_name, rest) = value.split_once('=').ok_or_else(usage)?;
    let (block, state) = rest.split_once(':').ok_or_else(usage)?;
    if ref_name.is_empty() {
        return Err(usage());
    }
    Ok(PointRef {
        ref_name: ref_name.to_string(),
        tip_block: block.parse::<ObjectId>().map_err(|_| usage())?,
        tip_ref_state: Some(state.parse::<ObjectId>().map_err(|_| usage())?),
    })
}

/// `trust statement <add|remove|retire|rotate|move-earlier> … --trust-tip H --in-history B --out FILE`.
pub(crate) fn run_statement(
    action_word: &str,
    args: &mut std::vec::IntoIter<String>,
) -> Result<(), CliError> {
    let command = format!("trust statement {action_word}");
    let (mut key_id, mut public_key, mut from, mut to) = (None, None, None, None);
    let (mut reason, mut trust_tip, mut in_history, mut out) = (None, None, None, None);
    let mut at = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--key-id" => key_id.set_once("--key-id", flag_value(args, "--key-id")?)?,
            "--public-key" => {
                public_key.set_once("--public-key", flag_value(args, "--public-key")?)?
            }
            "--from" => from.set_once("--from", flag_value(args, "--from")?)?,
            "--to" => to.set_once("--to", flag_value(args, "--to")?)?,
            "--reason" => reason.set_once("--reason", flag_value(args, "--reason")?)?,
            "--trust-tip" => trust_tip.set_once("--trust-tip", flag_value(args, "--trust-tip")?)?,
            "--in-history" => {
                in_history.set_once("--in-history", flag_value(args, "--in-history")?)?
            }
            "--out" => out.set_once("--out", flag_value(args, "--out")?)?,
            "--at" => at.push(parse_point_ref(&flag_value(args, "--at")?)?),
            other => return Err(unknown_argument(&command, other)),
        }
    }
    let need = |value: Option<String>, flag: &str| -> Result<String, CliError> {
        value.ok_or_else(|| CliError::Usage(format!("{command} requires {flag}")))
    };
    let trust_tip = parse_tip(&need(trust_tip, "--trust-tip")?)?;
    let in_history_text = need(
        in_history,
        "--in-history (the block `prikk trust maintainer list` shows on its `for a statement:` line: it binds the statement to a repository that holds it)",
    )?;
    let in_history = in_history_text.parse::<ObjectId>().map_err(|_| {
        CliError::Usage(format!(
            "--in-history takes a 64-digit block id, not {in_history_text:?}"
        ))
    })?;
    let out = need(out, "--out <file>")?;
    let point = |what: &str| -> Result<TrustPoint, CliError> {
        if at.is_empty() {
            return Err(CliError::Usage(format!(
                "{command} requires --at <ref>=<block>:<ref-state> (repeatable): a statement cannot read the refs, so the point is copied from `{what}`'s `for a statement:` line"
            )));
        }
        Ok(TrustPoint { refs: at.clone() })
    };
    let action = match action_word {
        "add" => TransitionAction::Add {
            key_id: need(key_id, "--key-id")?,
            public_key: parse_public_key(&need(public_key, "--public-key")?)?,
        },
        "remove" => TransitionAction::Remove {
            key_id: need(key_id, "--key-id")?,
        },
        "retire" => TransitionAction::Retire {
            key_id: need(key_id, "--key-id")?,
            point: point("prikk trust maintainer retire --plan-only")?,
            reason,
        },
        // 0.69.0 Series 1c: a statement offline cannot read the chain, so it cannot tell a retired key from an adopted one: the word says which record it is. It applies only to a
        // retired key, in a format-11 repository, to a point within every point the key has.
        "move-earlier" => TransitionAction::MovePointEarlier {
            key_id: need(key_id, "--key-id")?,
            point: point("prikk trust maintainer retire --plan-only")?,
        },
        "rotate" => TransitionAction::Rotate {
            from: need(from, "--from")?,
            to: need(to, "--to")?,
            public_key: parse_public_key(&need(public_key, "--public-key")?)?,
            point: point("prikk trust maintainer retire --plan-only")?,
        },
        other => {
            return Err(CliError::Usage(format!(
                "usage: prikk trust statement <add|remove|retire|rotate|move-earlier> … (not {other:?})"
            )));
        }
    };
    let (signer_id, seed) =
        crate::key_material::signing_key(crate::key_material::Role::Maintainer)?;
    let file = StatementFile::sign(action, &signer_id, &seed, trust_tip, in_history)
        .map_err(|err| CliError::Failure(err.to_string()))?;
    let bytes = file
        .encode()
        .map_err(|err| CliError::Failure(err.to_string()))?;
    {
        use std::io::Write;
        let mut handle = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&out)
            .map_err(|err| {
                CliError::Failure(format!(
                    "cannot create {out}: {err} (a statement is never written over a file)"
                ))
            })?;
        handle
            .write_all(&bytes)
            .and_then(|()| handle.sync_all())
            .map_err(|err| CliError::Failure(format!("cannot write {out}: {err}")))?;
    }
    println!("statement written: {out}");
    println!("action: {action_word} (signed by {signer_id})");
    println!("trust tip: {}", prikk_hash::to_hex(&trust_tip));
    println!("{}", coverage(&in_history));
    Ok(())
}

/// `trust apply <file> [--format json]`.
pub(crate) fn run_apply(file: &str, args: &mut std::vec::IntoIter<String>) -> Result<(), CliError> {
    let mut format_json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(args, "trust apply --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "trust apply --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("trust apply", other)),
        }
    }
    let bytes = std::fs::read(file).map_err(|err| {
        CliError::Refused(crate::refusal::Refusal::new(
            crate::refusal::INPUT_NOT_FOUND,
            format!("cannot read {file}: {err}"),
        ))
    })?;
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    let applied = apply_statement(&layout, &bytes).map_err(|err| {
        CliError::from(prikk_store::refine_incomplete_publication(
            &layout, err, None,
        ))
    })?;
    if format_json {
        print_apply_json(&applied);
    } else {
        print_apply(&applied);
    }
    Ok(())
}

fn print_apply(done: &AppliedStatement) {
    let what = done.to.as_ref().map_or_else(
        || format!("{} {}", done.action, done.key_id),
        |to| format!("{} {} to {to}", done.action, done.key_id),
    );
    if done.applied {
        println!("applied: {what} (statement signed by {})", done.signed_by);
    } else {
        println!("already applied: {what} is the last transition; nothing was written");
    }
    println!(
        "transitions under the trust tip the statement names: {}",
        done.transitions_before
    );
    println!("adopted keys at it: {}", done.adopted_before.join(", "));
    println!("adopted keys now: {}", done.adopted_after.join(", "));
    println!(
        "trust tip: {} -> {}",
        done.trust_tip_before, done.trust_tip_after
    );
}

fn json_list(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| escape_json_string(item)).collect();
    format!("[{}]", parts.join(", "))
}

/// `trust-apply-v1`: what was applied, the trust tip before and after, and the adopted keys at the tip the statement named and now.
fn print_apply_json(done: &AppliedStatement) {
    let to = done
        .to
        .as_ref()
        .map_or_else(|| "null".to_string(), |to| escape_json_string(to));
    println!(
        "{{\n  \"schema_version\": \"trust-apply-v1\",\n  \"applied\": {},\n  \"action\": {},\n  \"key_id\": {},\n  \"to\": {to},\n  \"signed_by\": {},\n  \"in_history\": {},\n  \"seq\": {},\n  \"transitions_before\": {},\n  \"trust_tip_before\": {},\n  \"trust_tip_after\": {},\n  \"adopted_before\": {},\n  \"adopted_after\": {}\n}}",
        done.applied,
        escape_json_string(done.action),
        escape_json_string(&done.key_id),
        escape_json_string(&done.signed_by),
        escape_json_string(&done.in_history),
        done.seq,
        done.transitions_before,
        escape_json_string(&done.trust_tip_before),
        escape_json_string(&done.trust_tip_after),
        json_list(&done.adopted_before),
        json_list(&done.adopted_after),
    );
}
