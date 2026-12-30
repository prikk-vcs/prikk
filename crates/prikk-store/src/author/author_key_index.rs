//! AUTHOR key-material container (DC-53 Stage 1, restaged per
//! `.git-exclude/reviewed/DC-53-stage-1-report-ruling-v1.md` §2-§3).
//!
//! **Material only -- no admission judgement, no conflict rejection.** This is deliberately the
//! narrower half of what `trust_index.rs` provides for MAINTAINER keys: that module also has a
//! *policy* container (which key ids are currently adopted), layered over its key-material
//! container. AUTHOR trust has no policy layer yet -- Stage 2 owns TOFU conflict semantics -- so
//! this module mirrors only `trust_index.rs`'s key-material half, not its policy half.
//!
//! **Why this container exists at all, and why it cannot be populated the way MAINTAINER's is.**
//! Ed25519 signatures are not public-key-recoverable: verifying one requires the verifier to already
//! hold the claimed public key, and nothing else in a persisted `Patch` carries it (`Signature`
//! carries a `key_id` *label*, `signature.rs:83`; `PatchPayload` carries no key field at all). MAINTAINER
//! key material is supplied by an explicit adoption act (`trust::add_trusted_maintainer`) that a
//! repository operator performs once, deliberately. **There is no equivalent act for authors** --
//! observing a Patch's signature teaches nothing about the key that produced it, so pinning on first
//! *sight* (as this module's own first draft assumed) has no source to pin from. **AUTHOR key
//! material is therefore recorded at authoring time, by the signer itself**, the only party that
//! ever holds the public key -- see `record_author_key_material`'s callers in `worktree_patch/-
//! node_authoring.rs` and `rollback_draft.rs`.
//!
//! **Consequence, stated rather than discovered later:** every Patch authored before this
//! increment -- and every Patch authored by a signer this repository's own `RepositoryLayout` never
//! observed -- has no recorded key material and can never be verified by any future work. That is
//! not leniency; it is unverifiable in principle, and `verify` must report it as a distinct outcome
//! (DC-53's restaged D3, second row), not silently as sound.
//!
//! **One `key_id` binds to one public key (DC-53 Stage 2, D8).** Stage 1 shipped without conflict
//! rejection -- it appended a second, different key for an existing `key_id` rather than refusing it,
//! deferring TOFU conflict semantics to Stage 2. Stage 2 closes that: [`record_author_key_material`]
//! now refuses a conflicting key outright (`Err`), and `verify` (`verify_author_signature`) treats a
//! `key_id` that already carries more than one distinct recorded key as an authorship-integrity
//! failure, the same as a signature that does not verify -- D3's fourth row.
//!
//! **This state has no way out.** There is no prune, remove, or rewrite for this container (unlike
//! `trust_index.rs`'s maintainer material, it is not among `compact.rs`'s targets), and no `doctor`
//! repair. Once two distinct keys are recorded under one `key_id` -- which Stage 2's own
//! `record_author_key_material` now refuses to create, but a Stage-1-era repository may already carry
//! from before this rule existed -- `verify` fails for every Patch signed under that `key_id`,
//! permanently. This is fail-closed by deliberate choice, not an oversight: D8's ruling is that a
//! `key_id` whose recorded material disagrees with itself is not a state `verify` may paper over.
//! `record_author_key_material`'s rejection is what keeps a healthy repository from ever reaching it
//! going forward; nothing in this module can recover one that already has.
//!
//! **Why this reads as "no key rotation," not a defect (D5).** There is no rotation mechanism --
//! signing a fresh keypair under the same `key_id` you have always used is, from this container's
//! point of view, indistinguishable from an attacker who compromised the `key_id` and is asserting a
//! different key for it. Stage 2 refuses both identically. See
//! `docs/src/reference/trust-threat-model.md`'s rotation caveat.
//!
//! `lookup_author_key_entries` still returns *every* entry ever recorded for a `key_id`, not just the
//! most recent -- that return shape did not change; what changed is that Stage 2 forbids more than one
//! *distinct* public key from ever accumulating there through this module's own write path.

use prikk_crypto::{ED25519_KEY_LEN, verify_ed25519};
use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, Signature, SignatureAlgorithm, SignerRole};

use std::path::Path;

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::push_string_u16;
use crate::foundation::frame_resync::{
    ScanBudget, complete_by_checksum, partial_before_sound_frame_message, require_progress,
    resync_to_next_magic, sound_frame_after_partial, tallied_sha256,
};
use crate::foundation::fsutil::{
    append_file_required, create_new_file_required, len_to_u64, read_file_if_exists,
};
use crate::foundation::layout::RepositoryLayout;
use crate::lock::ActiveLock;

const AUTHOR_KEY_MAGIC: &[u8; 8] = b"PAUTKEY1";
const AUTHOR_KEY_VERSION: u16 = 1;
const AUTHOR_KEY_HEADER_LEN: usize = 8 + 2 + 8 + 32;
/// The longest body a key record can have: a `u16`-length key id, then a 32-byte Ed25519 key.
const MAX_KEY_BODY_LEN: u64 = 2 + 65_535 + 32;

/// One recorded AUTHOR key's material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuthorKeyEntry {
    pub(crate) key_id: String,
    pub(crate) public_key: [u8; ED25519_KEY_LEN],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuthorKeyRecordStatus {
    Evaluated,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuthorKeyRecordOutcome {
    pub(crate) offset: usize,
    pub(crate) status: AuthorKeyRecordStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuthorKeyReplay {
    pub(crate) entries: Vec<AuthorKeyEntry>,
    pub(crate) trailing_partial_bytes: usize,
    /// The byte offset where `trailing_partial_bytes` begins (RFC 163 §2's refusal names it). Only
    /// meaningful when `trailing_partial_bytes != 0`.
    pub(crate) tail_offset: usize,
    pub(crate) record_outcomes: Vec<AuthorKeyRecordOutcome>,
}

impl AuthorKeyReplay {
    #[must_use]
    pub(crate) fn has_item_failure(&self) -> bool {
        self.record_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, AuthorKeyRecordStatus::Failed { .. }))
    }
}

