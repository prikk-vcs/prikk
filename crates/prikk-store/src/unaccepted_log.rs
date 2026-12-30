//! **The log of work taken back** (0.72.0, repository format 12; RFC 175 §3): one append-only file, `.prikk/unaccepted.container`, of framed records of two kinds, *unaccepted*
//! (`prikk sync unaccept` took these claims back) and *accepted* (`prikk sync accept` of an artifact that carried a claim taken back brought it back), **in one order, the last
//! record about a claim deciding**. A claim taken back is no longer pending: its patches are not listed by `sync pending`, are not roots of `verify`'s walk (so they read as
//! unreached, as after `uncommit`), and are left out of an archive; **the objects stay on disk**, and nothing deletes them.
//!
//! **The frames are the trust chain's** (`trust_chain::framed`: magic, version, body length, SHA-256 checksum, body), so a torn tail and a damaged record are told apart by the one
//! rule every appended file here follows. A record's body is `kind` (`1` unaccepted, `2` accepted), the number of claims (`u32`), and that many claim ids (32 bytes each), **in
//! ascending order and without repeats**; one command writes **one record**, so a stop leaves the command either done or not done, never half of it.
//!
//! **A damaged or missing log is never read as "nothing was taken back"** (that would bring withdrawn work back into `sync pending`, `sync seal` and the next archive). The reader
//! refuses with [`damaged`]'s sentence, which names `prikk doctor --unaccept-all` and the sound copy. `format upgrade --to 12` makes the empty file **before** it moves the marker, so
//! at format 12 a missing file is damage, not an empty log. **Below 12 the file is empty or it contradicts the marker** (0.73.0): an empty file is what a stopped upgrade leaves, and every reader goes on; a file that holds a byte is
//! work taken back under a marker that says there is no such log (the marker was flipped, lost and restored low, or a file was planted), and it is **never read as "nothing was taken back"**: `verify` exits `1`, and every command that
//! must know (`sync pending`, `sync accept`, `sync unaccept`, `sync seal`, `archive export`, `show`, the walk of `verify`) refuses, naming `prikk format upgrade --to 12`, which restores the marker whatever the log holds.
//!
//! **Two readings.** A reader that holds no lock ([`Reading::Lockless`]: `sync pending`, `show`, `verify`) may meet an append still being written; it reads the complete records and
//! ignores a tail, which is never called damage. A writer ([`Reading::ForWrite`]: `sync unaccept`, `sync accept`, the repairs) holds the active lock, so a tail it meets is a stopped
//! command's, and it refuses naming `prikk doctor --repair-tails` rather than append behind it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::fsutil::{
    append_file_required, create_new_file_required, read_file_if_exists,
};
use crate::foundation::layout::RepositoryLayout;
use crate::lock::ActiveLock;
use crate::trust_chain::framed::{FrameSpec, FramedReplay, decode_frames, encode_frame_of};

/// The log's frame magic.
const LOG_MAGIC: &[u8; 8] = b"PUNACLG1";
/// The log's frame version.
const LOG_VERSION: u16 = 1;
/// The most claims one record can name: **the format's bound, which a reader enforces.** A writer that has more claims writes several records (`encode_records`), except
/// `sync unaccept`, which is one record, all or nothing, and refuses before it writes over more.
pub(crate) const MAX_CLAIMS_PER_RECORD: usize = 65_536;

#[cfg(test)]
thread_local! {
    /// A test lowers the writer's limit to see the several-records paths without 65,537 claims. The reader's bound stays [`MAX_CLAIMS_PER_RECORD`].
    static WRITE_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_CLAIMS_PER_RECORD) };
}

/// How many claims a writer puts in one record.
fn write_limit() -> usize {
    #[cfg(test)]
    {
        WRITE_LIMIT.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        MAX_CLAIMS_PER_RECORD
    }
}

/// Run `body` with the writer's limit lowered to `limit` (this thread only).
#[cfg(test)]
pub(crate) fn with_write_limit<T>(limit: usize, body: impl FnOnce() -> T) -> T {
    let before = WRITE_LIMIT.with(|cell| cell.replace(limit));
    let out = body();
    WRITE_LIMIT.with(|cell| cell.set(before));
    out
}
const MAX_BODY: u64 = 1 + 4 + 32 * MAX_CLAIMS_PER_RECORD as u64;

