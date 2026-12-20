//! `prikk trust author list [--format json]` (0.70.0 Series 1a, K1): every author key id this repository has recorded, with the public key(s), read only.
//!
//! **What the list is: keys recorded on first sight, bound to their id for this repository, and conferring no authority.** A key is recorded by the authoring path (or a
//! `sync accept`, `bundle import` or `archive import` that carried it) and checked against nothing: the list exists so that a first sighting can be compared out of band
//! with `prikk key public --role author` on the author's machine. It adopts nothing, trusts nothing and writes nothing.
//!
//! **One entry per id** (`trust-author-list-v1`): the ids are unique and `public_keys` is an array, sorted, never empty. An id has two keys only in the legacy state
//! (`author_key_index.rs`'s module doc); an API that listed one row per pair would let a reader who builds a map by id drop one of the two silently.

use prikk_store::{RecordedAuthorKeys, recorded_author_keys};

use crate::arg_scan::{flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::output::verification::escape_json_string;
use crate::stdout::println;

/// What the list is, in one sentence: its first line.
const WHAT_IT_IS: &str = "author keys recorded on first sight, bound to their id for this repository, and conferring no authority";

/// `trust author list [--format json]`.
pub(crate) fn run_list(args: &mut std::vec::IntoIter<String>) -> Result<(), CliError> {
    let mut format_json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(args, "trust author list --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "trust author list --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("trust author list", other)),
        }
    }
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    let keys = recorded_author_keys(&layout).map_err(CliError::from)?;
    if format_json {
        print_json(&keys);
    } else {
        print_text(&keys);
    }
    Ok(())
}

/// The usage error for `trust author` with anything but `list`.
pub(crate) fn usage() -> CliError {
    CliError::Usage("usage: prikk trust author list [--format json]".to_string())
}

fn print_text(keys: &[RecordedAuthorKeys]) {
    println!("{WHAT_IT_IS}.");
    if keys.is_empty() {
        println!("no author keys are recorded here");
        return;
    }
    let mut two_keys = false;
    for entry in keys {
        let marked = entry.public_keys.len() > 1;
        two_keys |= marked;
        for key in &entry.public_keys {
            if marked {
                println!("  {}  {key}  (two keys recorded for this id)", entry.key_id);
            } else {
                println!("  {}  {key}", entry.key_id);
            }
        }
    }
    if two_keys {
        println!(
            "two different keys are recorded for an id marked above: compare each with `prikk key public --role author` on the author's machine"
        );
    }
}

fn print_json(keys: &[RecordedAuthorKeys]) {
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"trust-author-list-v1\",\n  \"keys\": [");
    for (index, entry) in keys.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let public_keys: Vec<String> = entry
            .public_keys
            .iter()
            .map(|key| escape_json_string(key))
            .collect();
        json.push_str(&format!(
            "\n    {{\"key_id\": {}, \"public_keys\": [{}]}}",
            escape_json_string(&entry.key_id),
            public_keys.join(", ")
        ));
    }
    if !keys.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("]\n}");
    println!("{json}");
}