fn encode_author_key_body(entry: &AuthorKeyEntry) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    push_string_u16(&mut body, &entry.key_id)?;
    body.extend_from_slice(&entry.public_key);
    Ok(body)
}

fn decode_author_key_body(body: &[u8]) -> Result<AuthorKeyEntry> {
    let mut cursor = ByteCursor::new(body);
    let key_id = cursor.read_string_u16()?;
    let public_key = cursor.read_array::<ED25519_KEY_LEN>()?;
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in author key entry body".to_string(),
        ));
    }
    Ok(AuthorKeyEntry { key_id, public_key })
}

pub(crate) fn encode_author_key_record(entry: &AuthorKeyEntry) -> Result<Vec<u8>> {
    let body = encode_author_key_body(entry)?;
    let body_len = len_to_u64(body.len())?;
    let checksum = author_key_checksum(body_len, &body);
    let mut out = Vec::with_capacity(AUTHOR_KEY_HEADER_LEN + body.len());
    out.extend_from_slice(AUTHOR_KEY_MAGIC);
    crate::foundation::file_codec::push_u16(&mut out, AUTHOR_KEY_VERSION);
    out.extend_from_slice(&body_len.to_be_bytes());
    out.extend_from_slice(&checksum);
    out.extend_from_slice(&body);
    Ok(out)
}

fn author_key_checksum(body_len: u64, body: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::new();
    preimage.extend_from_slice(AUTHOR_KEY_MAGIC);
    preimage.extend_from_slice(&AUTHOR_KEY_VERSION.to_be_bytes());
    preimage.extend_from_slice(&body_len.to_be_bytes());
    preimage.extend_from_slice(body);
    tallied_sha256(&preimage)
}

enum AuthorKeyFrameAttempt {
    Record {
        entry: AuthorKeyEntry,
        next_offset: usize,
    },
    TrailingPartial {
        remaining: usize,
    },
    Invalid {
        message: String,
        /// RFC 160 F3 and RFC 164 §9: a claim this format's own records can never make (a body
        /// longer than any author-key record can hold), or a complete record (full header, full
        /// claimed body) whose checksum or envelope fails, is never the harmless remnant of an
        /// interrupted append -- excluded from Rule A's "damage only if a sound record follows"
        /// check and stays a failed item unconditionally.
        never_a_tail: bool,
    },
}

fn parse_author_key_frame_at(
    bytes: &[u8],
    offset: usize,
    budget: &mut ScanBudget,
) -> AuthorKeyFrameAttempt {
    let remaining = bytes.len().saturating_sub(offset);
    if remaining < AUTHOR_KEY_HEADER_LEN {
        return AuthorKeyFrameAttempt::TrailingPartial { remaining };
    }
    let header_end = offset + AUTHOR_KEY_HEADER_LEN;
    let Some(header) = bytes.get(offset..header_end) else {
        return AuthorKeyFrameAttempt::TrailingPartial { remaining };
    };
    let mut cursor = ByteCursor::new(header);
    let (magic, version, body_len, checksum) = match (|| -> Result<_> {
        let magic = cursor.read_array::<8>()?;
        let version = cursor.read_u16()?;
        let body_len = cursor.read_u64()?;
        let checksum = cursor.read_array::<32>()?;
        Ok((magic, version, body_len, checksum))
    })() {
        Ok(values) => values,
        Err(err) => {
            return AuthorKeyFrameAttempt::Invalid {
                message: err.to_string(),
                never_a_tail: false,
            };
        }
    };
    if &magic != AUTHOR_KEY_MAGIC {
        // RFC 164 §9.2: a corrupted magic byte alone does not rule out a complete, fully written
        // record -- the checksum decides, computed with this format's own real magic and version.
        if complete_by_checksum(
            bytes,
            offset,
            AUTHOR_KEY_HEADER_LEN,
            budget,
            author_key_checksum,
        )
        .is_some()
        {
            return AuthorKeyFrameAttempt::Invalid {
                message:
                    "invalid author key record magic, but a complete record's own checksum verifies"
                        .to_string(),
                never_a_tail: true,
            };
        }
        return AuthorKeyFrameAttempt::Invalid {
            message: "invalid author key record magic".to_string(),
            never_a_tail: false,
        };
    }
    if version != AUTHOR_KEY_VERSION {
        // RFC 164 §9.2: same reasoning as the magic check above.
        if complete_by_checksum(
            bytes,
            offset,
            AUTHOR_KEY_HEADER_LEN,
            budget,
            author_key_checksum,
        )
        .is_some()
        {
            return AuthorKeyFrameAttempt::Invalid {
                message: format!(
                    "unsupported author key record version {version}, but a complete record's own checksum verifies"
                ),
                never_a_tail: true,
            };
        }
        return AuthorKeyFrameAttempt::Invalid {
            message: format!("unsupported author key record version {version}"),
            never_a_tail: false,
        };
    }
    // RFC 160 F3: a header that claims a body **longer than any record of this format can hold** (a `u16`-prefixed key id and a 32-byte
    // key) is not a prefix of one: malformed, whatever follows, never a "torn tail".
    if body_len > MAX_KEY_BODY_LEN {
        return AuthorKeyFrameAttempt::Invalid {
            message: format!(
                "author key record at byte offset {offset} claims a body of {body_len} bytes, more than the {MAX_KEY_BODY_LEN} a record of this format can hold"
            ),
            never_a_tail: true,
        };
    }
    let Ok(body_len_usize) = usize::try_from(body_len) else {
        return AuthorKeyFrameAttempt::Invalid {
            message: "author key body length does not fit usize".to_string(),
            never_a_tail: true,
        };
    };
    let Some(body_end) = header_end.checked_add(body_len_usize) else {
        return AuthorKeyFrameAttempt::Invalid {
            message: "author key body end overflow".to_string(),
            never_a_tail: true,
        };
    };
    let Some(body) = bytes.get(header_end..body_end) else {
        // RFC 164 §9.2: a corrupted length field can claim a body past the end of the file -- before
        // conceding this is a torn tail, check whether the checksum verifies against the length to the
        // end of the file instead.
        if complete_by_checksum(
            bytes,
            offset,
            AUTHOR_KEY_HEADER_LEN,
            budget,
            author_key_checksum,
        )
        .is_some()
        {
            return AuthorKeyFrameAttempt::Invalid {
                message: "author key record length claims more bytes than remain, but a complete \
                          record's own checksum verifies against the length to the end of the file"
                    .to_string(),
                never_a_tail: true,
            };
        }
        return AuthorKeyFrameAttempt::TrailingPartial { remaining };
    };
    budget.charge((body.len() + AUTHOR_KEY_HEADER_LEN) as u64);
    let expected = author_key_checksum(body_len, body);
    if expected != checksum {
        // RFC 164 §9: a complete record (full header, full claimed body) whose checksum fails was
        // fully written -- corruption, not a crash mid-write.
        return AuthorKeyFrameAttempt::Invalid {
            message: format!("author key checksum mismatch at byte offset {offset}"),
            never_a_tail: true,
        };
    }
    match decode_author_key_body(body) {
        Ok(entry) => AuthorKeyFrameAttempt::Record {
            entry,
            next_offset: body_end,
        },
        Err(err) => AuthorKeyFrameAttempt::Invalid {
            message: err.to_string(),
            never_a_tail: true,
        },
    }
}