/// What a record says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `prikk sync unaccept` took these claims back.
    Unaccepted,
    /// `prikk sync accept` of an artifact that carried these claims, taken back, brought them back.
    Accepted,
}

impl Kind {
    const fn code(self) -> u8 {
        match self {
            Self::Unaccepted => 1,
            Self::Accepted => 2,
        }
    }
}

/// One record: a kind and the claims it is about (ascending, no repeats, at least one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogRecord {
    pub(crate) kind: Kind,
    pub(crate) claims: Vec<ObjectId>,
}

pub(crate) struct LogSpec;

impl FrameSpec for LogSpec {
    const MAGIC: &'static [u8; 8] = LOG_MAGIC;
    const VERSION: u16 = LOG_VERSION;
    const MAX_BODY: u64 = MAX_BODY;
    const NOUN: &'static str = "unaccepted log";
    type Item = LogRecord;

    fn decode_body(body: &[u8]) -> Result<LogRecord> {
        decode_body(body)
    }
}

fn decode_body(body: &[u8]) -> Result<LogRecord> {
    let mut cursor = ByteCursor::new(body);
    let kind = match cursor.read_array::<1>()?[0] {
        1 => Kind::Unaccepted,
        2 => Kind::Accepted,
        other => {
            return Err(PrikkError::MalformedData(format!(
                "an unaccepted-log record of kind {other}, which this prikk does not know"
            )));
        }
    };
    let count = usize::try_from(cursor.read_u32()?).unwrap_or(usize::MAX);
    if count == 0 || count > MAX_CLAIMS_PER_RECORD {
        return Err(PrikkError::MalformedData(format!(
            "an unaccepted-log record names {count} claims"
        )));
    }
    // Grown by `push`: `count` is read from the file (bounded by `MAX_CLAIMS_PER_RECORD`), and nothing is reserved for it before the ids are read.
    let mut claims: Vec<ObjectId> = Vec::new();
    for _ in 0..count {
        let id = ObjectId::from_bytes(cursor.read_array::<32>()?);
        if claims.last().is_some_and(|last| *last >= id) {
            return Err(PrikkError::MalformedData(
                "an unaccepted-log record's claims are not in ascending order without repeats"
                    .to_string(),
            ));
        }
        claims.push(id);
    }
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "an unaccepted-log record has bytes after its last claim".to_string(),
        ));
    }
    Ok(LogRecord { kind, claims })
}

fn encode_body(record: &LogRecord) -> Result<Vec<u8>> {
    let count = u32::try_from(record.claims.len())
        .map_err(|_| PrikkError::MalformedData("too many claims for one record".to_string()))?;
    let mut body = Vec::with_capacity(5 + 32 * record.claims.len());
    body.push(record.kind.code());
    body.extend_from_slice(&count.to_be_bytes());
    for claim in &record.claims {
        body.extend_from_slice(claim.as_bytes());
    }
    Ok(body)
}

/// The frame bytes of a record (ascending ids, no repeats: the caller's set is sorted here).
///
/// # Errors
/// A record with no claim, or with more than a record can hold.
pub(crate) fn encode_record(kind: Kind, claims: &BTreeSet<ObjectId>) -> Result<Vec<u8>> {
    let limit = write_limit();
    if claims.is_empty() || claims.len() > limit {
        return Err(PrikkError::Precondition(format!(
            "taking work back is one record, all or nothing, and one record holds 1 to {limit} claims; this one names {}. Nothing was written",
            claims.len()
        )));
    }
    let record = LogRecord {
        kind,
        claims: claims.iter().copied().collect(),
    };
    encode_frame_of::<LogSpec>(&encode_body(&record)?)
}

/// **Several records for more claims than one record holds**, each ascending (the claims are split in id order); no claim is in two of them. A set of no claims is refused.
pub(crate) fn encode_records(kind: Kind, claims: &BTreeSet<ObjectId>) -> Result<Vec<Vec<u8>>> {
    if claims.is_empty() {
        return Err(PrikkError::Precondition(
            "a record of the log of work taken back names at least one claim".into(),
        ));
    }
    let ids: Vec<ObjectId> = claims.iter().copied().collect();
    ids.chunks(write_limit().max(1))
        .map(|chunk| encode_record(kind, &chunk.iter().copied().collect()))
        .collect()
}

