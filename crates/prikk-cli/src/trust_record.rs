//! `prikk trust export` and `prikk trust import` (RFC 172 §8 item 3; 0.61.0 Series 5): a fresh stage with the live repository's trust.
//!
//! **`trust export <file>`** reads no seed and opens the repository for reading; it writes the source's whole trust record (the root epoch, every key it binds, the chain,
//! byte for byte) to a new file, never over one. **It is a deliberate command: nothing else adopts from the file.**

use prikk_store::{TrustRecordFile, export_trust_record};

use crate::arg_scan::unknown_argument;
use crate::commands::CliError;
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