/// Isolate-and-continue reading, matching every other container's decode loop in this codebase
/// (`trust_index.rs::decode_trust_key_records` is the closest precedent).
pub(crate) fn decode_author_key_records(bytes: &[u8]) -> Result<AuthorKeyReplay> {
    let mut entries = Vec::new();
    let mut record_outcomes = Vec::new();
    let mut offset = 0_usize;
    let mut budget = ScanBudget::for_input(bytes.len());
    loop {
        match parse_author_key_frame_at(bytes, offset, &mut budget) {
            AuthorKeyFrameAttempt::Record { entry, next_offset } => {
                record_outcomes.push(AuthorKeyRecordOutcome {
                    offset,
                    status: AuthorKeyRecordStatus::Evaluated,
                });
                entries.push(entry);
                offset = require_progress("author key", offset, next_offset)?;
            }
            AuthorKeyFrameAttempt::TrailingPartial { remaining } => {
                // RFC 160 F3: a torn tail is a prefix of ONE frame. If a sound frame starts in the remainder, this is damage.
                let sound_after =
                    sound_frame_after_partial(bytes, offset, AUTHOR_KEY_MAGIC.as_slice(), |c| {
                        matches!(
                            parse_author_key_frame_at(
                                bytes,
                                c,
                                &mut ScanBudget::for_input(bytes.len())
                            ),
                            AuthorKeyFrameAttempt::Record { .. }
                        )
                    });
                let Some(next) = sound_after else {
                    return Ok(AuthorKeyReplay {
                        entries,
                        trailing_partial_bytes: remaining,
                        tail_offset: offset,
                        record_outcomes,
                    });
                };
                let message = partial_before_sound_frame_message(offset, next);
                record_outcomes.push(AuthorKeyRecordOutcome {
                    offset,
                    status: AuthorKeyRecordStatus::Failed { message },
                });
                offset = require_progress("author key", offset, next)?;
            }
            AuthorKeyFrameAttempt::Invalid {
                message,
                never_a_tail,
            } => {
                // RFC 164 Rule A: an invalid frame is damage only if a sound frame follows it
                // somewhere in the rest of the buffer -- otherwise this frame and everything after
                // it is a tail, whatever its shape (zeros, random bytes), the same rule RFC 162
                // rule 3 already gives the WAL and the pointer index. Except a claim this format's
                // own records can never make (`never_a_tail`), which stays damage unconditionally.
                let sound_after = (!never_a_tail)
                    .then(|| {
                        sound_frame_after_partial(bytes, offset, AUTHOR_KEY_MAGIC.as_slice(), |c| {
                            matches!(
                                parse_author_key_frame_at(
                                    bytes,
                                    c,
                                    &mut ScanBudget::for_input(bytes.len())
                                ),
                                AuthorKeyFrameAttempt::Record { .. }
                            )
                        })
                    })
                    .flatten();
                if sound_after.is_none() && !never_a_tail {
                    return Ok(AuthorKeyReplay {
                        entries,
                        trailing_partial_bytes: bytes.len().saturating_sub(offset),
                        tail_offset: offset,
                        record_outcomes,
                    });
                }
                record_outcomes.push(AuthorKeyRecordOutcome {
                    offset,
                    status: AuthorKeyRecordStatus::Failed { message },
                });
                let resumed = match sound_after {
                    Some(next) => Some(next),
                    None => resync_to_next_magic(bytes, offset + 1, AUTHOR_KEY_MAGIC.as_slice()),
                };
                match resumed {
                    Some(next) => offset = require_progress("author key", offset, next)?,
                    None => {
                        return Ok(AuthorKeyReplay {
                            entries,
                            trailing_partial_bytes: 0,
                            tail_offset: bytes.len(),
                            record_outcomes,
                        });
                    }
                }
            }
        }
    }
}