fn relative(layout: &RepositoryLayout) -> Result<PathBuf> {
    layout.repository_relative(&layout.unaccepted_log_path())
}

/// How the log is read (module doc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// No lock is held: a tail may be an append in flight, and is ignored.
    Lockless,
    /// The active lock is held: a tail is a stopped command's, and refuses.
    ForWrite,
}

/// What a whole read of the log learned.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct LogState {
    /// The claims whose last record is *unaccepted*.
    pub(crate) taken_back: BTreeSet<ObjectId>,
    /// How many records were read.
    pub(crate) records: usize,
    /// Bytes of an incomplete record at the end (a reader without the lock ignores them).
    pub(crate) trailing_partial_bytes: usize,
}

/// **The way out of a log that is damaged inside or missing, as `verify` and `doctor` say it** (`WayOut::UnacceptedLog`): nothing of the sealed history is damaged, so the
/// sound-copy sequence is not it.
pub(crate) fn way_out_sentence() -> String {
    "nothing of the sealed history is damaged, and no sound copy is needed: run `prikk doctor --unaccept-all --plan-only` to see what it would do, and the same command without \
     `--plan-only` does it. It keeps the damaged file, takes back every accepted claim whose patches no block holds, and begins a new log; accepted work that you still wanted is no \
     longer pending either, and an artifact that carries it (the same one, or a later one from the same branch) brings it back"
        .to_string()
}

/// **The sentence of a log that cannot be read**, said by every reader and writer that refuses over it, so the way out is said once.
pub(crate) fn damaged(detail: &str) -> PrikkError {
    PrikkError::Integrity(format!(
        "the log of work taken back (`.prikk/unaccepted.container`) {detail}, so what was taken back here is not known, and prikk will not read it as \"nothing was taken back\" (that would bring withdrawn work back into the pending list, into a seal and into the next archive). The way out: `prikk doctor --unaccept-all --plan-only` shows it and `prikk doctor --unaccept-all` does it: it keeps the damaged file, takes back all accepted work that is not sealed, and begins a new log, so nothing that was taken back returns by itself; work you still want is accepted again from an artifact that carries it. Or restore this repository's whole `.prikk/` from a copy made before the damage"
    ))
}

/// **`sync seal` of a claim `prikk sync unaccept` took back** refuses, naming accepting its artifact again; a log that cannot be read refuses too (never read as "nothing was taken
/// back"). Called under the lock the seal holds. 0.73.0: `sync seal --claim` asks it of every claim of a batch **before** it says a claim's parent is not reached, so a claim whose parent was taken back too is told what was done to it.
///
/// # Errors
/// [`PrikkError::Precondition`] naming the claim and `prikk sync accept <artifact>`; an incomplete end of the log refuses (the last command may not have been done).
pub fn refuse_a_taken_back_claim(layout: &RepositoryLayout, claim_id: ObjectId) -> Result<()> {
    // 0.73.0: read for writing, so that an incomplete end refuses a seal as it refuses `sync unaccept` and `sync accept` (the last of them may not have been done).
    if read(layout, Reading::ForWrite)?
        .taken_back
        .contains(&claim_id)
    {
        return Err(PrikkError::Precondition(format!(
            "claim {claim_id} was taken back in this repository (`prikk sync unaccept`), so its patches are held but no longer accepted, and nothing seals them. To seal them, accept an artifact that carries them with `prikk sync accept <artifact>` (the same one, or a later one from the same branch: the work comes back only that way, so keep the artifact if you may want it). Nothing was written"
        )));
    }
    Ok(())
}

/// The words that begin the sentence of a log that contradicts the marker: the one producer ([`contradicted_sentence`]) and the one classifier ([`is_contradiction`]) share them.
const CONTRADICTION_LEAD: &str = "`.prikk/unaccepted.container` holds work that was taken back here, and only a repository of format 12 has it, but `.prikk/FORMAT` reads";

