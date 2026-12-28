//! **`trust export` and `trust import`** (RFC 172 §8 item 3; 0.61.0 Series 5): a fresh stage with the live repository's trust.
//!
//! **A deliberate command, never a side effect of any other import** (RFC 172 §8 item 2 stands: `archive import`, `bundle import` and `sync accept` adopt nothing).
//! The file is [`TrustRecordFile`](crate::trust_chain::record_file::TrustRecordFile): the source's root epoch, every key it binds, and its chain, byte for byte; it carries
//! no history and no seed.
//!
//! * **`export`** reads no seed and opens the repository for reading. It works for a source never upgraded (no chain: the policy and its keys) and for a format-9 one.
//!   It refuses a source that has no trust record, and one whose containers have a torn tail or damage (it never exports a record that is mid-append).

use prikk_error::{PrikkError, RefusalKind, Result};

use crate::foundation::layout::RepositoryLayout;
use crate::trust_chain::TransitionAction;
use crate::trust_chain::anchor::replay_anchor;
use crate::trust_chain::derive::{TrustInput, derive_input, derive_trust_set, derive_with_input};
use crate::trust_chain::record_file::TrustRecordFile;
use crate::trust_chain::witness::replay_witness;
use crate::trust_index::replay_trust_keys;

pub(super) fn refuse(id: &'static str, message: impl Into<String>) -> PrikkError {
    PrikkError::Refusal {
        kind: RefusalKind::Named { id },
        message: message.into(),
    }
}

/// The trust record of `layout` as a file's bytes. **Reads only.**
///
/// # Errors
/// `no-trust-record` for a repository that never adopted a key; the chain's own refusal for a damaged chain; a torn tail on any of the three containers, naming
/// `prikk doctor --repair-tails`.
pub fn export_trust_record(layout: &RepositoryLayout) -> Result<Vec<u8>> {
    layout.require_current_format()?;
    // **One read** (0.68.0 Series 3 W1): the policy, the keys and the chain are the input of one derivation, and the file is built from that input. `export` takes no lock, and
    // it read the three a second and a third time after the derivation: a trust change that landed between those reads made a file of two states, which the check below
    // refused as damage (on format 8, 21 of 49 reads around a change; external 086's `probe57`). A record that disagrees with itself is the same record on a second read, and keeps
    // its error.
    let (input, derived) = derive_with_input(layout)?;
    if input.key_container_damaged {
        return Err(PrikkError::Integrity(
            "the trust key container has a damaged record; nothing is exported from it (run `prikk doctor`)"
                .to_string(),
        ));
    }
    for (what, tail) in [
        ("the trust key container", input.keys_tail),
        ("the trust policy container", input.policy_tail),
        ("the trust chain", derived.chain_tail),
        ("the trust witness", derived.witness_tail),
        ("the trust anchor", derived.anchor_tail),
    ] {
        if tail.trailing_partial_bytes != 0 {
            return Err(PrikkError::Integrity(format!(
                "{what} has an incomplete tail at byte offset {} ({} byte(s)): the record is mid-append, and nothing is exported from it; run `prikk doctor --repair-tails`",
                tail.tail_offset, tail.trailing_partial_bytes
            )));
        }
    }
    if input.snapshot.is_none() && derived.chain.is_empty() {
        return Err(refuse(
            "no-trust-record",
            "this repository has no trust record to export: no key was ever adopted here",
        ));
    }
    let file = TrustRecordFile {
        policy: input.snapshot,
        keys: input.entries,
        chain: derived
            .chain
            .iter()
            .map(|stored| stored.record.clone())
            .collect(),
    };
    // The file must derive to the very record it was read from.
    let check = derive_input(TrustInput::from_parts(
        file.policy.clone(),
        file.keys.clone(),
        derived.chain.clone(),
    ))?;
    match check {
        Ok(again) if again.trust_tip == derived.trust_tip => {}
        _ => {
            return Err(PrikkError::Integrity(
                "the trust record read from the containers does not derive to this repository's trust tip; nothing is exported"
                    .to_string(),
            ));
        }
    }
    file.encode()
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------
// trust import
// ---------------------------------------------------------------------------------------------------------------------------------------------------------------

use crate::foundation::fsutil::{
    read_file_if_exists, remove_file_if_present_required, write_file_atomically,
};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::trust_chain::container::StoredTransition;
use crate::trust_chain::container::{append_record, replay_transitions};
use crate::trust_chain::{encode_record_body, record_hash_of_body};
use crate::trust_index::{
    TrustKeyEntry, append_trust_key_entry, append_trust_policy_snapshot, replay_trust_policy,
};

/// One key the imported record binds, and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportedKey {
    /// The bound id.
    pub key_id: String,
    /// Its public key, in hex.
    pub public_key: String,
    /// `adopted`, `removed` or `retired`.
    pub state: &'static str,
}

