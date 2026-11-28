//! `refusal-v1`, printed from **one place** (0.60.0 J-1a; RFC 174 §3, J2a ruling 6).
//!
//! **The kind travels on the error.** A refusal is a [`CliError::Refused`]: a [`Refusal`] with the id its raise site gave it, never one decided
//! from the message's words. `From<PrikkError> for CliError` classifies by the error's *variant* ([`classify`]); an error with no kind is a
//! plain `CliError::Failure`, and the seam prints it as the fallback id [`REFUSED`].
//!
//! **One place prints.** [`print_if_due`] runs once, from `main`, after a command has returned `Err` -- and prints only when the command asked for
//! JSON (`--format json`, armed by the argument scanner), the error is not a usage error (exit 2 is never a document), and **nothing at all has been
//! written to stdout** (`stdout::anything_written`, the one function every printer goes through). A report that was printed and then exited 1
//! (`verify`, `worktree-status`) is therefore never followed by a second document. The prose on stderr is printed as it always was.
//!
//! The document is `{"schema_version": "refusal-v1", "command", "refusal", "reason", "message"}` in that order, exactly as the five emitters
//! this replaces (`extract`, `cat`, `bundle`, `archive`, `trust`) printed it.

use std::cell::Cell;

use prikk_error::{PrikkError, RefusalKind};

use crate::commands::CliError;
use crate::output::verification::escape_json_string;

/// The ids this module raises that no other module names (the existing artifact ids stay where their raise sites are).
pub(crate) const NOT_A_REPOSITORY: &str = "not-a-repository";
pub(crate) const POINT_NOT_FOUND: &str = "point-not-found";
pub(crate) const OBJECT_NOT_FOUND: &str = "object-not-found";

pub(crate) const LOCK_CONFLICT: &str = "lock-conflict";
pub(crate) const INTERRUPTED_PUBLICATION: &str = "interrupted-publication";
pub(crate) const DAMAGED_REPOSITORY: &str = "damaged-repository";
pub(crate) const IO_FAILURE: &str = "io-failure";
pub(crate) const DESTINATION_EXISTS: &str = "destination-exists";
pub(crate) const INPUT_NOT_FOUND: &str = "input-not-found";
pub(crate) const INPUT_UNDECODABLE: &str = "input-undecodable";
/// The fallback for a failure no raise site classified. The page lists the commands that can print it.
pub(crate) const REFUSED: &str = "refused";

/// A refusal with the id its raise site gave it.
#[derive(Debug, Clone)]
pub(crate) struct Refusal {
    pub(crate) id: &'static str,
    pub(crate) reason: Option<&'static str>,
    /// The `command` field, when the raise site names it (`bundle-import`, `archive-import`, `trust-maintainer-add`, ...); `None`: the seam
    /// derives it from the command line ([`command_label`]).
    pub(crate) command: Option<&'static str>,
    pub(crate) message: String,
}

impl Refusal {
    pub(crate) fn new(id: &'static str, message: impl Into<String>) -> Self {
        Self {
            id,
            reason: None,
            command: None,
            message: message.into(),
        }
    }

    pub(crate) fn with_reason(mut self, reason: Option<&'static str>) -> Self {
        self.reason = reason;
        self
    }

    pub(crate) fn with_command(mut self, command: &'static str) -> Self {
        self.command = Some(command);
        self
    }
}