/// **The sentence of a log that holds a byte under a marker below 12.** The way out is one command, and it is the only one: moving the file aside would bring back the work that was taken back.
pub(crate) fn contradicted_sentence(layout: &RepositoryLayout) -> String {
    format!(
        "{CONTRADICTION_LEAD} {}: the marker is damaged or old, and nothing reads this as \"nothing was taken back\" (that would bring withdrawn work back into the pending list, into a seal and into the next archive). \
         `prikk format upgrade --to 12` restores the marker and keeps the log as it is; where the log itself then needs a repair, it says which. Do not move the file aside or delete it: that brings the work that was taken back here back",
        layout.format().number()
    )
}

/// Whether `message` is [`contradicted_sentence`] (a row of `verify` for the log, below format 12, can be nothing else).
pub(crate) fn is_contradiction(message: &str) -> bool {
    message.starts_with(CONTRADICTION_LEAD)
}

/// The sentence of a log that ends in an incomplete record.
pub(crate) fn torn_tail(bytes: usize) -> PrikkError {
    PrikkError::Integrity(format!(
        "the log of work taken back (`.prikk/unaccepted.container`) ends in an incomplete record ({bytes} byte(s): a `prikk sync unaccept` or `prikk sync accept` was stopped while it wrote), so nothing is appended behind it. `prikk doctor --repair-tails` removes it, saving it first; then run the command again (an incomplete record is a step that did not happen)"
    ))
}

fn fold(replay: &FramedReplay<LogRecord>) -> LogState {
    let mut taken_back: BTreeSet<ObjectId> = BTreeSet::new();
    for record in &replay.items {
        match record.kind {
            Kind::Unaccepted => taken_back.extend(record.claims.iter().copied()),
            Kind::Accepted => {
                for claim in &record.claims {
                    taken_back.remove(claim);
                }
            }
        }
    }
    LogState {
        taken_back,
        records: replay.items.len(),
        trailing_partial_bytes: replay.trailing_partial_bytes,
    }
}

/// The file's frames, judged: `Ok(None)` for a file that is not there.
fn replay_file(layout: &RepositoryLayout) -> Result<Option<FramedReplay<LogRecord>>> {
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?
    else {
        return Ok(None);
    };
    Ok(Some(decode_frames::<LogSpec>(&bytes)?))
}

/// What a whole read of the log came to, before it is turned into an error or a state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Judgement {
    /// Every record reads (and a tail, if any, is counted in the state).
    Sound(LogState),
    /// The file is not there at format 12.
    Missing,
    /// A record does not read; the sentence says where.
    Damaged(String),
    /// **0.73.0: the marker names a format below 12, and the file holds a byte.** An empty file there is what a stopped upgrade leaves, and reads as an empty, sound log.
    Contradicted,
}

/// Judge the log's file: **no error is an answer**. Below format 12 there is no log: an empty file (or none) is the empty, sound answer, and one that holds a byte is [`Judgement::Contradicted`].
///
/// # Errors
/// The read's own I/O errors.
pub(crate) fn judge(layout: &RepositoryLayout) -> Result<Judgement> {
    if !layout.format().has_unaccepted_log() {
        return Ok(
            if raw_bytes(layout)?.is_some_and(|bytes| !bytes.is_empty()) {
                Judgement::Contradicted
            } else {
                Judgement::Sound(LogState::default())
            },
        );
    }
    let replay = match replay_file(layout) {
        Ok(Some(replay)) => replay,
        Ok(None) => return Ok(Judgement::Missing),
        Err(error @ PrikkError::Io { .. }) => return Err(error),
        Err(error) => return Ok(Judgement::Damaged(format!("does not read ({error})"))),
    };
    if let Some((offset, message)) = replay.first_failure() {
        return Ok(Judgement::Damaged(format!(
            "has a record at byte offset {offset} that does not read ({message})"
        )));
    }
    Ok(Judgement::Sound(fold(&replay)))
}

