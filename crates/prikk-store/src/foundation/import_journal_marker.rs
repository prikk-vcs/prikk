//! RFC 155 Part I-A: the minimal, foundation-layer read of "is an archive import journal present,
//! and what is its short id" -- used by `lock.rs` itself (to refuse an ordinary writer while one
//! is present), which must not depend on `archive` (a feature module built on top of `lock`, not
//! the other way around: boundary-check's own layer rule caught the cycle a first version of this
//! part created, naming it `archive -> lock`).
//!
//! **The full journal** (its container list, its landing plan, its own checksum verification) is
//! `archive::import`'s own job, over its own richer, versioned wire format. This reads only the
//! journal's fixed-position archive-identity field -- present at the same offset regardless of
//! what the rest of the format ever grows into -- matching `archive::import`'s own short-id
//! algorithm exactly, so the two can never disagree on what one journal's "id" is.

use prikk_error::{PrikkError, Result};

use super::fsutil::read_file_if_exists;
use super::layout::RepositoryLayout;

/// The journal's magic (`archive::import` writes it; it is here so this layer can tell a journal that does not read without a dependency on that one).
pub(crate) const JOURNAL_MAGIC: &[u8; 8] = b"PRIMPJ01";
/// Magic(8) + version(2), before the archive-identity field.
const MAGIC_AND_VERSION_LEN: usize = 8 + 2;
const IDENTITY_LEN: usize = 32;
/// The shortest journal there can be: magic, version, identity, a container count, and the checksum that closes it.
pub(crate) const SHORTEST_JOURNAL_LEN: usize = MAGIC_AND_VERSION_LEN + IDENTITY_LEN + 2 + 32;

/// **Why a journal that is not empty does not read** (0.70.0 Series 4d-fix §4): too short to be one, its own checksum not matching its bytes, or not beginning as one. **Not**
/// a journal of a newer version (its checksum and its magic are right: `archive::import`'s decode names that prikk) and not a journal whose fields do not parse under a right checksum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unreadable {
    /// Shorter than the shortest journal.
    TooShort,
    /// The last 32 bytes are not the SHA-256 of the rest.
    Checksum,
    /// The checksum is right and the first eight bytes are not a journal's.
    Magic,
}

impl Unreadable {
    /// What the sentences say of it.
    pub(crate) const fn describe(self) -> &'static str {
        match self {
            Self::TooShort => "too short to be a journal",
            Self::Checksum => "cut short or changed: its own checksum does not match its bytes",
            Self::Magic => "not a journal: it does not begin as one",
        }
    }
}

/// `Some(why)` when `bytes` (not empty) is a journal that does not read.
pub(crate) fn unreadable(bytes: &[u8]) -> Option<Unreadable> {
    if bytes.len() < SHORTEST_JOURNAL_LEN {
        return Some(Unreadable::TooShort);
    }
    let (body, declared) = bytes.split_at(bytes.len() - 32);
    if prikk_hash::sha256(body).as_slice() != declared {
        return Some(Unreadable::Checksum);
    }
    if body.get(..8) != Some(&JOURNAL_MAGIC[..]) {
        return Some(Unreadable::Magic);
    }
    None
}

/// The id of a journal that does not read: **the first 16 hex characters of the SHA-256 of its bytes**, for every such journal (one shorter than its header included), so what the user
/// cancels is exactly what `doctor` showed.
pub(crate) fn unreadable_id(bytes: &[u8]) -> String {
    prikk_hash::to_hex(&prikk_hash::sha256(bytes))
        .chars()
        .take(16)
        .collect()
}

/// **The one sentence for a journal that does not read** (writers' refusal, the import's, `doctor`'s, the cancel's): what it is, what that means, the one way on.
pub(crate) fn unreadable_sentence(id: &str, why: Unreadable) -> String {
    format!(
        "the archive import journal (.prikk/import/journal, id {id}) does not read: it is {}. Every repository writer and every import refuses while it is present. \
         Run `prikk doctor --cancel-import {id}`: it saves the journal's bytes to the recovery log and empties the journal, and removes nothing, because nothing can say what an import that wrote it \
         may have written; then `prikk verify` and `prikk doctor` name what is left; then run the same import again",
        why.describe()
    )
}

