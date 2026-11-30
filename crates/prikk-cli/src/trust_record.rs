//! `prikk trust export` and `prikk trust import` (RFC 172 §8 item 3; 0.61.0 Series 5): a fresh stage with the live repository's trust.
//!
//! **`trust export <file>`** reads no seed and opens the repository for reading; it writes the source's whole trust record (the root epoch, every key it binds, the chain,
//! byte for byte) to a new file, never over one. **It is a deliberate command: nothing else adopts from the file.**

use prikk_store::{TrustRecordFile, export_trust_record};

use crate::arg_scan::unknown_argument;
use crate::commands::CliError;
use crate::output::verification::escape_json_string;
use crate::stdout::println;

/// `trust export <file>`.
pub(crate) fn run_export(
    file: &str,
    args: &mut std::vec::IntoIter<String>,
) -> Result<(), CliError> {
    if let Some(other) = args.next() {
        return Err(unknown_argument("trust export", &other));
    }
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    let bytes = export_trust_record(&layout).map_err(CliError::from)?;
    let record =
        TrustRecordFile::decode(&bytes).map_err(|err| CliError::Failure(err.to_string()))?;
    {
        use std::io::Write;
        let mut handle = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(file)
            .map_err(|err| {
                CliError::Failure(format!(
                    "cannot create {file}: {err} (a trust record is never written over a file)"
                ))
            })?;
        handle
            .write_all(&bytes)
            .and_then(|()| handle.sync_all())
            .map_err(|err| CliError::Failure(format!("cannot write {file}: {err}")))?;
    }
    println!("trust record written: {file}");
    println!(
        "keys bound: {}; adopted ids in the root epoch: {}; transitions: {}",
        record.keys.len(),
        record.policy.as_ref().map_or(0, Vec::len),
        record.chain.len()
    );
    println!(
        "it carries no history and no seed; `prikk trust import` gives it to a fresh repository"
    );
    Ok(())
}

/// `trust import <file> [--format json]`.
pub(crate) fn run_import(
    file: &str,
    args: &mut std::vec::IntoIter<String>,
) -> Result<(), CliError> {
    let mut format_json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => {
                let value = crate::arg_scan::flag_value(args, "trust import --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "trust import --format does not support {value:?}"
                    )));
                }
                crate::arg_scan::mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("trust import", other)),
        }
    }
    let bytes = std::fs::read(file).map_err(|err| {
        CliError::Refused(crate::refusal::Refusal::new(
            crate::refusal::INPUT_NOT_FOUND,
            format!("cannot read {file}: {err}"),
        ))
    })?;
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    let done = prikk_store::import_trust_record(&layout, &bytes).map_err(|err| {
        CliError::from(prikk_store::refine_incomplete_publication(
            &layout, err, None,
        ))
    })?;
    if format_json {
        print_import_json(&done);
    } else {
        print_import(&done);
    }
    Ok(())
}

fn print_import(done: &prikk_store::ImportedTrust) {
    if done.imported {
        if done.resumed {
            println!("trust record imported (completed a partial import of this same file)");
        } else {
            println!("trust record imported");
        }
    } else {
        println!("this repository already holds exactly this trust record; nothing was written");
    }
    for key in &done.keys {
        println!("  {}  {}  {}", key.key_id, key.public_key, key.state);
    }
    println!("adopted keys: {}", done.adopted.join(", "));
    println!("transitions: {}", done.transitions);
    println!("trust tip: {}", done.trust_tip);
}

/// `trust-import-v1`: the keys the record binds and where each stands, the adopted ids, the transitions, and the trust tip (the source's).
fn print_import_json(done: &prikk_store::ImportedTrust) {
    let keys: Vec<String> = done
        .keys
        .iter()
        .map(|key| {
            format!(
                "{{\"key_id\": {}, \"public_key\": {}, \"state\": {}}}",
                escape_json_string(&key.key_id),
                escape_json_string(&key.public_key),
                escape_json_string(key.state)
            )
        })
        .collect();
    let adopted: Vec<String> = done
        .adopted
        .iter()
        .map(|id| escape_json_string(id))
        .collect();
    println!(
        "{{\n  \"schema_version\": \"trust-import-v1\",\n  \"imported\": {},\n  \"resumed\": {},\n  \"keys\": [{}],\n  \"adopted\": [{}],\n  \"transitions\": {},\n  \"trust_tip\": {}\n}}",
        done.imported,
        done.resumed,
        keys.join(", "),
        adopted.join(", "),
        done.transitions,
        escape_json_string(&done.trust_tip)
    );
}