/// What `trust import` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportedTrust {
    /// `true`: something was written. `false`: the stage already held exactly this record (a repeat after the last write).
    pub imported: bool,
    /// `true` when the stage held a prefix of this file's record and this run completed it.
    pub resumed: bool,
    /// Every key the record binds, with where it stands.
    pub keys: Vec<ImportedKey>,
    /// The adopted ids now, in adoption order.
    pub adopted: Vec<String>,
    /// How many transitions the chain holds.
    pub transitions: usize,
    /// The trust tip, in hex: the source's.
    pub trust_tip: String,
}

/// What `trust import`'s journal holds.
pub(crate) enum Journal {
    /// The hash of the trust-record file the import was started for (hex).
    Names(String),
    /// A file at the journal's path that is not one of ours.
    Unreadable,
}

const JOURNAL_MAGIC: &str = "prikk-trust-import-journal-v1";

/// The hash a journal names a trust-record file by: the SHA-256 of the file's bytes, in hex.
fn journal_hash(bytes: &[u8]) -> String {
    prikk_hash::to_hex(&prikk_hash::sha256(bytes))
}

fn journal_relative(layout: &RepositoryLayout) -> Result<std::path::PathBuf> {
    layout.repository_relative(&layout.trust_import_journal_path())
}

/// The journal as `trust import` and `doctor` read it: `None` when there is none.
pub(crate) fn read_journal(layout: &RepositoryLayout) -> Result<Option<Journal>> {
    let Some(bytes) = read_file_if_exists(
        layout.repository_mutation_root(),
        &journal_relative(layout)?,
    )?
    else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.split('\n');
    Ok(Some(
        match (lines.next(), lines.next(), lines.next(), lines.next()) {
            (Some(JOURNAL_MAGIC), Some(hash), Some(""), None)
                if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                Journal::Names(hash.to_string())
            }
            _ => Journal::Unreadable,
        },
    ))
}

/// Write the journal atomically (a whole file or none), **before** the import's first write.
fn write_journal(layout: &RepositoryLayout, hash: &str) -> Result<()> {
    write_file_atomically(
        layout.repository_mutation_root(),
        &journal_relative(layout)?,
        format!("{JOURNAL_MAGIC}\n{hash}\n").as_bytes(),
    )
}

/// Remove the journal, **after** the import's last write.
fn remove_journal(layout: &RepositoryLayout) -> Result<()> {
    remove_file_if_present_required(
        layout.repository_mutation_root(),
        &journal_relative(layout)?,
    )
    .map(|_| ())
}

/// **The two ways on from a left-over journal** (0.63.0 Series 1 part J; the one sentence `doctor`'s finding and the other-file refusal both say). `hash` is the file the journal
/// names, when it reads.
///
/// * **the same file again:** `prikk trust import <that file>` completes the import, or, with everything written, removes the journal;
/// * **or a new stage:** in a new, empty directory you have created, `prikk init` (`init` does not create the directory). The stage was fresh, and nothing else was written to it. **There is no repair of the journal itself**: removing it by hand over a
///   prefix leaves a stage that refuses every file.
pub(crate) fn journal_ways_on(hash: Option<&str>) -> String {
    match hash {
        Some(hash) => format!(
            "two ways on: run `prikk trust import <the file whose sha256 is {hash}>` (it completes the import, or, with everything written, removes the journal), or make a new stage (in a new, empty directory you have created, run `prikk init`; the stage was fresh, and nothing else was written to it)"
        ),
        None => "the journal does not read, so no file can be named to complete it: make a new stage (in a new, empty directory you have created, run `prikk init`; the stage was fresh, and nothing else was written to it)".to_string(),
    }
}

