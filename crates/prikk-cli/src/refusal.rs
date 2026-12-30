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
//! The document is `{"schema_version": "refusal-v1", "command", "refusal", "reason", "message", "details"}` in that order: the first five as the
//! five emitters this replaces (`extract`, `cat`, `bundle`, `archive`, `trust`) printed them, and **`details`** (0.60.0 J-1b) after them: always
//! written, `null` unless the id defines an object, and **built from typed values the raise site carries**, never from the message.

use std::cell::Cell;

use prikk_error::{PrikkError, RefusalKind};

use crate::commands::CliError;
use crate::output::verification::escape_json_string;

/// The ids this module raises that no other module names (the existing artifact ids stay where their raise sites are).
pub(crate) const NOT_A_REPOSITORY: &str = "not-a-repository";
pub(crate) const POINT_NOT_FOUND: &str = "point-not-found";
pub(crate) const OBJECT_NOT_FOUND: &str = "object-not-found";
/// `log --after <block>` named a block the ref's own listing does not contain (0.60.0 J-2d).
pub(crate) const NOT_AN_ANCESTOR: &str = "not-an-ancestor";

pub(crate) const LOCK_CONFLICT: &str = "lock-conflict";
pub(crate) const INTERRUPTED_PUBLICATION: &str = "interrupted-publication";
pub(crate) const DAMAGED_REPOSITORY: &str = "damaged-repository";
/// The repository's `FORMAT` marker holds a number this prikk does not read (0.71.0 Series 1b; today the fallback `refused` said it). Not damage, and it does not say *newer*.
pub(crate) const UNSUPPORTED_REPOSITORY_FORMAT: &str = "unsupported-repository-format";
/// `commit` and `rollback-draft` (0.72.0, format 12): the AUTHOR key they would sign with was retired in this repository (`prikk trust author retire`); nothing was written.
pub(crate) const AUTHOR_KEY_RETIRED: &str = "author-key-retired";
pub(crate) const IO_FAILURE: &str = "io-failure";
pub(crate) const DESTINATION_EXISTS: &str = "destination-exists";
pub(crate) const INPUT_NOT_FOUND: &str = "input-not-found";
pub(crate) const INPUT_UNDECODABLE: &str = "input-undecodable";
/// `trust maintainer add` / `setup`: a key id with the shape of a derived id that is not the key's own (0.61.0 Series 1 part 2).
pub(crate) const MAINTAINER_KEY_ID_NOT_THE_KEYS: &str = "maintainer-key-id-not-the-keys";
/// `trust maintainer add`: a public key that can verify nothing (0.61.0 Series 1 part 2).
pub(crate) const MAINTAINER_PUBLIC_KEY_UNUSABLE: &str = "maintainer-public-key-unusable";
/// Another `prikk init` was creating the repository at the same moment: it made a name this one was about to create, or renamed an entry this one was reading
/// (0.60.0 J-1c). A rerun of `init` finishes the repository.
pub(crate) const CONCURRENT_INIT: &str = "concurrent-init";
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
    /// The `details` object, already rendered as JSON (`None`: `null`). Built by [`object`] from values the raise site holds typed.
    pub(crate) details: Option<String>,
}

impl Refusal {
    pub(crate) fn new(id: &'static str, message: impl Into<String>) -> Self {
        Self {
            id,
            reason: None,
            command: None,
            message: message.into(),
            details: None,
        }
    }

    pub(crate) fn with_details(mut self, details: Option<String>) -> Self {
        self.details = details;
        self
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

/// A JSON string value.
pub(crate) fn string(value: &str) -> String {
    escape_json_string(value)
}

/// A JSON object of already-rendered values, in the order given: `object(&[("claim_id", string(..))])`.
pub(crate) fn object(fields: &[(&str, String)]) -> String {
    let mut json = String::from("{");
    for (index, (name, value)) in fields.iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&escape_json_string(name));
        json.push_str(": ");
        json.push_str(value);
    }
    json.push('}');
    json
}