/// **Read the log.** Below format 12 there is none and nothing is taken back. At 12: a missing file, a record that does not read, and (for a writer) an incomplete tail are errors
/// with the sentences above; a reader without the lock ignores a tail.
///
/// # Errors
/// [`damaged`] for a missing file and for any record that does not read; [`torn_tail`] for a writer that meets an incomplete tail; the read's own I/O errors.
pub(crate) fn read(layout: &RepositoryLayout, reading: Reading) -> Result<LogState> {
    match judge(layout)? {
        Judgement::Missing => Err(damaged("is missing")),
        Judgement::Damaged(detail) => Err(damaged(&detail)),
        Judgement::Contradicted => Err(PrikkError::Integrity(contradicted_sentence(layout))),
        Judgement::Sound(state) => {
            if reading == Reading::ForWrite && state.trailing_partial_bytes != 0 {
                return Err(torn_tail(state.trailing_partial_bytes));
            }
            Ok(state)
        }
    }
}

/// **How many bytes of an incomplete record end the log** (0.73.0), `0` where it ends at a record, below format 12 and where the log cannot be read: what `sync pending` says in a line, because a reader that
/// holds no lock goes on past the end (it may be an append in flight) and a stopped `sync unaccept` or `sync accept` would otherwise leave no word anywhere that its work may not have been done.
pub(crate) fn incomplete_end_bytes(layout: &RepositoryLayout) -> usize {
    match judge(layout) {
        Ok(Judgement::Sound(state)) => state.trailing_partial_bytes,
        _ => 0,
    }
}

/// The sentence of a log that ends in an incomplete record, for a reader that goes on past it (`sync pending`): **the last `sync unaccept` or `sync accept` may not have been done.**
pub(crate) fn incomplete_end_note(bytes: usize) -> String {
    format!(
        "the log of work taken back ends in an incomplete record ({bytes} byte(s)): the last `prikk sync unaccept` or `prikk sync accept` may not have been done, and nothing is appended behind it. `prikk doctor --repair-tails` removes it, saving it first, and then the command is run again if it was meant"
    )
}

/// The claims taken back, read without a lock.
///
/// # Errors
/// As [`read`].
pub(crate) fn taken_back_claims(layout: &RepositoryLayout) -> Result<BTreeSet<ObjectId>> {
    Ok(read(layout, Reading::Lockless)?.taken_back)
}

/// The claims taken back where the log can be read, and **`None` where it cannot** (damaged, missing): for the readers that go on without it and say so (`show`, `verify`'s walk).
pub(crate) fn taken_back_claims_if_readable(
    layout: &RepositoryLayout,
) -> Option<BTreeSet<ObjectId>> {
    taken_back_claims(layout).ok()
}

/// **Append one record**, durably: the only write of `sync unaccept` (all or nothing). The caller holds the active lock (the witness). The log is read for
/// writing first, so a damaged, missing or torn log refuses before a byte is written.
///
/// # Errors
/// As [`read`] for a writer; the append's own errors.
pub(crate) fn append(
    layout: &RepositoryLayout,
    _active_lock: &ActiveLock,
    kind: Kind,
    claims: &BTreeSet<ObjectId>,
) -> Result<()> {
    read(layout, Reading::ForWrite)?;
    let frame = encode_record(kind, claims)?;
    append_file_required(
        layout.repository_mutation_root(),
        &relative(layout)?,
        &frame,
    )
}

/// **Append one or more records** (`sync accept`: the claims it brings back may be more than one record holds). Each record is its own append: **a stop between two is safe**, because the
/// claims not yet written are still taken back, and the same command run again writes them. `sync unaccept` uses [`append`]: one record, all or nothing.
///
/// # Errors
/// As [`append`].
pub(crate) fn append_all(
    layout: &RepositoryLayout,
    _active_lock: &ActiveLock,
    kind: Kind,
    claims: &BTreeSet<ObjectId>,
) -> Result<()> {
    read(layout, Reading::ForWrite)?;
    let relative = relative(layout)?;
    for frame in encode_records(kind, claims)? {
        append_file_required(layout.repository_mutation_root(), &relative, &frame)?;
    }
    Ok(())
}

/// **Make the empty log** (`format upgrade --to 12`, before the marker moves). A file that is there **is kept as it is, whatever it holds** (0.73.0): a sound log is an upgrade that stopped after this
/// step; a torn or damaged one, or one planted, has its own way out at format 12 (`doctor --repair-tails`, `doctor --unaccept-all`), which [`way_out_after_the_upgrade`] names, and moving it aside would bring
/// back what it took back. **`true` when this call made the file**, `false` when it found one (the note of the upgrade says it wrote the log only then).
///
/// # Errors
/// The create's own errors.
pub(crate) fn create_empty_if_absent(layout: &RepositoryLayout) -> Result<bool> {
    let relative = relative(layout)?;
    match create_new_file_required(layout.repository_mutation_root(), &relative, &[]) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err.into()),
    }
}