pub(crate) fn replay_author_keys(layout: &RepositoryLayout) -> Result<AuthorKeyReplay> {
    let relative = layout.repository_relative(&layout.author_key_container_path())?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        // A repository initialized before this container existed has no such file; that reads
        // identically to an empty one (no key material recorded for anything) -- exactly the
        // "unverifiable, not failed" outcome D3's second row describes, not a structural defect.
        return Ok(AuthorKeyReplay {
            entries: Vec::new(),
            trailing_partial_bytes: 0,
            tail_offset: 0,
            record_outcomes: Vec::new(),
        });
    };
    decode_author_key_records(&bytes)
}

/// Every entry ever recorded for `key_id`, oldest first -- deliberately not just the most recent
/// one; see the module doc's "no conflict rejection" note. Refuses if the container has any damaged
/// entry, matching `trust_index::lookup_trust_key_entry`'s fail-closed reasoning. A reader: never
/// refuses on the container's own trailing-partial tail (unlike the write path, below) -- used by
/// `verify_author_signature` and other pure reads, not only by the write path.
pub(crate) fn lookup_author_key_entries(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<Vec<AuthorKeyEntry>> {
    Ok(lookup_author_key_entries_with_tail(layout, key_id)?.0)
}

/// Like [`lookup_author_key_entries`], but also returns the container's own tail status from the same
/// replay -- RFC 163's write-side guard (`check_author_key_conflict`, below) is built on this call so
/// it never pays for a second whole read just to learn what this one already decoded.
fn lookup_author_key_entries_with_tail(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<(Vec<AuthorKeyEntry>, usize, usize)> {
    let replay = replay_author_keys_checked(layout)?;
    let entries = replay
        .entries
        .into_iter()
        .filter(|entry| entry.key_id == key_id)
        .collect();
    Ok((entries, replay.trailing_partial_bytes, replay.tail_offset))
}

/// **The one reader of the recorded author keys** ([`replay_author_keys`], and the refusal for a container with a damaged entry): `lookup_author_key_entries` and the
/// listing `trust author list` read through it, so what a patch's author block says about the store and what the listing says cannot differ (0.70.0 Series 1a, K1).
/// A trailing partial tail is not refused here: the entries before it are whole.
fn replay_author_keys_checked(layout: &RepositoryLayout) -> Result<AuthorKeyReplay> {
    let replay = replay_author_keys(layout)?;
    if replay.has_item_failure() {
        // Q1b item 4: `doctor`'s own generic `PRIKK-DOCTOR-APPENDED-FILE-INTERIOR-DAMAGE` names no
        // specific action for this file; this container is TOFU history too, never compacted, so
        // no repair exists -- P3d's wording, not "run doctor before reading."
        return Err(PrikkError::Integrity(
            "author key container has a damaged entry; no repair exists -- preserve the \
             repository; the way out is a copy of this repository's own `.prikk/` directory \
             from a backup taken before the damage"
                .to_string(),
        ));
    }
    Ok(replay)
}

/// Whether `key_id`/`public_key` is already on file, or would be a fresh append -- the read half of
/// the conflict rule, returned so a caller can tell the two apart without re-deriving the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthorKeyCheck {
    AlreadyRecorded,
    New,
}

/// Checks `key_id`/`public_key` against this repository's existing author-key material **without
/// recording anything**. This is the single definition of what counts as a conflict (DC-53 Stage 2,
/// D8: one `key_id` binds to one public key) -- `record_author_key_material` below is a thin
/// check-then-append wrapper around it, and `bundle.rs`'s `import_bundle` calls it directly to
/// validate an entire transported key set before recording any entry of it, so a caller that must
/// validate many entries up front does not hand-write a second notion of conflict (DC-53 Stage 2
/// follow-up, `multi-key-import-partial-write-v1.md`).
/// What this repository has recorded for one author `key_id`, against one public key.
///
/// RFC 150 §2: the three-valued answer `prikk key status` reports, and the **same computation**
/// `check_author_key_conflict` below turns into its refusal — so a front-end asking "will this key
/// be accepted here?" and `commit` answering it cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorKeyBinding {
    /// No entry for this id: any seed is accepted and becomes the recording.
    Unrecorded,
    /// An entry for this id exists and matches this public key.
    Matches,
    /// An entry exists under this id with different key material. `commit` refuses.
    Mismatch,
}

/// Ask what [`AuthorKeyBinding`] holds for `key_id` and `public_key`, reading and never refusing.
pub fn author_key_binding(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
) -> Result<AuthorKeyBinding> {
    let existing = lookup_author_key_entries(layout, key_id)?;
    if existing.iter().any(|entry| entry.public_key == public_key) {
        return Ok(AuthorKeyBinding::Matches);
    }
    if existing.is_empty() {
        return Ok(AuthorKeyBinding::Unrecorded);
    }
    Ok(AuthorKeyBinding::Mismatch)
}

/// The key id every installation made before 0.45.0 signs AUTHOR patches under when nothing else names
/// one: two such installations collide on it, and a refusal about it says so rather than "rotation".
const LEGACY_AUTHOR_KEY_ID: &str = "author";

pub(crate) fn check_author_key_conflict(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
) -> Result<AuthorKeyCheck> {
    check_author_key_conflict_judged(layout, key_id, public_key)?
}