/// The `holder_pid` object of a lock refusal: **the field is present only when the lock judge read a pid** (RFC 174 Amendment 2 §4), so the
/// object is `{}` when it did not.
fn lock_details(holder_pid: Option<u32>) -> String {
    match holder_pid {
        Some(pid) => object(&[("holder_pid", pid.to_string())]),
        None => object(&[]),
    }
}

/// The id a [`PrikkError`] carries **by its variant**, or `None` when its variant says nothing the ids can use. Never reads the message.
#[cfg(test)]
pub(crate) fn classify(error: &PrikkError) -> Option<&'static str> {
    classify_with_details(error).map(|(id, _)| id)
}

/// [`classify`], and the `details` object the same variant carries (`None`: `null`). Both come from the variant's typed values, never the message.
pub(crate) fn classify_with_details(error: &PrikkError) -> Option<(&'static str, Option<String>)> {
    match error {
        PrikkError::Refusal { kind, .. } => match kind {
            RefusalKind::NotARepository => Some((NOT_A_REPOSITORY, None)),
            RefusalKind::MaintainerKeyIdNotTheKeys => Some((MAINTAINER_KEY_ID_NOT_THE_KEYS, None)),
            RefusalKind::MaintainerPublicKeyUnusable => {
                Some((MAINTAINER_PUBLIC_KEY_UNUSABLE, None))
            }
            RefusalKind::Named { id } => Some((id, None)),
            RefusalKind::PointNotFound => Some((POINT_NOT_FOUND, None)),
            RefusalKind::ObjectNotFound => Some((OBJECT_NOT_FOUND, None)),
            RefusalKind::LockConflict { holder_pid } => {
                Some((LOCK_CONFLICT, Some(lock_details(*holder_pid))))
            }
            RefusalKind::InterruptedPublication { ref_name } => Some((
                INTERRUPTED_PUBLICATION,
                Some(object(&[("ref_name", string(ref_name))])),
            )),
            // `RefusalKind` is `#[non_exhaustive]`: a kind added later has no id here until it is given one.
            _ => None,
        },
        // 0.56.0 step T: an id already bound to a different public key; the two causes keep their own ids (the first key's id is still adopted, or it
        // was removed and only its first key is on record).
        PrikkError::MaintainerKeyIdBound {
            currently_adopted, ..
        } => Some((
            if *currently_adopted {
                "maintainer-key-id-adopted-with-different-key"
            } else {
                "maintainer-key-id-bound-to-removed-key"
            },
            None,
        )),
        // A held lock file: `holder_pid` is in the object only when the lock judge read a pid.
        PrikkError::LockConflict { holder_pid, .. } => {
            Some((LOCK_CONFLICT, Some(lock_details(*holder_pid))))
        }
        // The states that name no ref (a damaged pointer index, a legacy timestamp, the last arm): the id, and an object without `ref_name`. An id that
        // defines an object always prints one (J-1b2 ruling 2).
        PrikkError::IncompletePublication(_) => Some((INTERRUPTED_PUBLICATION, Some(object(&[])))),
        PrikkError::Io { .. } => Some((IO_FAILURE, None)),
        PrikkError::Integrity(_) => Some((DAMAGED_REPOSITORY, None)),
        PrikkError::UnsupportedRepositoryFormat(_) => Some((UNSUPPORTED_REPOSITORY_FORMAT, None)),
        _ => None,
    }
}

impl From<PrikkError> for CliError {
    fn from(error: PrikkError) -> Self {
        match classify_with_details(&error) {
            Some((id, details)) => {
                CliError::Refused(Refusal::new(id, error.to_string()).with_details(details))
            }
            None => CliError::Failure(error.to_string()),
        }
    }
}

/// **A well-formed point this command cannot read at** (0.60.0 J-1c, J-1a review ruling 1): `point-not-found`, whatever the cause (a block of another
/// kind, a block id where the command needs a branch). The shipped meaning of the id is "this point names no block this command can read at"; the
/// message keeps saying which cause, and is the sentence stderr always had.
pub(crate) fn point_not_found(message: impl Into<String>) -> CliError {
    CliError::Refused(Refusal::new(POINT_NOT_FOUND, message))
}

