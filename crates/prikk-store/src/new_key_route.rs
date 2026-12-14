//! **The route to a new key, as a person types it on the platform where the message is printed** (0.68.0 Series 1f).
//!
//! Several messages tell a person to make a new key: the trust refusals, `retire`'s last-key refusal, `doctor`'s recommendation, the missing-seed refusal, `setup`'s
//! own. `prikk key generate --out <path>` is refused on Windows by design (a seed file there would be written at inherited permissions), so a message that
//! names it there names a command that fails. **No message spells the route itself:** each asks this module, so the words cannot drift from what the platform runs.
//!
//! * **Unix:** `prikk key generate --out <path> --role maintainer` (or `author`): the seed and its key-id file are written, mode 0600, and the next steps printed.
//! * **Windows:** `prikk key generate`. It prints the seed, the key id and the public key, and how to save them (the key directory, or elsewhere with
//!   `PRIKK_<ROLE>_SEED_FILE` pointed at it); the next command is named with the id and the public key it printed, as on Unix.
//!
//! Both texts are always compiled, so a test on any platform reads either; the platform picks with `cfg!(windows)`.

/// The role a new key is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKeyRole {
    /// An AUTHOR key: it needs no trust step.
    Author,
    /// A MAINTAINER key: adopted with `prikk trust maintainer add`.
    Maintainer,
}

impl NewKeyRole {
    const fn word(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Maintainer => "maintainer",
        }
    }
}

/// The command that makes a new key for `role`, without backticks: what a person types on this platform.
#[must_use]
pub fn new_key_command(role: NewKeyRole) -> String {
    if cfg!(windows) {
        windows_command()
    } else {
        unix_command(role)
    }
}

/// The clause *`<command>` makes a new key and prints its id and public key*, true on this platform: on Windows the command also prints the seed, and says how to save it.
#[must_use]
pub fn new_key_makes(role: NewKeyRole) -> String {
    if cfg!(windows) {
        windows_makes()
    } else {
        unix_makes(role)
    }
}

/// The command that makes the key whose seed is to be at `seed_path` (its key-id file at `key_id_path`), for a refusal that names the file, **with its backticks**:
/// *`prikk key generate --out <seed>`* on Unix; on Windows the command, and the two places to save what it prints.
#[must_use]
pub fn new_key_command_at(seed_path: &str, key_id_path: &str) -> String {
    if cfg!(windows) {
        windows_command_at(seed_path, key_id_path)
    } else {
        unix_command_at(seed_path)
    }
}

/// The words that make a new key and **put it at a path of the person's choosing** (`<path>`), as *run `…`*: for the clause that tells a machine holding one role's
/// key how to get the other's. Unix: the command with `--out <path>`. Windows: the command, and the two files its output is saved as.
#[must_use]
pub fn new_key_to_path(role: NewKeyRole) -> String {
    if cfg!(windows) {
        windows_to_path()
    } else {
        unix_to_path(role)
    }
}

/// The Unix words of [`new_key_to_path`] keep the order its sentence has always had (`--role` before `--out`), which the tutorial and `commands.md` quote.
pub(crate) fn unix_to_path(role: NewKeyRole) -> String {
    format!(
        "run `prikk key generate --role {} --out <path>`",
        role.word()
    )
}

pub(crate) fn windows_to_path() -> String {
    format!(
        "run `{}`, then save the seed it prints as <path>, and its key id as <path>.key-id",
        windows_command()
    )
}

pub(crate) fn unix_command(role: NewKeyRole) -> String {
    format!("prikk key generate --out <path> --role {}", role.word())
}

pub(crate) fn windows_command() -> String {
    "prikk key generate".to_string()
}

pub(crate) fn unix_makes(role: NewKeyRole) -> String {
    format!(
        "`{}` makes a new key and prints its id and public key",
        unix_command(role)
    )
}

pub(crate) fn windows_makes() -> String {
    format!(
        "`{}` makes a new key and prints its seed, its id and its public key, and how to save them",
        windows_command()
    )
}

pub(crate) fn unix_command_at(seed_path: &str) -> String {
    format!("`prikk key generate --out {seed_path}`")
}

pub(crate) fn windows_command_at(seed_path: &str, key_id_path: &str) -> String {
    format!(
        "`{}` (save the seed it prints as {seed_path}, and its key id as {key_id_path})",
        windows_command()
    )
}

#[cfg(test)]
mod tests;