fn exists_with_journal(what: &str, hash: Option<&str>) -> PrikkError {
    refuse(
        "trust-record-exists",
        format!(
            "this repository already has a trust record ({what}), and `trust import` only gives one to a repository that has none (made by `prikk init`, before any `trust maintainer add`; `prikk setup` writes one). Nothing was written; {}",
            journal_ways_on(hash)
        ),
    )
}

fn exists(what: &str) -> PrikkError {
    refuse(
        "trust-record-exists",
        format!(
            "this repository already has a trust record ({what}), and `trust import` only gives one to a repository that has none (made by `prikk init`, before any `trust maintainer add`; `prikk setup` writes one). Nothing was written"
        ),
    )
}

/// Import the trust record in `bytes` into `layout`.
///
/// **Only into a repository with no trust record, or to complete an import this file started** (0.61.0 release prep P6: the journal `.prikk/trust/import.journal`, written
/// before the first write and removed after the last, names the file by its hash; a repository whose record merely is a prefix of the file's is refused). **Every check comes
/// before the first write**: the stage's own state, the file's decoding, and the imported chain deriving (by `derive_input`, the one derivation). The
/// writes are ordered keys, then the policy snapshot, then the chain's records, so every state a kill can leave is a prefix of this record.
///
/// # Errors
/// `trust-record-exists` (a different record, or any other); `chain-needs-upgrade` (a chain into a format-6, 7 or 8 stage); `input-undecodable`;
/// `imported-chain-does-not-derive`; a torn tail or a damaged container of the stage, naming `prikk doctor --repair-tails`.
pub fn import_trust_record(layout: &RepositoryLayout, bytes: &[u8]) -> Result<ImportedTrust> {
    layout.require_current_format()?;
    let file = TrustRecordFile::decode(bytes)
        .map_err(|err| refuse("input-undecodable", err.to_string()))?;
    if !file.chain.is_empty() && !layout.format().has_trust_chain() {
        return Err(refuse(
            "chain-needs-upgrade",
            format!(
                "the file holds a trust chain, which a format-{} repository does not have; run `prikk format upgrade` to move the stage to format 10 (a prikk older than this one cannot open a format-10 repository), then import again. Nothing was written",
                layout.format().number()
            ),
        ));
    }
    // 0.69.0 Series 1c: a record that moves a retired key's point earlier is format 11's alone, and a file that holds one is refused by a repository that cannot hold it, **before any
    // write**, naming the step (the file's chain would otherwise be written and then read as damage).
    if !layout.format().admits_move_earlier()
        && file
            .chain
            .iter()
            .any(|record| matches!(record.action, TransitionAction::MovePointEarlier { .. }))
    {
        return Err(refuse(
            "chain-needs-upgrade",
            format!(
                "the file's trust record moves a retired key's point earlier, which needs repository format 11 and this repository is format {}: `prikk format upgrade --to 11` moves it there (a prikk older than 0.69.0 then cannot open it, and says `unsupported format version: 11`), then import again. Nothing was written",
                layout.format().number()
            ),
        ));
    }
    // 0.72.0: a record that retires an AUTHOR key is format 12's alone, refused the same way before any write.
    if !layout.format().admits_author_retirement()
        && file
            .chain
            .iter()
            .any(|record| matches!(record.action, TransitionAction::RetireAuthor { .. }))
    {
        return Err(refuse(
            "chain-needs-upgrade",
            format!(
                "the file's trust record retires an AUTHOR key, which needs repository format 12 and this repository is format {}: `prikk format upgrade --to 12` moves it there (a prikk older than 0.72.0 then cannot open it, and says `unsupported format version: 12`), then import again. Nothing was written",
                layout.format().number()
            ),
        ));
    }
    // The imported record must derive, before anything is written.
    let mut stored = Vec::with_capacity(file.chain.len());
    for record in &file.chain {
        stored.push(StoredTransition {
            record: record.clone(),
            hash: record_hash_of_body(&encode_record_body(record)?),
        });
    }
    let derived = match derive_input(TrustInput::from_parts(
        file.policy.clone(),
        file.keys.clone(),
        stored,
    )) {
        Ok(Ok(derived)) => derived,
        Ok(Err(defect)) => {
            return Err(refuse(
                "imported-chain-does-not-derive",
                format!(
                    "the file's trust record does not derive, and nothing was written: {}",
                    defect.detail
                ),
            ));
        }
        Err(err) => {
            return Err(refuse(
                "imported-chain-does-not-derive",
                format!("the file's trust record does not derive, and nothing was written: {err}"),
            ));
        }
    };
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    // What the stage holds now: it must be nothing, or a prefix of exactly this record.
    let key_replay = replay_trust_keys(layout)?;
    let policy_replay = replay_trust_policy(layout)?;
    let chain_replay = replay_transitions(layout)?;
    let witness_replay = replay_witness(layout)?;
    let anchor_read = replay_anchor(layout)?;
    if key_replay.has_item_failure()
        || policy_replay.has_item_failure()
        || chain_replay.first_failure().is_some()
        || witness_replay.first_failure().is_some()
        || anchor_read.replay.first_failure().is_some()
    {
        return Err(PrikkError::Integrity(
            "a trust container of this repository has a damaged record; nothing is imported over it (run `prikk doctor`)"
                .to_string(),
        ));
    }
    for (what, trailing, offset) in [
        (
            "the trust key container",
            key_replay.trailing_partial_bytes,
            key_replay.tail_offset,
        ),
        (
            "the trust policy container",
            policy_replay.trailing_partial_bytes,
            policy_replay.tail_offset,
        ),
        (
            "the trust chain",
            chain_replay.trailing_partial_bytes,
            chain_replay.tail_offset,
        ),
        (
            "the trust witness",
            witness_replay.trailing_partial_bytes,
            witness_replay.tail_offset,
        ),
        (
            "the trust anchor",
            anchor_read.replay.trailing_partial_bytes,
            anchor_read.replay.tail_offset,
        ),
    ] {
        if trailing != 0 {
            return Err(PrikkError::Integrity(format!(
                "{what} has an incomplete tail at byte offset {offset} ({trailing} byte(s)); run `prikk doctor --repair-tails`, then run the same `trust import` again (nothing was applied)"
            )));
        }
    }
    // The chain the stage holds must agree with its witness (the chain at most one record ahead): a stage whose chain was lost or cut is not one to write into.
    if let Err(detail) =
        crate::trust_chain::witness::check(&chain_replay.items, &witness_replay.items)
    {
        return Err(crate::trust_chain::container::damaged_chain_error(&detail));
    }
    // **And to its anchor, at format 10** (0.63.0 Series 2, RFC 172 §11): by the same rule, with the anchor named; an absent anchor is a loss.
    if layout.format().has_trust_anchor() {
        if !anchor_read.present {
            return Err(crate::trust_chain::container::damaged_chain_error(
                &crate::trust_chain::anchor::absent_detail(),
            ));
        }
        if let Err(detail) = crate::trust_chain::witness::check_against(
            &chain_replay.items,
            &anchor_read.replay.items,
            &crate::trust_chain::witness::ANCHOR_WORDS,
        ) {
            return Err(crate::trust_chain::container::damaged_chain_error(&detail));
        }
    } else {
        // At 9, an anchor that is there is held as a prefix (0.64.0); at 8 and below it can hold nothing.
        crate::trust_chain::anchor::require_held_anchor_is_a_prefix_of_the_chain(layout)?;
    }
    // The journal: **only an import this file started is resumed** (0.61.0 release prep P6, external review 064 finding 1). A repository whose record merely is a prefix
    // of the file's (every repository the file was exported from, at an earlier state) is not a half-finished import, and finishing it would adopt keys into a working
    // repository.
    let file_hash = journal_hash(bytes);
    let journal = read_journal(layout)?;
    let started_by_this_file = match &journal {
        None => false,
        Some(Journal::Names(held)) if *held == file_hash => true,
        Some(Journal::Names(held)) => {
            return Err(exists_with_journal(
                &format!(
                    "an import of another file was started here and not finished (.prikk/trust/import.journal names it, sha256 {held})"
                ),
                Some(held),
            ));
        }
        Some(Journal::Unreadable) => {
            return Err(exists_with_journal(
                "its import journal (.prikk/trust/import.journal) does not read",
                None,
            ));
        }
    };
    let stage_is_empty = key_replay.entries.is_empty()
        && policy_replay.entries.is_empty()
        && chain_replay.items.is_empty()
        && witness_replay.items.is_empty();
    let held_keys: Vec<(String, [u8; 32])> = key_replay
        .entries
        .iter()
        .map(|entry| (entry.key_id.clone(), entry.public_key))
        .collect();
    let keys_done = held_keys.len();
    if file.keys.get(..keys_done) != Some(&held_keys[..]) {
        return Err(exists(
            "its key container holds keys this file's record does not",
        ));
    }
    let policy_done = match (policy_replay.entries.as_slice(), &file.policy) {
        ([], _) => false,
        ([held], Some(ids)) if held.key_ids == *ids => true,
        _ => return Err(exists("its policy is not this file's")),
    };
    let held_chain: Vec<&crate::trust_chain::TransitionRecord> = chain_replay
        .items
        .iter()
        .map(|stored| &stored.record)
        .collect();
    let chain_done = held_chain.len();
    if chain_done > file.chain.len()
        || held_chain
            .iter()
            .zip(&file.chain)
            .any(|(held, own)| *held != own)
    {
        return Err(exists("its chain is not a prefix of this file's"));
    }
    // The order of the writes: keys, then the policy, then the chain. A state out of that order is not a prefix of this record.
    let keys_complete = keys_done == file.keys.len();
    let policy_complete = file.policy.is_none() || policy_done;
    if (policy_done && !keys_complete) || (chain_done > 0 && !(keys_complete && policy_complete)) {
        return Err(exists(
            "what it holds is not a prefix of this file's record",
        ));
    }
    let resumed = keys_done > 0 || policy_done || chain_done > 0;
    let finished = keys_complete && policy_complete && chain_done == file.chain.len();
    // **No journal of this file's: nothing is written into a repository that holds a record** (the contract: only into a repository with no trust record). The one
    // exception writes nothing: a repository that holds exactly this file's record (a repeat after a finished import) is the same record, and the import is a no-op.
    if !started_by_this_file && !stage_is_empty && !finished {
        return Err(exists(
            "it already holds a trust record, and no import of this file started it",
        ));
    }
    if !finished {
        // The journal comes before the first write and goes after the last: every state a kill leaves is nothing, a journal and a prefix, or everything and a journal.
        if !started_by_this_file {
            write_journal(layout, &file_hash)?;
        }
        // Keys, then the policy, then the chain: `TrustInput::read` reads them backwards, and `trust export`'s one read relies on it (see `adopt_maintainer`). A kill leaves a
        // prefix of this order, which is what the `prefix` check above reads.
        for (id, key) in file.keys.iter().skip(keys_done) {
            append_trust_key_entry(
                layout,
                &TrustKeyEntry {
                    key_id: id.clone(),
                    public_key: *key,
                },
            )?;
        }
        if let (Some(ids), false) = (&file.policy, policy_done) {
            append_trust_policy_snapshot(layout, ids)?;
        }
        for record in file.chain.iter().skip(chain_done) {
            append_record(layout, record)?;
        }
    }
    if started_by_this_file || !finished {
        remove_journal(layout)?;
    }
    let now = derive_trust_set(layout)?;
    if now.trust_tip != derived.trust_tip {
        return Err(PrikkError::Integrity(
            "after the import the repository's trust tip is not the file's; the record on disk is a prefix of the file's, and the same `trust import` completes it"
                .to_string(),
        ));
    }
    let state_of = |id: &str| -> &'static str {
        if now.adopted.iter().any(|key| key.key_id == id) {
            "adopted"
        } else if now.retired.iter().any(|key| key.key_id == id) {
            "retired"
        } else {
            "removed"
        }
    };
    // Every id the stage binds: the root epoch's keys, then the ids the chain's adds bound.
    let mut keys: Vec<ImportedKey> = file
        .keys
        .iter()
        .map(|(id, key)| ImportedKey {
            key_id: id.clone(),
            public_key: prikk_hash::to_hex(key),
            state: state_of(id),
        })
        .collect();
    for (id, key) in &now.bindings {
        if !file.keys.iter().any(|(held, _)| held == id) {
            keys.push(ImportedKey {
                key_id: id.clone(),
                public_key: prikk_hash::to_hex(key),
                state: state_of(id),
            });
        }
    }
    Ok(ImportedTrust {
        imported: !finished,
        resumed: resumed && !finished,
        keys,
        adopted: now.adopted.iter().map(|key| key.key_id.clone()).collect(),
        transitions: now.chain.len(),
        trust_tip: prikk_hash::to_hex(&now.trust_tip),
    })
}