/// **`log --after` named a block the ref's listing does not contain** (0.60.0 J-2d): `not-an-ancestor`, `details` `null`. The message says to build from the root.
pub(crate) fn not_an_ancestor(message: impl Into<String>) -> CliError {
    CliError::Refused(Refusal::new(NOT_AN_ANCESTOR, message))
}

/// **`init` met a name another `init` had just made** (0.60.0 J-1c, the 0.59.0 K4 row): the store's `create` of a name that was absent a moment ago found it
/// present, which `PrikkError::Io` carries as the kind `AlreadyExists` (read from the kind, never from the text). Every name `init` creates is created once
/// and never clobbered, and the marker is written last through a rename, so **the other `init` is making the same repository and a rerun of this one finishes
/// it**. The sentence says that, and says what it means if the rerun fails the same way. Any other error is returned as the ordinary conversion makes it.
pub(crate) fn init_error(error: PrikkError, root: &std::path::Path) -> CliError {
    // `AlreadyExists`: a name was made between `init`'s look and its create. `NotFound` from a directory that exists: an entry `init` was listing vanished
    // (the other `init` renamed its marker's temporary; the store gives that error this kind). `NotFound` for a directory that is not there is not this: it is
    // `init` of a path that does not exist, and stays `io-failure`.
    let raced = match &error {
        PrikkError::Io {
            kind: Some(std::io::ErrorKind::AlreadyExists),
            ..
        } => true,
        PrikkError::Io {
            kind: Some(std::io::ErrorKind::NotFound),
            ..
        } => root.is_dir(),
        _ => false,
    };
    // 0.67.0 Series 3 C1 (F-2a-1): `NotFound` for a directory that is not there is `init` of a path that does not exist. It keeps its id
    // (`io-failure`) and says which path, and the two ways in: make the directory, or `setup`, which makes it.
    if !raced
        && matches!(
            &error,
            PrikkError::Io {
                kind: Some(std::io::ErrorKind::NotFound),
                ..
            }
        )
        && !root.exists()
    {
        return CliError::Refused(
            Refusal::new(
                IO_FAILURE,
                format!(
                    "{path} does not exist (nothing was written); create it and run `prikk init` again, or run `prikk setup {path}`, \
                     which creates it and sets up your keys",
                    path = root.display()
                ),
            )
            .with_command("init"),
        );
    }
    if !raced {
        return CliError::from(error);
    }
    CliError::Refused(
        Refusal::new(
            CONCURRENT_INIT,
            // One sentence for both kinds (J-1c2 review): it claims no name was made, because for a vanished entry none was.
            format!(
                "another `prikk init` was creating {path} at the same moment; run `prikk init` again, which finishes the repository \
                 (if it fails the same way with no other `prikk init` running, something else is changing {path})",
                path = root.join(".prikk").display()
            ),
        )
        .with_command("init"),
    )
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
/// (`bundle-import`, `archive-verify`, `trust-maintainer-add`, `sync-pending`, `key-status`, `received-adopt`), the same spelling the five original emitters used.
pub(crate) fn command_label(args: &[String]) -> String {
    let word = |index: usize| {
        args.get(index)
            .map(String::as_str)
            .filter(|w| !w.starts_with('-'))
    };
    match word(0) {
        Some(first @ ("archive" | "bundle" | "sync" | "key" | "format" | "received")) => {
            match word(1) {
                Some(second) => format!("{first}-{second}"),
                None => first.to_owned(),
            }
        }
        Some("trust") => match (word(1), word(2)) {
            // `trust apply <file>`: the file is not part of the command's name.
            (Some("apply"), _) => "trust-apply".to_owned(),
            (Some("import"), _) => "trust-import".to_owned(),
            (Some("export"), _) => "trust-export".to_owned(),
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
    json.push_str(", \"details\": ");
    match &refusal.details {
        Some(details) => json.push_str(details),
        None => json.push_str("null"),
    }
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