/// The id a [`PrikkError`] carries **by its variant**, or `None` when its variant says nothing the ids can use. Never reads the message.
pub(crate) fn classify(error: &PrikkError) -> Option<&'static str> {
    match error {
        PrikkError::Refusal { kind, .. } => match kind {
            RefusalKind::NotARepository => Some(NOT_A_REPOSITORY),
            RefusalKind::PointNotFound => Some(POINT_NOT_FOUND),
            RefusalKind::ObjectNotFound => Some(OBJECT_NOT_FOUND),
            RefusalKind::LockConflict => Some(LOCK_CONFLICT),
            // `RefusalKind` is `#[non_exhaustive]`: a kind added later has no id here until it is given one.
            _ => None,
        },
        // 0.56.0 step T: an id already bound to a different public key; the two causes keep their own ids (the first key's id is still adopted, or it
        // was removed and only its first key is on record).
        PrikkError::MaintainerKeyIdBound {
            currently_adopted, ..
        } => Some(if *currently_adopted {
            "maintainer-key-id-adopted-with-different-key"
        } else {
            "maintainer-key-id-bound-to-removed-key"
        }),
        PrikkError::LockConflict(_) => Some(LOCK_CONFLICT),
        PrikkError::IncompletePublication(_) => Some(INTERRUPTED_PUBLICATION),
        PrikkError::Io { .. } => Some(IO_FAILURE),
        PrikkError::Integrity(_) => Some(DAMAGED_REPOSITORY),
        _ => None,
    }
}

impl From<PrikkError> for CliError {
    fn from(error: PrikkError) -> Self {
        match classify(&error) {
            Some(id) => CliError::Refused(Refusal::new(id, error.to_string())),
            None => CliError::Failure(error.to_string()),
        }
    }
}

thread_local! {
    static JSON_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

/// Called by the argument scanner when a command's `--format json` is parsed: this run asked for JSON.
pub(crate) fn arm_json_requested() {
    JSON_REQUESTED.with(|cell| cell.set(true));
}

#[cfg(test)]
fn disarm_json_requested_for_test() {
    JSON_REQUESTED.with(|cell| cell.set(false));
}

fn json_requested() -> bool {
    JSON_REQUESTED.with(Cell::get)
}

/// The `command` field for a refusal whose raise site did not name one: the command, with its subcommand where the command line has one
/// (`bundle-import`, `archive-verify`, `trust-maintainer-add`, `sync-pending`, `key-status`), the same spelling the five original emitters used.
pub(crate) fn command_label(args: &[String]) -> String {
    let word = |index: usize| {
        args.get(index)
            .map(String::as_str)
            .filter(|w| !w.starts_with('-'))
    };
    match word(0) {
        Some(first @ ("archive" | "bundle" | "sync" | "key")) => match word(1) {
            Some(second) => format!("{first}-{second}"),
            None => first.to_owned(),
        },
        Some("trust") => match (word(1), word(2)) {
            (Some(second), Some(third)) => format!("trust-{second}-{third}"),
            (Some(second), None) => format!("trust-{second}"),
            _ => "trust".to_owned(),
        },
        Some(first) => first.to_owned(),
        None => String::new(),
    }
}

/// The document, exactly as the five emitters this replaces printed it.
pub(crate) fn document(command: &str, refusal: &Refusal) -> String {
    let mut json = String::new();
    json.push_str("{\"schema_version\": \"refusal-v1\", \"command\": ");
    json.push_str(&escape_json_string(command));
    json.push_str(", \"refusal\": ");
    json.push_str(&escape_json_string(refusal.id));
    json.push_str(", \"reason\": ");
    match refusal.reason {
        Some(reason) => json.push_str(&escape_json_string(reason)),
        None => json.push_str("null"),
    }
    json.push_str(", \"message\": ");
    json.push_str(&escape_json_string(&refusal.message));
    json.push('}');
    json
}

/// **The seam.** What `main` prints for a command that returned `error`, under the three conditions in the module documentation. `None`: nothing
/// is printed.
pub(crate) fn due_document(
    error: &CliError,
    args: &[String],
    stdout_untouched: bool,
) -> Option<String> {
    if !json_requested() || !stdout_untouched {
        return None;
    }
    let refusal = match error {
        CliError::Usage(_) => return None,
        CliError::Refused(refusal) => refusal.clone(),
        CliError::Failure(message) => Refusal::new(REFUSED, message.clone()),
    };
    let command = refusal
        .command
        .map_or_else(|| command_label(args), str::to_owned);
    Some(document(&command, &refusal))
}

#[cfg(test)]
mod tests;