/// [`check_author_key_conflict`] with its two kinds of failure kept apart (0.71.0, review 3): the **outer** `Err` is a failure to read this repository's own author keys (a damaged
/// container, an unclean tail, an I/O error) and says nothing about the key asked about; the **inner** `Err` is the verdict, *this key id already has another key*. An import that gives
/// the verdict an id (`author-key-conflict`) gives it to the inner error only.
pub(crate) fn check_author_key_conflict_judged(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
) -> Result<Result<AuthorKeyCheck>> {
    // RFC 150 §2: the three-valued answer is computed once, in `author_key_binding` above, and this
    // function is the half that turns `Mismatch` into the refusal. `key status` reads the same
    // query, so the two cannot drift -- `author_binding_and_commit_agree` perturbs it to prove so.
    match author_key_binding(layout, key_id, public_key)? {
        AuthorKeyBinding::Matches => return Ok(Ok(AuthorKeyCheck::AlreadyRecorded)),
        AuthorKeyBinding::Unrecorded => {
            // RFC 163 §2, Addendum 1 item 2: the write-side tail guard belongs exactly here -- the one
            // outcome that is about to append (`record_author_key_material`'s own `None` arm). A key
            // this repository has already recorded (`Matches`, above) or a conflicting one this refuses
            // regardless (`Mismatch`, below) appends nothing, so neither needs it -- checked from
            // source across every caller of this function (`bundle` import's validation loop,
            // `patch_exchange::accept`, `record_author_key_material` itself), each on a write path.
            let (_, trailing_partial_bytes, tail_offset) =
                lookup_author_key_entries_with_tail(layout, key_id)?;
            crate::foundation::tail_guard::require_no_unclean_tail(
                "the author key container",
                trailing_partial_bytes,
                tail_offset,
                "run `prikk doctor --repair-tails`, then retry",
            )?;
            return Ok(Ok(AuthorKeyCheck::New));
        }
        AuthorKeyBinding::Mismatch => {}
    }
    let existing = lookup_author_key_entries(layout, key_id)?;
    if let Some(conflicting) = existing.first() {
        if key_id == LEGACY_AUTHOR_KEY_ID {
            return Ok(Err(PrikkError::Integrity(format!(
                "author key_id {key_id} already has a different recorded public key ({}): both \
                 installations use the legacy default key id `{LEGACY_AUTHOR_KEY_ID}`, and one \
                 key_id binds to one public key. History already signed under \
                 `{LEGACY_AUTHOR_KEY_ID}` by the other key cannot enter this repository. Sign under \
                 a distinct id instead -- a key made by `{}` has one \
                 (point PRIKK_AUTHOR_SEED_FILE at it), or set PRIKK_AUTHOR_KEY_ID -- and new history signed that way commits and imports",
                prikk_hash::to_hex(&conflicting.public_key),
                crate::new_key_route::new_key_command(crate::new_key_route::NewKeyRole::Author)
            ))));
        }
        return Ok(Err(PrikkError::Integrity(format!(
            "author key_id {key_id} already has a different recorded public key ({}); one key_id \
             binds to one public key -- this looks like a key-rotation attempt, which is not \
             supported and is indistinguishable from impersonation",
            prikk_hash::to_hex(&conflicting.public_key)
        ))));
    }
    Ok(Ok(AuthorKeyCheck::New))
}

/// Record `key_id`'s public key at authoring time. Idempotent if this exact `(key_id, public_key)`
/// pair was already recorded (an author signing many patches over time must not grow the container
/// once per patch). **Refuses (DC-53 Stage 2, D8) if a *different* public key is already on file for
/// `key_id`** -- one `key_id` binds to one public key; see the module doc for why this state, once
/// created, has no way out, and why this is what a key-rotation attempt looks like from the inside.
///
/// **Takes `&ActiveLock` structurally, not as a documented precondition** (DC-53 Stage 2 Step 2
/// review, superseding Step 1's own "callers must hold `ActiveLock`" comment): the read-then-append
/// below is a check-then-act, and the resulting conflict state is unrecoverable, so a barrier test
/// proving today's three callers happen to hold the lock would prove nothing about a fourth caller
/// added tomorrow without one. Requiring the guard in the signature makes the hazard impossible to
/// construct rather than something to police by review -- the lock parameter is otherwise unused by
/// this function's own body; its only job is to exist. `worktree_patch/node_authoring.rs`,
/// `rollback_draft.rs`, and `bundle.rs`'s `import_bundle` all pass their own held `ActiveLock`.
pub(crate) fn record_author_key_material(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
    _active_lock: &ActiveLock,
) -> Result<()> {
    if check_author_key_conflict(layout, key_id, public_key)? == AuthorKeyCheck::AlreadyRecorded {
        return Ok(());
    }
    let record = encode_author_key_record(&AuthorKeyEntry {
        key_id: key_id.to_string(),
        public_key,
    })?;
    let relative = layout.repository_relative(&layout.author_key_container_path())?;
    ensure_author_key_container_exists(layout, &relative)?;
    append_file_required(layout.repository_mutation_root(), &relative, &record)
}

