//! `prikk unlock --format json` (0.60.0 J-3c; RFC 174 §4.4): `unlock-listing-v1`, the listing and nothing else.
//!
//! * `locks[].path`: **relative to the repository's root and starting with `.prikk/`**, spelled with `/`. `unlock --lock` is unchanged and takes a path as the
//!   operating system reads it: **join the listed path with the repository's path** (the directory that holds `.prikk/`) to give it one.
//! * `kind` is **closed** ([`prikk_store::LOCK_KINDS`]); `pid` and `start` are N (a body that records none); `liveness` is closed (3 values) and
//!   `liveness_reason` is closed (12 values).

use prikk_store::{HeldLock, RepositoryLayout};

use super::verification::escape_json_string;
use crate::stdout::println;

/// Print the document.
pub(crate) fn print_unlock_listing_json(
    layout: &RepositoryLayout,
    locks: &[HeldLock],
) -> Result<(), String> {
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"unlock-listing-v1\",\n  \"locks\": [");
    for (index, lock) in locks.iter().enumerate() {
        let path = lock.path_in_repository(layout).ok_or_else(|| {
            format!(
                "the lock {} is not under the repository root",
                lock.path.display()
            )
        })?;
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"path\": ");
        json.push_str(&escape_json_string(&path));
        json.push_str(", \"kind\": ");
        json.push_str(&escape_json_string(lock.kind_id()));
        json.push_str(", \"pid\": ");
        match lock.recorded_pid {
            Some(pid) => json.push_str(&pid.to_string()),
            None => json.push_str("null"),
        }
        json.push_str(", \"start\": ");
        match &lock.recorded_start {
            Some(start) => json.push_str(&escape_json_string(start)),
            None => json.push_str("null"),
        }
        json.push_str(", \"liveness\": ");
        json.push_str(&escape_json_string(lock.liveness.id()));
        json.push_str(", \"liveness_reason\": ");
        json.push_str(&escape_json_string(lock.liveness_reason.id()));
        json.push('}');
    }
    if !locks.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("]\n}");
    println!("{json}");
    Ok(())
}