/// A journal that is present: not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Present {
    /// What `doctor --cancel-import` takes.
    pub id: String,
    /// `Some` when it does not read.
    pub unreadable: Option<Unreadable>,
}

/// `Some` when a non-empty journal is present; `None` otherwise -- absent, or emptied at the commit point or by `cancel_import`, both of which read identically to "no import in
/// progress". The id is the archive's (its fixed-position field) for a journal that reads, and the SHA-256 one for a journal that does not ([`unreadable_id`]).
pub(crate) fn present(layout: &RepositoryLayout) -> Result<Option<Present>> {
    let root = layout.repository_mutation_root();
    let relative = layout.repository_relative(&layout.import_journal_path())?;
    let Some(bytes) = read_file_if_exists(root, &relative)? else {
        return Ok(None);
    };
    if bytes.is_empty() {
        return Ok(None);
    }
    if let Some(why) = unreadable(&bytes) {
        return Ok(Some(Present {
            id: unreadable_id(&bytes),
            unreadable: Some(why),
        }));
    }
    let identity = bytes
        .get(MAGIC_AND_VERSION_LEN..MAGIC_AND_VERSION_LEN + IDENTITY_LEN)
        .ok_or_else(|| {
            PrikkError::Integrity("import journal is too short to name its own id".to_string())
        })?;
    Ok(Some(Present {
        id: short_id(identity),
        unreadable: None,
    }))
}

/// `Some(short id)` when a non-empty journal is present (see [`present`]).
pub(crate) fn short_id_if_present(layout: &RepositoryLayout) -> Result<Option<String>> {
    Ok(present(layout)?.map(|present| present.id))
}

/// The id both this module and `archive::import` print: the first 16 hex characters of the
/// archive's own manifest checksum, matching `recovery_log::ID_LEN`'s own convention for a short,
/// printable id.
pub(crate) fn short_id(archive_identity: &[u8]) -> String {
    prikk_hash::to_hex(archive_identity)
        .chars()
        .take(16)
        .collect()
}

/// Called from inside [`crate::lock::ActiveLock::acquire`] itself for the default session -- see
/// that function's own doc comment for why this is the structural half of RFC 155 §9.5's "every
/// repository writer refuses" rule.
/// **What works while a journal is present, in one text** (the writers' refusal, `verify`, `doctor`): for a journal that reads, the same import again (it resumes) or the
/// cancel; for one that does not read, only the cancel, as [`unreadable_sentence`] says. A command that is not an import (`ref complete`, say) is not named: every writer
/// refuses while the journal is present, and it would refuse too.
pub(crate) fn way_on(present: &Present) -> String {
    let id = &present.id;
    match present.unreadable {
        Some(why) => format!(
            "the archive import journal (id {id}) does not read: it is {}; run `prikk doctor --cancel-import {id}` (it saves the journal's bytes to the recovery log and \
             empties it, and removes nothing), then run the same import again",
            why.describe()
        ),
        None => format!(
            "an archive import did not finish (id {id}); run the same import again (it resumes; where a file it wrote has been changed it refuses and names what to do), \
             or `prikk doctor --cancel-import {id}`"
        ),
    }
}

pub(crate) fn refuse_while_present(layout: &RepositoryLayout) -> Result<()> {
    let Some(present) = present(layout)? else {
        return Ok(());
    };
    if let Some(why) = present.unreadable {
        return Err(PrikkError::lock_conflict(unreadable_sentence(
            &present.id,
            why,
        )));
    }
    let id = present.id;
    Err(PrikkError::lock_conflict(format!(
        "an archive import did not finish (id {id}); every repository writer refuses while its \
         journal is present -- run the same import again (it resumes; where a file it wrote \
         has been changed it refuses and names what to do), or `prikk doctor --cancel-import {id}`"
    )))
}