/// A repository initialized before this container existed has no such file. `append_file_required`
/// -- unlike the read path -- requires the target to already exist, so a repository this old fails to
/// author until its container is created. Create it lazily, on first write, so `layout.rs`'s "no
/// format bump, no migration step" claim holds for writes as well as reads. Crash-safe by inspection:
/// a crash between the create and the append below leaves an empty container, which reads identically
/// to a repository that has never authored anything yet. Tolerates a losing race against a concurrent
/// creator (`AlreadyExists`) -- the desired end state, the container existing, holds either way; the
/// callers that reach this do not hold a lock scoped to this specific container.
fn ensure_author_key_container_exists(layout: &RepositoryLayout, relative: &Path) -> Result<()> {
    if read_file_if_exists(layout.repository_mutation_root(), relative)?.is_some() {
        return Ok(());
    }
    match create_new_file_required(layout.repository_mutation_root(), relative, &[]) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Plant a second, distinct public key for an already-recorded `key_id`, bypassing
/// `record_author_key_material`'s own rejection -- for tests only, to construct the state DC-53
/// Stage 2's own rule is meant to make unreachable through normal operation (a legacy Stage-1-era
/// repository, or a race this repository's own write path no longer permits). Production code has no
/// equivalent: creating this state is exactly what Stage 2 exists to prevent.
#[cfg(test)]
pub(crate) fn force_conflicting_author_key_entry_for_test(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
) -> Result<()> {
    let record = encode_author_key_record(&AuthorKeyEntry {
        key_id: key_id.to_string(),
        public_key,
    })?;
    let relative = layout.repository_relative(&layout.author_key_container_path())?;
    ensure_author_key_container_exists(layout, &relative)?;
    append_file_required(layout.repository_mutation_root(), &relative, &record)
}

/// Check `envelope`'s AUTHOR signature (DC-53 Stage 1, D3's first three rows; Stage 2, D3's fourth).
/// Returns `Ok(None)` if the envelope carries no AUTHOR-role signature at all -- out of this
/// increment's scope; a Patch with no AUTHOR signature is a pre-existing structural gap this
/// increment does not newly police, not something Stage 1 introduces a defect for. Returns
/// `Ok(Some((key_id, sound)))` otherwise, `sound` distinguishing D3's first row (verifies against
/// recorded material, `true`) from its second (no material recorded for this `key_id`, `false` --
/// **not** a failure). Returns `Err` for D3's third row (material *is* recorded and the signature
/// does not verify against any of it) and for its fourth (DC-53 Stage 2, D8: more than one *distinct*
/// public key is recorded for this `key_id` -- checked, and failed, before any signature-verification
/// attempt, since D8's rule is an invariant on the recorded material itself, not a claim about
/// whether this particular signature happens to verify against one of the conflicting keys) --
/// propagated so the caller's item-containment reports this Patch as failed, matching
/// forgery/corruption rather than the softer "issue" shape MAINTAINER admission failures use.
pub(crate) fn verify_author_signature(
    layout: &RepositoryLayout,
    envelope: &ObjectEnvelope,
) -> Result<Option<(String, bool)>> {
    Ok(
        verify_author_signatures_with(envelope, |key_id| {
            lookup_author_key_entries(layout, key_id)
        })?
        .map(|(key_id, sound, _public_key)| (key_id, sound)),
    )
}

/// **Every** AUTHOR signature on `envelope`, each checked against the material `material_for`
/// returns for that signature's own key id (RFC 156 Stage 1). An envelope may carry several AUTHOR
/// signatures; checking only the first let a second, invalid one pass unseen.
///
/// Any signature that fails — not Ed25519, conflicting recorded material, or not verifying against
/// recorded material — fails the whole envelope (`Err`), exactly as a single failing signature always
/// has. Otherwise the answer keeps its one-signer shape until attribution reports every signer (RFC 156
/// Stage 4): `(key id, true)` when **every** AUTHOR signature is sound, naming the first in canonical
/// order; `(key id, false)` naming the first signature with no recorded material, when any has none.
/// `None` when there is no AUTHOR signature at all. The third value is **the one public key recorded for
/// that id** (0.70.0 K1), `None` for no recorded key.
///
/// `material_for` is the one parameter the two callers differ in: `verify` passes this repository's
/// recorded entries; the exchange accept path passes those plus the artifact's transported entries.
pub(crate) fn verify_author_signatures_with(
    envelope: &ObjectEnvelope,
    material_for: impl FnMut(&str) -> Result<Vec<AuthorKeyEntry>>,
) -> Result<Option<(String, bool, Option<String>)>> {
    Ok(
        match judge_author_signatures_with(envelope, material_for)? {
            None => None,
            Some(judgement) => match judgement.verdict {
                AuthorVerdict::Sound => Some((
                    judgement.key_id,
                    true,
                    single_recorded_key(&judgement.entries),
                )),
                AuthorVerdict::Unverifiable => Some((
                    judgement.key_id,
                    false,
                    single_recorded_key(&judgement.entries),
                )),
                AuthorVerdict::Failed(error) => return Err(error),
            },
        },
    )
}

/// What one AUTHOR signature of an envelope came to.
pub(crate) enum AuthorVerdict {
    /// Verifies against the material recorded for its id.
    Sound,
    /// Nothing is recorded for its id (not a failure).
    Unverifiable,
    /// Does not verify, or the id is bound to two keys: the error `verify` reports.
    Failed(PrikkError),
}

/// The signature an envelope's AUTHOR verdict is about, **named by the signature itself**, and the entries recorded for its id.
pub(crate) struct AuthorJudgement {
    /// The key id of the signature the verdict is about: for `Failed`, the signature that failed, not the first one.
    pub(crate) key_id: String,
    pub(crate) verdict: AuthorVerdict,
    /// What `material_for` returned for `key_id`.
    pub(crate) entries: Vec<AuthorKeyEntry>,
}

/// [`verify_author_signatures_with`]'s one rule, with the verdict kept as a value so a caller that reports a failure can name the signature that failed (0.70.0 K1:
/// `patch_author` named the first AUTHOR signature whatever failed). `Err` only where `material_for` cannot answer.
pub(crate) fn judge_author_signatures_with(
    envelope: &ObjectEnvelope,
    mut material_for: impl FnMut(&str) -> Result<Vec<AuthorKeyEntry>>,
) -> Result<Option<AuthorJudgement>> {
    let mut first_sound: Option<(String, Vec<AuthorKeyEntry>)> = None;
    let mut first_unverifiable: Option<(String, Vec<AuthorKeyEntry>)> = None;
    for signature in envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Author)
    {
        let entries = material_for(&signature.key_id)?;
        match verify_one_author_signature(envelope, signature, &entries) {
            Ok((key_id, sound)) => {
                let slot = if sound {
                    &mut first_sound
                } else {
                    &mut first_unverifiable
                };
                if slot.is_none() {
                    *slot = Some((key_id, entries));
                }
            }
            Err(error) => {
                return Ok(Some(AuthorJudgement {
                    key_id: signature.key_id.clone(),
                    verdict: AuthorVerdict::Failed(error),
                    entries,
                }));
            }
        }
    }
    Ok(match (first_unverifiable, first_sound) {
        (Some((key_id, entries)), _) => Some(AuthorJudgement {
            key_id,
            verdict: AuthorVerdict::Unverifiable,
            entries,
        }),
        (None, Some((key_id, entries))) => Some(AuthorJudgement {
            key_id,
            verdict: AuthorVerdict::Sound,
            entries,
        }),
        (None, None) => None,
    })
}