/// **What an upgrade to 12 says of the log it kept** (0.73.0): `None` where the log reads sound, and otherwise the sentence naming the log's own way out, so that the one command that restores the marker is
/// never the last word over a log that still needs a repair. A torn end names `prikk doctor --repair-tails` and says what it costs (the last command may not have been done); damage names `--unaccept-all`.
pub(crate) fn way_out_after_the_upgrade(layout: &RepositoryLayout) -> Option<String> {
    match judge(layout) {
        Ok(Judgement::Sound(state)) if state.trailing_partial_bytes != 0 => Some(format!(
            "the log of work taken back ends in an incomplete record ({} byte(s)), which is a `prikk sync unaccept` or `prikk sync accept` that was stopped while it wrote: `prikk doctor --repair-tails` removes it (saving it first), after which the last of those commands may not have been done, and `prikk sync pending` shows what is pending",
            state.trailing_partial_bytes
        )),
        Ok(Judgement::Damaged(detail)) => Some(format!(
            "the log of work taken back {detail}: {}",
            way_out_sentence()
        )),
        Ok(Judgement::Missing) => Some(format!(
            "the log of work taken back is missing: {}",
            way_out_sentence()
        )),
        // below 12 and holding a byte: the marker moved, and the log still contradicts it; the one command that ends it
        Ok(Judgement::Contradicted) => Some(contradicted_sentence(layout)),
        _ => None,
    }
}

/// Whether the log's file is there, whatever the repository's format: **the file proves format 12** to a lost marker (`format upgrade` restores 12 when it finds it).
///
/// # Errors
/// The read's own I/O errors.
pub(crate) fn file_exists(layout: &RepositoryLayout) -> Result<bool> {
    Ok(read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?.is_some())
}

/// The log's own tail and damage, as `verify`'s tails row reports them: `(trailing partial bytes, where they begin, the first damaged record's message)`. A missing file at format 12
/// is damage. Below format 12 the row is empty, unless the file holds a byte (0.73.0): then it says [`contradicted_sentence`].
pub(crate) fn tail_status(layout: &RepositoryLayout) -> (usize, usize, Option<String>) {
    if !layout.format().has_unaccepted_log() {
        return (
            0,
            0,
            matches!(judge(layout), Ok(Judgement::Contradicted))
                .then(|| contradicted_sentence(layout)),
        );
    }
    match replay_file(layout) {
        Ok(Some(replay)) => (
            replay.trailing_partial_bytes,
            replay.tail_offset,
            replay.first_failure().map(|(offset, message)| {
                format!("a record at byte offset {offset} does not read: {message}")
            }),
        ),
        Ok(None) => (
            0,
            0,
            Some("the file is missing, and a repository of format 12 always has it".to_string()),
        ),
        Err(error) => (0, 0, Some(error.to_string())),
    }
}

/// The log's bytes and what they hold, for the repairs: `None` where there is no file.
///
/// # Errors
/// The read's own I/O errors.
pub(crate) fn raw_bytes(layout: &RepositoryLayout) -> Result<Option<Vec<u8>>> {
    read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)
}

/// The path of the log relative to the repository, as the repairs and the recovery log name it.
///
/// # Errors
/// A path outside the repository.
pub(crate) fn relative_path(layout: &RepositoryLayout) -> Result<PathBuf> {
    relative(layout)
}

/// The frames of a whole new log holding one *unaccepted* record for `claims` (empty bytes for none): what `doctor --unaccept-all` writes in one replacement.
///
/// # Errors
/// More claims than a record holds.
pub(crate) fn whole_new_log(claims: &BTreeSet<ObjectId>) -> Result<Vec<u8>> {
    if claims.is_empty() {
        return Ok(Vec::new());
    }
    // More claims than one record holds are several records of the one replacement.
    Ok(encode_records(Kind::Unaccepted, claims)?.concat())
}

#[cfg(test)]
mod tests;