/// The one public key (64 hex digits) `entries` hold, or `None` for none or for two different ones. The same pair recorded twice is one key.
fn single_recorded_key(entries: &[AuthorKeyEntry]) -> Option<String> {
    let first = entries.first()?;
    entries
        .iter()
        .all(|entry| entry.public_key == first.public_key)
        .then(|| prikk_hash::to_hex(&first.public_key))
}

/// One AUTHOR signature against the entries recorded for its key id. `candidate_entries` must already
/// be scoped to `signature.key_id`. Returns `(key id, sound)`: `false` when no material is recorded
/// (D3's second row, **not** a failure); `Err` for D3's third row (material recorded, signature does not
/// verify) and fourth (DC-53 Stage 2, D8: more than one distinct key recorded for the id).
pub(crate) fn verify_one_author_signature(
    envelope: &ObjectEnvelope,
    signature: &Signature,
    candidate_entries: &[AuthorKeyEntry],
) -> Result<(String, bool)> {
    if signature.algorithm != SignatureAlgorithm::Ed25519 {
        return Err(PrikkError::InvalidSignature(
            "AUTHOR signature is not Ed25519".to_string(),
        ));
    }
    if candidate_entries.is_empty() {
        return Ok((signature.key_id.clone(), false));
    }
    // DC-53 Stage 2, D8, D3's fourth row: one key_id binds to one public key. A key_id whose
    // recorded material already disagrees with itself is structurally unsound regardless of whether
    // this particular signature would verify against one of the conflicting entries -- checked, and
    // failed, before attempting verification at all (ratified explicitly in the Stage 2 Step 1
    // review: this is the correct order, not inferred).
    let first_public_key = candidate_entries.first().map(|entry| entry.public_key);
    if candidate_entries
        .iter()
        .any(|entry| Some(entry.public_key) != first_public_key)
    {
        return Err(PrikkError::Integrity(format!(
            "author key_id {} has more than one distinct recorded public key -- authorship \
             integrity for this key_id cannot be established{}",
            signature.key_id,
            if signature.key_id == LEGACY_AUTHOR_KEY_ID {
                format!(
                    " (`{LEGACY_AUTHOR_KEY_ID}` is the legacy default key id every installation \
                     made before 0.45.0 shares; sign under a distinct id -- a key made by `{}`, \
                     or PRIKK_AUTHOR_KEY_ID)",
                    crate::new_key_route::new_key_command(crate::new_key_route::NewKeyRole::Author)
                )
            } else {
                String::new()
            }
        )));
    }
    let preimage = Signature::signed_bytes(
        SignatureAlgorithm::Ed25519,
        envelope.object_type,
        envelope.object_id(),
        SignerRole::Author,
        &signature.key_id,
    )?;
    let verifies = candidate_entries.iter().any(|entry| {
        verify_ed25519(&entry.public_key, &preimage, &signature.signature_bytes).is_ok()
    });
    if !verifies {
        return Err(PrikkError::InvalidSignature(format!(
            "{} {} AUTHOR signature does not verify against recorded key material for {}",
            envelope.object_type,
            envelope.object_id(),
            signature.key_id
        )));
    }
    Ok((signature.key_id.clone(), true))
}

/// **The author key a patch names, and what this repository can say about it** (0.60.0 J-3d; RFC 172 §2 item 5; 0.70.0 K1 adds the public key): `show`, `status
/// --format json` and `sync pending` print it, so a reviewer of a delivery sees whose key signed each patch, and, since K1, **the key itself**, to compare with `prikk key
/// public --role author` on the author's machine. The mechanism is `verify_author_signature`'s, unchanged: `sound` when key material recorded for the key id verifies the
/// signature, `unverifiable` when none was ever recorded (**not a failure**, and **not a verified author**: the id is the one the signature names), `invalid` when material is
/// recorded and the signature does not verify, or one key id binds to two keys, and **`unreadable`** when the recorded keys cannot be read at all (the signature was never
/// checked, so it is not `invalid`). `None` when the patch carries no AUTHOR signature. With several AUTHOR signatures the answer is the mechanism's one-signer shape (the
/// first with no recorded material, else the first), **and on a failure the signature that failed**, not the first.
///
/// # Errors
/// Returns an error only when the recorded key material cannot be read for a reason other than a damaged entry.
pub fn patch_author(
    layout: &RepositoryLayout,
    envelope: &ObjectEnvelope,
) -> Result<Option<PatchAuthor>> {
    let judge = super::author_retirement::RetirementJudge::open(layout)?;
    patch_author_judged(
        layout,
        envelope,
        &judge,
        super::author_retirement::Standing::MayBeNamedByABlock,
    )
}

/// [`patch_author`] with the retirement already read (`judge`) and what the caller knows of where the patch stands (`standing`): **a patch no held block names needs no walk** to read
/// `retired` (0.72.0).
pub(crate) fn patch_author_judged(
    layout: &RepositoryLayout,
    envelope: &ObjectEnvelope,
    judge: &super::author_retirement::RetirementJudge<'_>,
    standing: super::author_retirement::Standing,
) -> Result<Option<PatchAuthor>> {
    patch_author_judged_with(envelope, judge, standing, |key_id| {
        lookup_author_key_entries(layout, key_id)
    })
}

/// [`patch_author_judged`] with the keys of an id looked up by the caller: **a delivery's own AUTHOR keys count beside the recorded ones** (0.73.0: `bundle preview --adopt` judges what the import
/// would bring before it brings it).
pub(crate) fn patch_author_judged_with(
    envelope: &ObjectEnvelope,
    judge: &super::author_retirement::RetirementJudge<'_>,
    standing: super::author_retirement::Standing,
    lookup: impl FnMut(&str) -> Result<Vec<AuthorKeyEntry>>,
) -> Result<Option<PatchAuthor>> {
    match judge_author_signatures_with(envelope, lookup) {
        Ok(None) => Ok(None),
        Ok(Some(judgement)) => {
            let recorded_key = single_recorded_key(&judgement.entries);
            let outcome = match judgement.verdict {
                // 0.72.0: `retired` replaces `sound` and nothing else (`invalid` and `unverifiable` stay what they are). **The key is what is retired**: the id it names or the key it
                // verifies against.
                AuthorVerdict::Sound
                    if judge.reads_retired(
                        &judgement.key_id,
                        recorded_key.as_deref(),
                        envelope.object_id(),
                        standing,
                    )? =>
                {
                    PatchAuthorOutcome::Retired
                }
                AuthorVerdict::Sound => PatchAuthorOutcome::Sound,
                AuthorVerdict::Unverifiable => PatchAuthorOutcome::Unverifiable,
                // A signature that does not verify, or a key id bound to two keys: the patch still names its author's key id.
                AuthorVerdict::Failed(
                    PrikkError::InvalidSignature(_) | PrikkError::Integrity(_),
                ) => PatchAuthorOutcome::Invalid,
                AuthorVerdict::Failed(other) => return Err(other),
            };
            Ok(Some(PatchAuthor {
                key_id: judgement.key_id,
                outcome,
                public_key: recorded_key,
            }))
        }
        // The recorded keys cannot be read (a damaged entry): the signature was never checked, so it is not `invalid`; the patch still names its key id.
        Err(PrikkError::Integrity(_)) => Ok(envelope
            .signatures
            .iter()
            .find(|signature| signature.signer_role == SignerRole::Author)
            .map(|signature| PatchAuthor {
                key_id: signature.key_id.clone(),
                outcome: PatchAuthorOutcome::Unreadable,
                public_key: None,
            })),
        Err(other) => Err(other),
    }
}

/// The author key id a patch names, its outcome ([`patch_author`]), and the one public key recorded for the id.
///
/// | `outcome` | `public_key` | meaning |
/// |---|---|---|
/// | `sound` | the key | verified against the key recorded for the id |
/// | `retired` | the key | verified, and the id was retired here (a patch that was not on a local branch then) |
/// | `unverifiable` | `None` | nothing recorded for the id |
/// | `invalid` | the key | one key recorded, and the signature does not verify against it |
/// | `invalid` | `None` | two different keys recorded for the id |
/// | `unreadable` | `None` | the recorded keys cannot be read |
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PatchAuthor {
    /// The AUTHOR key id the patch's signature names: **the id it names, not a verified author** unless `outcome` is `sound`.
    pub key_id: String,
    /// `sound`, `retired`, `unverifiable`, `invalid` or `unreadable` ([`patch_author`]).
    pub outcome: PatchAuthorOutcome,
    /// The public key recorded for `key_id`, as 64 hex digits; `None` where the table above says so.
    pub public_key: Option<String>,
}

/// What this repository can say about the author key a patch names. **Its own type, not `ChainSignatureOutcomeKind`**: that one is shared with claim, chain and tag
/// outcomes, and none of those can be `unreadable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PatchAuthorOutcome {
    /// Verifies against the key recorded for the id.
    Sound,
    /// No key is recorded for the id.
    Unverifiable,
    /// A key is recorded and the signature does not verify against it, or two different keys are recorded for the id.
    Invalid,
    /// The recorded keys cannot be read; the signature was not checked.
    Unreadable,
    /// **The signature verifies, and the key was retired here (0.72.0, repository format 12) and the patch was not on a local branch then**: shown, and refusing nothing. The maintainer who
    /// seals it decides, as for every patch.
    Retired,
}

impl PatchAuthorOutcome {
    /// The word `show`, `status` and `sync pending` print.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Unverifiable => "unverifiable",
            Self::Invalid => "invalid",
            Self::Unreadable => "unreadable",
            Self::Retired => "retired",
        }
    }
}

/// One recorded author key id with **every** public key recorded for it (`prikk trust author list`): one entry per id, the keys sorted and each listed once. Two keys
/// only in the legacy state the module doc describes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordedAuthorKeys {
    /// The AUTHOR key id.
    pub key_id: String,
    /// The public keys recorded for the id, 64 hex digits each, sorted; never empty.
    pub public_keys: Vec<String>,
}

/// Every author key id this repository has recorded with its public key(s), ordered by key id (`prikk trust author list`). **Reads through the one reader** every
/// author block does (`replay_author_keys_checked`): a container with a damaged entry is refused with its own sentence, and a trailing partial tail is not (the
/// entries before it are whole). Writes nothing.
///
/// # Errors
/// As `lookup_author_key_entries`: the container cannot be read, or has a damaged entry.
pub fn recorded_author_keys(layout: &RepositoryLayout) -> Result<Vec<RecordedAuthorKeys>> {
    let replay = replay_author_keys_checked(layout)?;
    let mut by_id: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for entry in replay.entries {
        by_id
            .entry(entry.key_id)
            .or_default()
            .insert(prikk_hash::to_hex(&entry.public_key));
    }
    Ok(by_id
        .into_iter()
        .map(|(key_id, keys)| RecordedAuthorKeys {
            key_id,
            public_keys: keys.into_iter().collect(),
        })
        .collect())
}

#[cfg(test)]
mod tests;
