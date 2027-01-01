//! The way out of a finding, in one place (0.57.0 step 1e).
//!
//! **A reader never reads cleaner than the check it reports on, and every finding names a way out that is
//! true.** `prikk doctor` reports a finding as an issue with a recommendation; `prikk verify` prints the
//! same sentence under the same finding. Both read it from [`WayOut::sentence`], so the two can never say
//! different things about one finding, and a sentence is written once.
//!
//! Each sentence is one of three things, and says which:
//! 1. **a command that clears the finding.** Every such command was typed against the damage and `verify`
//!    read clean afterwards (`crates/prikk-cli/tests/verify_and_doctor/step1e_every_finding_names_a_true_way_out.rs`);
//! 2. **the sound-copy sequence, in full** -- [`SOUND_COPY`], typed once in the same test file: the new
//!    repository verifies clean and holds the history;
//! 3. **the honest sentence that no command repairs it in place**, followed by (2).
//!
//! A sentence that names a command that would not clear the finding is a defect, not a style choice: the
//! 1a ordering row first named `--discard-damaged-commits` and the test showed it does not clear that
//! finding.

use crate::verify::{ActiveWalMetadataStatus, ObjectItemStatus, RepositoryVerification};

/// The sound-copy sequence, in full. `setup` makes the new directory a repository (and adopts this
/// installation's maintainer key); `archive verify` reads the backup without a repository's help and
/// reports whether its sealing key is adopted; `archive import --adopt` lands the branch as a local branch
/// and writes its files. Only sealed history travels in a backup, so a commit still waiting for a `seal` is
/// made again in the new directory.
pub const SOUND_COPY: &str = crate::refs::SOUND_COPY;
use crate::foundation::layout::queue_sound_copy;

/// One kind of finding and the way out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WayOut {
    /// A verification stage did not complete.
    StageIncomplete,
    /// A stored object failed verification.
    StoredObject,
    /// A block's state root does not verify.
    BlockState,
    /// A ref pointer or log file, or a ref's own verification, failed.
    RefFile,
    /// A record of the active WAL failed verification.
    WalRecord,
    /// An object a sealed block, a queued patch or a ref references cannot be read.
    Connectivity,
    /// An appended file has interior damage (a damaged record that is not a tail).
    AppendedFileInterior,
    /// **The log of work taken back is damaged inside or missing** (0.72.0, format 12). Nothing of the sealed history is damaged, and the sound-copy sequence is not the way out:
    /// `prikk doctor --unaccept-all --plan-only` is.
    UnacceptedLog,
    /// **The log of work taken back holds a byte, and the marker names a format below 12** (0.73.0): the marker is damaged or old, and `prikk format upgrade --to 12` restores it whatever the log holds.
    /// Moving the log aside is not a way out: it brings back the work that was taken back.
    UnacceptedLogContradictsMarker,
    /// The active WAL holds records but its ref metadata is missing or malformed.
    ActiveMetadata,
    /// An acknowledged commit is damaged or gone, or the queue has a tail nothing can explain.
    AcknowledgedCommit,
    /// The queue's owner is not one its own acknowledgment history recognizes.
    OwnershipMismatch,
    /// A record before the last acknowledged one was substituted.
    SubstitutedRecord,
    /// The same finding in a repository with nothing published (0.64.0): there is no sealed history to restore, so the way on is a new repository and the files. Its kind is
    /// [`Self::SubstitutedRecord`]'s.
    SubstitutedRecordUnpublished,
    /// A merge block's recorded baseline is not a common ancestor of its parents.
    MergeBaseline,
    /// The active WAL's sequence does not increase.
    WalOrdering,
    /// A received `remotes/…` pointer failed verification.
    ReceivedRef(String),
    /// A commit-index entry disagrees with its file.
    CommitIndex,
    /// The lifecycle-state cache disagrees with a replay.
    LifecycleCache,
    /// The trust policy itself could not be read (`PRIKK-TRUST-POLICY-INVALID`), or a finding of this class that has no way out of its own.
    /// **0.70.0 Series 4b-fix2: no longer the way out of a signature that does not verify** ([`Self::PublicationSignatureInvalid`]), which it sent to `trust maintainer add`,
    /// a command that cannot change it.
    PublicationTrust,
    /// 0.70.0 Series 4b-fix2: a MAINTAINER signature that does not verify against the key it names (`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`), by an adopted key or a retired one.
    /// **No trust command changes it**: the record was altered, or another maintainer signed under the same key id. The ways out are by what reaches the object.
    PublicationSignatureInvalid,
    /// 0.61.0 Series 2 part 4: the trust chain is damaged (`PRIKK-TRUST-CHAIN-BROKEN`) or a transition's signature does not verify (`PRIKK-TRUST-TRANSITION-INVALID`).
    /// **No automatic repair: it would change what is trusted.** The sentence names the sound-copy sequence.
    TrustChain,
    /// 0.69.0 Series 1c: the trust chain holds a record kind this prikk does not know (`PRIKK-TRUST-CHAIN-NEWER`): **a newer prikk wrote it, and this repository is not damaged.**
    /// The way out is to upgrade prikk. **No sound-copy sequence**: a copy from before the record, restored by it, would bring back whatever trust the record narrowed.
    TrustChainNewer,
    /// 0.61.0 Series 3: an object a local ref reaches is signed by a key that was retired, past the point the retirement counts from
    /// (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`). **Nothing re-signs history**: the way on is a new branch from the point, here, and it is manual.
    SignedAfterRetirement,
    /// 0.71.0 Series 1b: a stored record carries **no MAINTAINER signature at all** (`PRIKK-TRUST-PUBLICATION-UNTRUSTED` with an `unsigned` finding): nobody signed it, so no key can be
    /// adopted that makes it count. The ways out are by what reaches it (the same three as [`Self::PublicationSignatureInvalid`], with a different cause named).
    PublicationUnsigned,
    /// 0.71.0 Series 1b: an object is signed by a retired key, and **this repository does not hold the block the point names**, so whether the point reaches it is *not known here*
    /// (`PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD`). Not damage, not a finding against the key: a delivery that holds the point's block is the way on, and it needs no key.
    RetirementPointNotHeld,
    /// 0.59.0 step G2a: the signature verifies, but its key is not adopted here (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`): a key never adopted, or
    /// one `trust maintainer remove` revoked. Adding it back with its original public key restores everything it signed (measured).
    PublicationKeyNotAdopted,
    /// 0.59.0 step G2c: the ref log is ahead of the pointer index (the pointer is an earlier record of the log, or absent): the shape
    /// `prikk doctor --rebuild-pointer-index` re-derives and accepts (measured), and refuses everything else (a pointer the log does not hold, a
    /// pointer more than one transition ahead). Chosen by the issue's typed `log_leads`, never by its words.
    RefLogLeadsPointer,
    /// 0.59.0 step G2c: a ref's pointer names a RefState the repository does not hold: no command repairs it in place.
    RefStateMissing,
    /// 0.71.0 Series 3f: the same finding where **a container holds the RefState** and the object index does not list it: nothing is lost, and `prikk doctor --repair-index` rebuilds the index from the containers.
    RefStateIndexLost,
    /// 0.59.0 step G2e: an empty directory in `refs/tmp` (`removable`), or an entry no prikk command removes. Chosen by the report's typed
    /// `ref_tmp_non_file`, never by the stage's message.
    RefTmpNonFile {
        /// The entry's name.
        name: String,
        /// `true` for an empty directory, which `prikk doctor --remove-ref-candidates` removes.
        removable: bool,
    },
    /// 0.59.0 step G2d: a lead of one transition that retained evidence does not prove: `ref complete` refuses it and the rebuild drops it.
    RefLeadUnproved,
    /// 0.59.0 step G3: a pointer one transition ahead of the log **and** an active queue already sealed into that lead (a `seal` stopped between its
    /// pointer and its log record). Chosen by the issue's typed `seal_due`, never by its words.
    RefLeadWithSealedQueue(String),
    /// 0.73.0 step 1: a pointer one transition ahead of the log while an archive import's journal is present. Every writer refuses while the journal is, `ref complete`
    /// too: the one sentence is what works (the same import again, or the cancel). Chosen by the issue's typed `during_import`; its `kind` is `ref-publication`.
    RefLeadDuringImport(String),
    /// 0.73.0 (round 2, item 3.1): a way out whose command takes the active lock, said where an archive import's journal is present: **the import comes first** (the sentence is the whole text, the import's
    /// way on and then the command), and the kind of finding stays the inner one. Chosen by [`ways_out`], by what the command is.
    AfterTheStoppedImport {
        /// The finding's own way out.
        inner: Box<WayOut>,
        /// The whole sentence: the import first, then the command.
        text: String,
    },
    /// 0.61.0 Series 1 part 4: temporary files an atomic replace left, whose writer is judged gone (made on this machine, its pid not running).
    /// `prikk doctor --remove-stale-temps` removes them; the destinations hold the real bytes, so nothing is lost.
    StaleTemps,
    /// 0.61.0 Series 1 part 4: temporary files whose writer cannot be judged (an old-style name, another machine or pid namespace). A person's decision: `--force`.
    UnjudgeableTemps,
    /// A ref's pointer and log disagree, by the code `verify` gives that state.
    RefPublication {
        /// The `PRIKK-VERIFY-REF-*` code.
        code: String,
        /// The ref concerned, when `verify` names one.
        ref_name: Option<String>,
    },
}

impl WayOut {
    /// The sentence both `doctor` and `verify` print for this kind of finding.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Self::StageIncomplete => format!(
                "the findings listed with this one name the cause and its command (for example `prikk doctor \
                 --rebuild-pointer-index` when the ref pointer index is damaged); when none does, no command \
                 repairs the damage in place: {SOUND_COPY}"
            ),
            Self::StoredObject => format!(
                "no command repairs a damaged stored object in place: {SOUND_COPY}"
            ),
            Self::BlockState => format!(
                "no command repairs a block whose state root does not verify in place: {SOUND_COPY}"
            ),
            Self::RefFile => format!(
                "run `prikk doctor --rebuild-pointer-index --plan-only`: when the ref log is sound and the pointer \
                 index is what is wrong, it re-derives the pointer index, and the same command without \
                 `--plan-only` clears this. When it says `nothing written` and this stays, the ref names an object \
                 that is damaged or missing (the stored-object finding listed with this one, if any, names it); \
                 when it refuses, the ref log itself is damaged. In both of those cases no command repairs it in \
                 place: {SOUND_COPY}"
            ),
            Self::WalRecord => format!(
                "run `prikk doctor --discard-damaged-commits --plan-only`: when the damaged record is a commit you \
                 were told had succeeded, it removes it (or declares it lost) and the same command without \
                 `--plan-only` clears this; when it refuses, no command repairs the queue in place, and the \
                 sealed history is untouched: {}", queue_sound_copy()
            ),
            Self::Connectivity => format!(
                "an object that sealed history, a queued commit or a ref references cannot be read, and no \
                 command repairs that in place: {SOUND_COPY}"
            ),
            Self::AppendedFileInterior => format!(
                "no command repairs interior damage in place (`prikk doctor --repair-tails` refuses it rather \
                 than guess which bytes are safe to remove): {SOUND_COPY}"
            ),
            Self::UnacceptedLog => crate::unaccepted_log::way_out_sentence(),
            Self::UnacceptedLogContradictsMarker => "run `prikk format upgrade --to 12`: it restores the marker whatever the log holds, keeps the log as it is, and says what the log itself then needs. Do not \
                 move `.prikk/unaccepted.container` aside or delete it: that brings the work that was taken back here back"
                .to_string(),
            Self::ActiveMetadata | Self::OwnershipMismatch => {
                "run `prikk doctor --restore-queue-target --ref <ref> --plan-only`, naming the branch the queued \
                 commits belong to, then the same command without `--plan-only`: it gives the queue its owner \
                 back and clears this"
                    .to_string()
            }
            Self::AcknowledgedCommit => {
                "run `prikk doctor --discard-damaged-commits --plan-only`, then the same command without \
                 `--plan-only`: it removes the acknowledged commit the queue no longer holds soundly, or declares \
                 it lost, saving what it removed to the recovery log, and clears this. If this follows an \
                 interrupted `prikk uncommit`, running that same command again finishes it"
                    .to_string()
            }
            Self::SubstitutedRecord => format!(
                "no command repairs a substituted record in place, by design (a repair that rewrote it could not \
                 tell damage from tampering), and `prikk doctor --discard-damaged-commits` refuses it: {}", queue_sound_copy()
            ),
            Self::SubstitutedRecordUnpublished => {
                crate::commit_boundary::classification::NO_COMMAND_REPAIRS_THE_QUEUE.to_string()
            }
            Self::MergeBaseline => format!(
                "no command rewrites signed history: {SOUND_COPY}"
            ),
            Self::WalOrdering => format!(
                "the sealed history is not affected, but no command repairs an out-of-order queue in place \
                 (`prikk doctor --discard-damaged-commits` does not clear it): {}", queue_sound_copy()
            ),
            Self::ReceivedRef(name) => format!(
                "a received ref is a pointer to what another repository sent, not local history: run `prikk \
                 received remove {name} --plan-only`, then `prikk received remove {name}`, and receive it again \
                 if you still want it"
            ),
            Self::CommitIndex => crate::COMMIT_INDEX_DIVERGENCE_ADVICE.to_string(),
            Self::LifecycleCache => crate::lifecycle_cache_divergence_advice(),
            Self::RefLeadWithSealedQueue(ref_name) => format!(
                "{}; doctor does not sign or append",
                crate::ref_completion::seal_then_complete_steps(ref_name)
            ),
            Self::RefLeadDuringImport(way_on) => way_on.clone(),
            Self::AfterTheStoppedImport { text, .. } => text.clone(),
            Self::RefPublication { code, ref_name } => match code.as_str() {
                "PRIKK-VERIFY-REF-POINTER-LEADS-LOG" => match ref_name.as_deref() {
                    Some(ref_name) => format!(
                        "{}; doctor does not sign or append",
                        crate::ref_completion::complete_publication_step(ref_name, None)
                    ),
                    None => format!(
                        "for the affected ref, {}; doctor does not sign or append",
                        crate::ref_completion::complete_publication_step("<ref>", None)
                    ),
                },
                "PRIKK-VERIFY-REF-LEGACY-LOG-LEADS" | "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING" => {
                    "run `prikk seal --allow-no-audit` for the affected ref, with the maintainer key that seals here: it signs \
                     what finishes the publication, which doctor does not sign or append"
                        .to_string()
                }
                "PRIKK-VERIFY-REF-POINTER-MISSING" => format!(
                    "run `prikk seal --allow-no-audit` for the affected ref, with the maintainer key that seals here, only \
                     when the retained active state matches; otherwise no command repairs a missing ref pointer in place: {SOUND_COPY}"
                ),
                "PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT" => {
                    "nothing to do: another command is still publishing; run `prikk verify` again when it finishes"
                        .to_string()
                }
                "PRIKK-VERIFY-REF-LEGACY-TIMESTAMP" => {
                    "treat the value as non-authoritative legacy data; do not normalize signed bytes in place"
                        .to_string()
                }
                "PRIKK-VERIFY-REF-DIVERGENCE" => format!(
                    "no command resolves this pointer/log divergence in place, and `prikk seal` retries a publication only from \
                     retained evidence that matches exactly: {SOUND_COPY}"
                ),
                "PRIKK-VERIFY-REF-CANDIDATE-DEBRIS" => "run `prikk doctor --remove-ref-candidates --plan-only`, then `prikk doctor --remove-ref-candidates`: no command \
                     writes these files any more; each file's bytes are saved in the recovery log first, and `prikk doctor \
                     --recovery-restore <run>` puts one back"
                    .to_string(),
                _ => "the candidate is kept for inspection; doctor does not infer ownership or remove it".to_string(),
            },
            Self::RefTmpNonFile {
                name,
                removable: true,
            } => format!(
                "`.prikk/refs/tmp/{name}` is an empty directory, which nothing in prikk writes or reads: run `prikk doctor --remove-ref-candidates \
                 --plan-only`, then `prikk doctor --remove-ref-candidates` (it holds no bytes, so nothing is saved)"
            ),
            Self::RefTmpNonFile {
                name,
                removable: false,
            } => format!(
                "`.prikk/refs/tmp/{name}` is not a file or an empty directory; no prikk command removes it: prikk never wrote it, and nothing in prikk \
                 reads it. Look at what it holds, then remove it yourself"
            ),
            Self::StaleTemps => "a command that stopped left temporary files whose writer is gone (each is a copy written beside its destination before a rename, and the destination holds the real bytes, so nothing is lost): run `prikk doctor --remove-stale-temps --plan-only`, then `prikk doctor --remove-stale-temps`".to_string(),
            Self::UnjudgeableTemps => "these temporary files' writer cannot be judged from their names (an earlier prikk, another machine, or another pid namespace wrote them); each is a copy beside a destination that holds the real bytes. When nothing else is writing this repository, `prikk doctor --remove-stale-temps --force` removes them, which is your decision, not prikk's".to_string(),
            Self::RefLeadUnproved => format!(
                "`prikk ref complete` refuses it (the retained evidence does not prove the lead). Run `prikk doctor --rebuild-pointer-index \
                 --plan-only`: it names the lead it would drop, a publication the ref log never confirmed; without `--plan-only` it drops that \
                 lead and re-derives the pointer index from the log (the publication's objects stay, unreached). When the plan refuses, no \
                 command repairs it in place: {SOUND_COPY}"
            ),
            Self::RefStateIndexLost => format!(
                "a container holds this RefState and the object index does not list it, so nothing is lost: {}",
                crate::object_store::INDEX_LOST_IT
            ),
            Self::RefStateMissing => format!(
                "no command repairs a missing RefState in place (`prikk doctor --repair-index` and `--rebuild-pointer-index` do not restore an \
                 object that is in no container): {SOUND_COPY}"
            ),
            Self::RefLogLeadsPointer => "run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor \
                 --rebuild-pointer-index`: the ref log is ahead of the pointer index, and the rebuild re-derives the pointer index from \
                 the log (it refuses a pointer the log does not hold, and a pointer more than one transition ahead, naming the sound copy)"
                .to_string(),
            Self::PublicationUnsigned => format!(
                "nobody signed this record, so no key can be adopted that makes it count, and no `prikk trust` command changes that (`prikk bundle export` and `prikk archive export` never write one, so the file it came in \
                 was damaged, or was not made by prikk); doctor will not repair signatures. What to do depends on what reaches the record: \
                 (1) where only a `remotes/…` ref reaches it, `prikk received remove <ref>` ends the finding here (the record stays stored; a later import of the same history from a sound copy brings the signed record, and this one is judged by the latest); \
                 (2) to hold the real history, make a new repository (`prikk init` in a new, empty directory), give it this repository's trust record (`prikk trust export <file>` here, \
                 `prikk trust import <file>` there), and bring a sound archive or bundle into it with `--adopt`; \
                 (3) where a local branch or tag reaches it, restore `.prikk/` from a sound copy taken before the delivery ({SOUND_COPY})"
            ),
            Self::RetirementPointNotHeld => format!(
                "the key was retired, and this repository does not hold everything the retirement's point names, so it cannot tell whether the point reaches the object, and it does not count until it can. Nothing is damaged. {}",
                crate::trust::retired::POINT_NOT_HELD_EITHER_WAY
            ),
            Self::PublicationKeyNotAdopted => format!(
                "adopt the key that signed it with `prikk trust maintainer add --key-id <id> --public-key <hex>` and run `prikk verify` \
                 again: a key that was removed stops counting for everything it signed, and adding it back with its original public \
                 key restores it ({}); doctor will not auto-trust keys or repair signatures",
                crate::trust::ADOPT_CAVEAT
            ),
            Self::TrustChainNewer => "this repository was written by a newer prikk (the trust chain holds a record kind this prikk does not know): it is not damaged; \
                 upgrade prikk before restoring or changing anything here (a copy restored from before that record would bring back whatever trust the record narrowed); until then every command that reads or writes the adopted set refuses"
                .to_string(),
            Self::SignedAfterRetirement => format!(
                "a key was retired from an earlier point (or its point was moved earlier), and a ref's history passes through an object it signed after that point; nothing re-signs history, \
                 and nothing here repairs it. The way on is in place: {}",
                crate::trust::WAY_ON_IN_PLACE
            ),
            Self::TrustChain => "the trust chain is damaged, and nothing repairs it automatically (that would change what is trusted); the way out is the sound-copy \
                 sequence: start from a copy of this repository's own `.prikk/` taken before the damage, run `prikk verify` on that copy, and re-apply the trust \
                 changes made since with `prikk trust maintainer add --key-id <id> --public-key <hex>` and `prikk trust maintainer remove --key-id <id>`; until then every command that reads or writes the adopted set refuses"
                .to_string(),
            Self::PublicationTrust => {
                "configure trusted MAINTAINER keys with `prikk trust maintainer add --key-id <id> --public-key \
                 <hex>` and run `prikk verify` again; doctor will not auto-trust keys or repair signatures"
                    .to_string()
            }
            Self::PublicationSignatureInvalid => format!(
                "a signature that does not verify cannot be answered by a key: no `prikk trust` command changes it, for an adopted key or a retired one (the record was altered, \
                 or another maintainer signed under the same key id), and doctor will not repair signatures. What to do depends on what reaches the object: \
                 (1) where only a `remotes/…` ref reaches it, `prikk received remove <ref>` ends the finding here; the object stays stored, so a later import of the same \
                 history brings its sound signature to an object that keeps this one, and this repository still cannot take that history; \
                 (2) to hold the real history, make a new repository (`prikk init` in a new, empty directory), give it this repository's trust record (`prikk trust export <file>` here, \
                 `prikk trust import <file>` there), and bring a sound archive or bundle into it with `--adopt`; \
                 (3) where a local branch or tag reaches it, restore `.prikk/` from a sound copy taken before the delivery ({SOUND_COPY})"
            ),
        }
    }
}

/// What kind of thing a way out asks (0.60.0 J-2a; RFC 174 §4.1): the closed set a consumer that runs repairs reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RepairAction {
    /// One `prikk` command clears it: [`WayOutRepair::argv`] is its arguments.
    Command,
    /// No command repairs it in place: the sound-copy sequence ([`SOUND_COPY`]) is the way out.
    SoundCopy,
    /// Nothing to do but wait: another command is still publishing.
    Wait,
    /// A person decides or does something no typed command expresses (a branch to name, a key to adopt, a file to look at, more than one step).
    Manual,
}

impl RepairAction {
    /// The JSON value: `command`, `sound-copy`, `wait` or `manual`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::SoundCopy => "sound-copy",
            Self::Wait => "wait",
            Self::Manual => "manual",
        }
    }
}

/// The typed repair of one way out (0.60.0 J-2a): **never parsed from [`WayOut::sentence`]**; the sentence and this are two renderings of one
/// decision, and a unit test checks they agree.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WayOutRepair {
    /// What kind of repair it is.
    pub action: RepairAction,
    /// `prikk`'s arguments (never a program name, a path to an executable or a shell string), for [`RepairAction::Command`]; empty otherwise. **`argv`
    /// names no repository:** it is run in the repository whose report it is. Every value in it that comes from the repository (a ref name) is one that
    /// passed `prikk`'s rule for its kind of ref; a name that does not makes the repair [`RepairAction::Manual`].
    pub argv: Vec<String>,
    /// `true` when the command is to be run with `--plan-only` first, and a consumer that runs it without a person must.
    pub plan_first: bool,
}

impl WayOutRepair {
    pub(crate) fn command(argv: &[&str], plan_first: bool) -> Self {
        Self {
            action: RepairAction::Command,
            argv: argv.iter().map(|a| (*a).to_string()).collect(),
            plan_first,
        }
    }

    pub(crate) fn of(action: RepairAction) -> Self {
        Self {
            action,
            argv: Vec::new(),
            plan_first: false,
        }
    }
}

/// **What a machine may run: the whole `argv`, not a prefix** (0.60.0 J-2a2 review). Each entry is an exact `argv` with, where a ref name goes, one typed
/// placeholder that must pass `prikk`'s validator for its kind of ref. A repair is allowed only if **every element** matches: the literals equal, the
/// placeholder valid. **A repair of a state, never a decision** (no `trust`, no `seal`, no authoring); **a new repair command joins this list in a
/// reviewed commit, with the reason.** The CLI's test of the documents a consumer reads asks this same function.
///
/// - `doctor --rebuild-pointer-index`, `doctor --rebuild-caches`, `doctor --remove-ref-candidates`: derived state, rebuilt from what is recorded; each has `--plan-only`.
/// - `doctor --discard-damaged-commits`: removes queued commits the queue no longer holds soundly, saving them to the recovery log first; has `--plan-only`.
/// - `received remove <received-ref>`: forgets a pointer to what another repository sent, not local history; has `--plan-only`.
/// - `ref complete <local-ref>`: finishes a publication the user's own command already decided.
/// - **0.60.0 J-3b, the four `doctor` repairs planeter reads** (each repairs a store state, decides nothing, and names no key and no ref): `doctor --repair-wal-tail`
///   truncates only an incomplete final WAL record the verified prefix leaves behind; `doctor --repair-index` rebuilds the object index, a pure cache, from the
///   containers; `doctor --repair-pointer-index-tail` truncates only an incomplete final pointer-index record; `doctor --repair-tails` truncates every incomplete tail
///   (a record that was never complete) and has a `--plan-only`.
#[must_use]
pub fn is_machine_repair(argv: &[String]) -> bool {
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    match words.as_slice() {
        [
            "doctor",
            "--rebuild-pointer-index"
            | "--discard-damaged-commits"
            | "--rebuild-caches"
            | "--remove-ref-candidates"
            // 0.61.0 Series 1 part 4: **without `--force` only.** It removes the temporaries whose writer is judged gone (made on this machine, its pid not running)
            // and saves nothing, because each destination holds the real bytes; a machine that runs it unattended loses nothing and cannot remove a live writer's
            // file. `--force` (the ones that cannot be judged) is a person's decision and is never a machine repair.
            | "--remove-stale-temps"
            | "--repair-wal-tail"
            | "--repair-index"
            | "--repair-pointer-index-tail"
            | "--repair-tails",
        ] => true,
        ["received", "remove", name] => crate::received::validate_received_ref(name).is_ok(),
        ["ref", "complete", name] => is_local_ref(name),
        _ => false,
    }
}

/// A ref name that `prikk`'s own rule accepts as a local branch or a tag (`heads/…`, `tags/…`): the only names that enter an `argv` as a local ref.
fn is_local_ref(name: &str) -> bool {
    crate::refs::validate_local_branch_ref(name).is_ok()
        || crate::refs::validate_local_tag_ref(name).is_ok()
}

impl WayOut {
    /// A stable kebab-case id for this kind of way out (0.60.0 J-2a): the `kind` of a `ways_out[]` item. **Exhaustive on purpose:** a new way out
    /// without an id does not compile.
    #[must_use]
    pub fn kind_id(&self) -> &'static str {
        match self {
            Self::StageIncomplete => "stage-incomplete",
            Self::StoredObject => "stored-object",
            Self::BlockState => "block-state",
            Self::RefFile => "ref-file",
            Self::WalRecord => "wal-record",
            Self::Connectivity => "connectivity",
            Self::AppendedFileInterior => "appended-file-interior",
            Self::UnacceptedLog => "unaccepted-log",
            Self::UnacceptedLogContradictsMarker => "unaccepted-log-contradicts-marker",
            Self::ActiveMetadata => "active-metadata",
            Self::AcknowledgedCommit => "acknowledged-commit",
            Self::OwnershipMismatch => "ownership-mismatch",
            Self::SubstitutedRecord | Self::SubstitutedRecordUnpublished => "substituted-record",
            Self::MergeBaseline => "merge-baseline",
            Self::WalOrdering => "wal-ordering",
            Self::ReceivedRef(_) => "received-ref",
            Self::CommitIndex => "commit-index",
            Self::LifecycleCache => "lifecycle-cache",
            Self::PublicationTrust => "publication-trust",
            Self::PublicationSignatureInvalid => "publication-signature-invalid",
            Self::TrustChain => "trust-chain",
            Self::TrustChainNewer => "trust-chain-newer",
            Self::SignedAfterRetirement => "signed-after-retirement",
            Self::RetirementPointNotHeld => "retirement-point-not-held",
            Self::PublicationUnsigned => "publication-unsigned",
            Self::PublicationKeyNotAdopted => "publication-key-not-adopted",
            Self::RefLogLeadsPointer => "ref-log-leads-pointer",
            Self::RefStateMissing => "ref-state-missing",
            Self::RefStateIndexLost => "ref-state-index-lost",
            Self::RefTmpNonFile { .. } => "ref-tmp-non-file",
            Self::StaleTemps => "stale-temps",
            Self::UnjudgeableTemps => "unjudgeable-temps",
            Self::RefLeadUnproved => "ref-lead-unproved",
            Self::RefLeadWithSealedQueue(_) => "ref-lead-with-sealed-queue",
            Self::RefPublication { .. } | Self::RefLeadDuringImport(_) => "ref-publication",
            Self::AfterTheStoppedImport { inner, .. } => inner.kind_id(),
        }
    }

    /// The typed repair (0.60.0 J-2a; RFC 174 §4.1). **Decided here, from the variant's own data, never from the sentence.** A way out whose command needs a
    /// value `prikk` does not hold (the branch a queue belongs to), or that adopts a key, or that is more than one step, is [`RepairAction::Manual`], with no
    /// `argv`: **adopting a key is a trust decision a person makes, and a consumer that runs repairs without a person is never handed one.** Exhaustive
    /// on purpose.
    #[must_use]
    pub fn repair(&self) -> WayOutRepair {
        use RepairAction::{Manual, SoundCopy, Wait};
        match self {
            // The cause is in the findings listed with this one.
            Self::StageIncomplete => WayOutRepair::of(Manual),
            // A person chooses the new directory and copies the files.
            Self::SubstitutedRecordUnpublished => WayOutRepair::of(Manual),
            Self::StoredObject
            | Self::BlockState
            | Self::Connectivity
            | Self::AppendedFileInterior
            | Self::SubstitutedRecord
            | Self::MergeBaseline
            | Self::WalOrdering
            | Self::RefStateMissing => WayOutRepair::of(SoundCopy),
            // An index-only rewrite (it touches no container); it has no `--plan-only`.
            Self::RefStateIndexLost => WayOutRepair::command(&["doctor", "--repair-index"], false),
            Self::RefFile | Self::RefLeadUnproved | Self::RefLogLeadsPointer => {
                WayOutRepair::command(&["doctor", "--rebuild-pointer-index"], true)
            }
            Self::WalRecord | Self::AcknowledgedCommit => {
                WayOutRepair::command(&["doctor", "--discard-damaged-commits"], true)
            }
            // `--restore-queue-target` needs `--ref <the branch the queued commits belong to>`: a person names it.
            Self::ActiveMetadata | Self::OwnershipMismatch => WayOutRepair::of(Manual),
            // `--unaccept-all` takes back every accepted claim whose patches no block holds: a person reads the plan first and decides, so it is never an argv a machine runs.
            Self::UnacceptedLog => WayOutRepair::of(Manual),
            // The one command, whole: it takes no argument, and it verifies before it writes.
            Self::UnacceptedLogContradictsMarker => {
                WayOutRepair::command(&["format", "upgrade", "--to", "12"], true)
            }
            // A name read from a record `verify` has just found damaged enters an `argv` only past `prikk`'s own rule for its kind of ref (a name that starts
            // with `-` would be read as a flag); otherwise the repair is `manual`.
            Self::ReceivedRef(name) => {
                if crate::received::validate_received_ref(name).is_ok() {
                    WayOutRepair::command(&["received", "remove", name], true)
                } else {
                    WayOutRepair::of(Manual)
                }
            }
            Self::CommitIndex | Self::LifecycleCache => {
                WayOutRepair::command(&["doctor", "--rebuild-caches"], true)
            }
            // Two steps (`seal`, then `ref complete`).
            Self::RefLeadWithSealedQueue(_) => WayOutRepair::of(Manual),
            // The import again, or its cancel: a person's decision.
            Self::RefLeadDuringImport(_) | Self::AfterTheStoppedImport { .. } => {
                WayOutRepair::of(Manual)
            }
            Self::RefPublication { code, ref_name } => match (code.as_str(), ref_name) {
                ("PRIKK-VERIFY-REF-POINTER-LEADS-LOG", Some(ref_name))
                    if is_local_ref(ref_name) =>
                {
                    WayOutRepair::command(&["ref", "complete", ref_name], false)
                }
                // **`seal` is not a repair a machine may run:** it signs the queued commits into history with the user's key, and `--allow-no-audit` waives a
                // check. That is an authoring decision, as adopting a key is a trust decision; `seal` has no `--plan-only`. The sentence still names it, for a person.
                (
                    "PRIKK-VERIFY-REF-LEGACY-LOG-LEADS" | "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING",
                    _,
                ) => WayOutRepair::of(Manual),
                ("PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT", _) => WayOutRepair::of(Wait),
                ("PRIKK-VERIFY-REF-DIVERGENCE", _) => WayOutRepair::of(SoundCopy),
                ("PRIKK-VERIFY-REF-CANDIDATE-DEBRIS", _) => {
                    WayOutRepair::command(&["doctor", "--remove-ref-candidates"], true)
                }
                _ => WayOutRepair::of(Manual),
            },
            Self::RefTmpNonFile {
                removable: true, ..
            } => WayOutRepair::command(&["doctor", "--remove-ref-candidates"], true),
            Self::RefTmpNonFile {
                removable: false, ..
            } => WayOutRepair::of(Manual),
            // `--force` is a person's decision (the writer cannot be judged), never an argv; without it the repair removes only what is judged gone.
            Self::StaleTemps => WayOutRepair::command(&["doctor", "--remove-stale-temps"], true),
            Self::UnjudgeableTemps => WayOutRepair::of(Manual),
            // A trust decision, never an argv.
            Self::PublicationKeyNotAdopted
            | Self::PublicationTrust
            | Self::PublicationSignatureInvalid
            | Self::TrustChain
            | Self::TrustChainNewer
            | Self::SignedAfterRetirement
            | Self::RetirementPointNotHeld
            | Self::PublicationUnsigned => WayOutRepair::of(Manual),
        }
    }
}

/// The way out of a substituted queued record, for `doctor` and `verify` alike.
#[must_use]
pub(crate) fn substituted_record(nothing_published: bool) -> WayOut {
    if nothing_published {
        WayOut::SubstitutedRecordUnpublished
    } else {
        WayOut::SubstitutedRecord
    }
}

/// The way out of one ref-publication finding: the rebuild for a log that leads the pointer, else the sentence of its code (0.59.0 step G2c).
#[must_use]
pub(crate) fn for_ref_issue(issue: &crate::refs::RefPublicationIssue) -> WayOut {
    if issue.log_leads {
        WayOut::RefLogLeadsPointer
    } else if issue.unproved_lead {
        WayOut::RefLeadUnproved
    } else if let Some(way_on) = &issue.during_import {
        WayOut::RefLeadDuringImport(way_on.clone())
    } else if let (true, Some(ref_name)) = (issue.seal_due, issue.ref_name.as_ref()) {
        WayOut::RefLeadWithSealedQueue(ref_name.clone())
    } else {
        WayOut::RefPublication {
            code: issue.code.to_string(),
            ref_name: issue.ref_name.clone(),
        }
    }
}

/// The line `archive export` prints for one ref-publication issue it refuses over (0.73.0, part 17 round 3 review): the issue as `verify` words it, **and the way out
/// `verify` names for it** unless the message already carries a command (a lead `ref complete` finishes says so in its own words). The refusal's head promises a remedy
/// *named below for each ref*: every code it can print has a command in its line, or says there is nothing to do (a publication in flight).
#[must_use]
pub(crate) fn archive_refusal_line(issue: &crate::refs::RefPublicationIssue) -> String {
    let ref_name = issue.ref_name.as_deref().unwrap_or("(repository-wide)");
    let mut line = format!("\n  ref {ref_name}: {} ({})", issue.message, issue.code);
    if !issue.message.contains("`prikk ") {
        line.push_str(&format!("; {}", for_ref_issue(issue).sentence()));
    }
    line
}

/// The ways out `verify` prints, one per kind of finding it names, each with a short label for the
/// finding. Three are warnings and can stand beside an `ok` verdict: temporaries stale or unjudgeable, and a leftover ref candidate file. The same kinds `doctor` reports, in the same words ([`WayOut::sentence`]).
#[must_use]
pub fn ways_out(report: &RepositoryVerification) -> Vec<(&'static str, WayOut)> {
    // 0.73.0 (round 2, item 3.1): where an import's journal is present, a way out whose command takes the active lock says the import comes first, then its command. The one decision is
    // `import_journal_marker::names_a_writer`; the same one `doctor` asks.
    let way_on = report.import_way_on.as_deref();
    ways_out_unordered(report)
        .into_iter()
        .map(|(label, way)| match way_on {
            Some(way_on)
                if crate::foundation::import_journal_marker::names_a_writer(&way.sentence()) =>
            {
                let text = crate::foundation::import_journal_marker::the_import_comes_first(
                    way_on,
                    &way.sentence(),
                );
                (
                    label,
                    WayOut::AfterTheStoppedImport {
                        inner: Box::new(way),
                        text,
                    },
                )
            }
            _ => (label, way),
        })
        .collect()
}

fn ways_out_unordered(report: &RepositoryVerification) -> Vec<(&'static str, WayOut)> {
    use crate::commit_boundary::classification::Verdict;
    let mut out: Vec<(&'static str, WayOut)> = Vec::new();
    if report.has_stage_failure() {
        out.push((
            "a verification stage did not complete",
            WayOut::StageIncomplete,
        ));
    }
    if !report.temp_files.stale.is_empty() {
        out.push((
            "temporary files remain whose writer is gone",
            WayOut::StaleTemps,
        ));
    }
    if !report.temp_files.unjudgeable.is_empty() {
        out.push((
            "temporary files remain whose writer cannot be judged",
            WayOut::UnjudgeableTemps,
        ));
    }
    if let Some(entry) = &report.ref_tmp_non_file {
        out.push((
            "a non-file entry remains in refs/tmp",
            WayOut::RefTmpNonFile {
                name: entry.name.clone(),
                removable: entry.removable,
            },
        ));
    }
    if report
        .object_outcomes
        .iter()
        .any(|o| matches!(o.status, ObjectItemStatus::Failed { .. }))
    {
        out.push(("a stored object failed", WayOut::StoredObject));
    }
    if report
        .block_state_outcomes
        .iter()
        .any(|o| o.status.is_failure())
    {
        out.push(("a block's state root failed", WayOut::BlockState));
    }
    // 0.59.0 step G2c: a ref file or item that fails because its pointer names a RefState the repository does not hold is not the rebuild's to clear (the scan fails both the
    // pointer record and the log record that name it), so the distinct way out below replaces the rebuild's.
    let ref_files_failed = report
        .pointer_outcomes
        .iter()
        .chain(&report.log_outcomes)
        .any(|o| matches!(o.status, crate::refs::RefFileStatus::Failed { .. }));
    let ref_items_failed = report
        .ref_item_outcomes
        .iter()
        .any(|o| matches!(o.status, crate::refs::RefItemStatus::Failed { .. }));
    if (ref_files_failed || ref_items_failed)
        && !report.ref_state_missing
        && !report.ref_state_index_lost
    {
        out.push(("a ref file or ref failed", WayOut::RefFile));
    }
    if report.ref_state_missing {
        out.push((
            "a ref's pointer names a RefState this repository does not hold",
            WayOut::RefStateMissing,
        ));
    }
    if report.ref_state_index_lost {
        out.push((
            "a ref's pointer names a RefState the object index does not list, and a container holds it",
            WayOut::RefStateIndexLost,
        ));
    }
    if report
        .wal_record_outcomes
        .iter()
        .any(|o| matches!(o.status, crate::wal::WalRecordStatus::Failed { .. }))
    {
        out.push(("a WAL record failed", WayOut::WalRecord));
    }
    if !report.connectivity_issues.is_empty() {
        out.push((
            "an object is referenced but unreadable",
            WayOut::Connectivity,
        ));
    }
    if report
        .appended_file_tails
        .iter()
        .any(|status| status.interior_damage.is_some() && status.label != "unaccepted log")
    {
        out.push((
            "an appended file has interior damage",
            WayOut::AppendedFileInterior,
        ));
    }
    // 0.72.0: the log of work taken back has a way out of its own. When another appended file is damaged too, both ways out are listed.
    if report.appended_file_tails.iter().any(|status| {
        status.label == "unaccepted log"
            && status
                .interior_damage
                .as_deref()
                .is_some_and(|message| !crate::unaccepted_log::is_contradiction(message))
    }) {
        out.push((
            "the log of work taken back is damaged or missing",
            WayOut::UnacceptedLog,
        ));
    }
    // 0.73.0: a log that holds a byte under a marker below 12 has its own way out, which is not the repair of a damaged log.
    if report.appended_file_tails.iter().any(|status| {
        status.label == "unaccepted log"
            && status
                .interior_damage
                .as_deref()
                .is_some_and(crate::unaccepted_log::is_contradiction)
    }) {
        out.push((
            "the log of work taken back is there under a marker that names no such log",
            WayOut::UnacceptedLogContradictsMarker,
        ));
    }
    if report
        .active_wal_metadata_status
        .as_ref()
        .is_some_and(ActiveWalMetadataStatus::has_integrity_issue)
    {
        out.push((
            "the active WAL has no usable ref metadata",
            WayOut::ActiveMetadata,
        ));
    }
    match &report.commit_witness_verdict {
        Some(
            Verdict::AcknowledgedDamage { .. }
            | Verdict::AcknowledgedLoss { .. }
            | Verdict::UnknownWithDamagedWitness,
        ) => out.push((
            "an acknowledged commit is damaged or gone",
            WayOut::AcknowledgedCommit,
        )),
        Some(Verdict::SubstitutedRecord { .. }) => {
            out.push((
                "a queued commit was substituted",
                substituted_record(report.substituted_with_nothing_published),
            ));
        }
        Some(Verdict::OwnershipMissing) => {
            out.push((
                "the queue's owner is not recognized",
                WayOut::OwnershipMismatch,
            ));
        }
        _ => {}
    }
    if report.has_commit_witness_substituted_earlier_record() {
        out.push((
            "an earlier queued record was substituted",
            substituted_record(report.substituted_with_nothing_published),
        ));
    }
    for issue in report
        .ref_publication_issues
        .iter()
        .filter(|issue| issue.blocking || issue.code == "PRIKK-VERIFY-REF-CANDIDATE-DEBRIS")
    {
        let kind = for_ref_issue(issue);
        if !out.iter().any(|(_, existing)| *existing == kind) {
            // 0.58.0 step 0b: a seal stopped after it published is not a disagreement (pointer and log agree); name the state.
            let label = if issue.code == "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING" {
                "a seal stopped after it published, before it cleaned the queue"
            } else if issue.code == "PRIKK-VERIFY-REF-CANDIDATE-DEBRIS" {
                "a ref pointer candidate remains in refs/tmp"
            } else {
                "a ref's pointer and log disagree"
            };
            out.push((label, kind));
        }
    }
    // 0.59.0 step G2a: two findings, two headings. A signature that verifies under a key this repository does not (or no longer) adopt is not
    // "a signature that did not verify"; one that truly fails keeps its heading.
    if report
        .publication_trust_issues
        .iter()
        .any(|issue| issue.code == "PRIKK-TRUST-PUBLICATION-UNTRUSTED" && !issue.is_unsigned())
    {
        out.push((
            "a publication's signing key is not adopted",
            WayOut::PublicationKeyNotAdopted,
        ));
    }
    // 0.71.0 Series 1b: a record nobody signed has no key to adopt; its own heading and its own ways out.
    if report
        .publication_trust_issues
        .iter()
        .any(crate::trust::PublicationTrustIssue::is_unsigned)
    {
        out.push((
            "a stored record carries no maintainer signature",
            WayOut::PublicationUnsigned,
        ));
    }
    // 0.61.0 Series 2 part 4: a defective chain is its own heading, with the sound-copy sequence.
    if report
        .publication_trust_issues
        .iter()
        .any(|issue| crate::trust::is_trust_chain_code(issue.code))
    {
        out.push(("the trust chain is damaged", WayOut::TrustChain));
    }
    // 0.69.0 Series 1c: a record kind this prikk does not know is a newer prikk's, not damage: its own heading, and no sound-copy sequence.
    if report
        .publication_trust_issues
        .iter()
        .any(|issue| issue.code == crate::trust::TRUST_CHAIN_NEWER_CODE)
    {
        out.push((
            "the trust chain was written by a newer prikk",
            WayOut::TrustChainNewer,
        ));
    }
    if report
        .publication_trust_issues
        .iter()
        .any(|issue| issue.code == crate::trust::SIGNED_AFTER_RETIREMENT_CODE)
    {
        out.push((
            "an object was signed by a key after it was retired",
            WayOut::SignedAfterRetirement,
        ));
    }
    // 0.71.0 Series 1b: a point whose block is not held is *not known here*, and the way on is a delivery, not a key.
    if report
        .publication_trust_issues
        .iter()
        .any(|issue| issue.code == crate::trust::retired::POINT_NOT_HELD_CODE)
    {
        out.push((
            "the block a retirement's point names is not held here",
            WayOut::RetirementPointNotHeld,
        ));
    }
    // 0.70.0 Series 4b-fix2: a signature that does not verify is not answered by adopting a key; its own heading and its own ways out.
    if report
        .publication_trust_issues
        .iter()
        .any(|issue| issue.code == crate::trust::retired::INVALID_SIGNATURE_CODE)
    {
        out.push((
            "a publication signature did not verify",
            WayOut::PublicationSignatureInvalid,
        ));
    }
    if report.publication_trust_issues.iter().any(|issue| {
        issue.code != "PRIKK-TRUST-PUBLICATION-UNTRUSTED"
            && issue.code != crate::trust::retired::INVALID_SIGNATURE_CODE
            && !crate::trust::is_trust_chain_code(issue.code)
            && issue.code != crate::trust::TRUST_CHAIN_NEWER_CODE
            && issue.code != crate::trust::SIGNED_AFTER_RETIREMENT_CODE
            && issue.code != crate::trust::retired::POINT_NOT_HELD_CODE
    }) {
        out.push((
            "the trust policy could not be read",
            WayOut::PublicationTrust,
        ));
    }
    if report.has_merge_baseline_divergence() {
        out.push(("a merge block's baseline is false", WayOut::MergeBaseline));
    }
    if report.has_active_wal_ordering_issue() {
        out.push(("the active WAL is out of order", WayOut::WalOrdering));
    }
    for outcome in &report.received_ref_item_outcomes {
        if let crate::refs::RefItemStatus::Failed { .. } = outcome.status {
            out.push((
                "a received ref failed",
                WayOut::ReceivedRef(outcome.ref_name.clone()),
            ));
        }
    }
    if report.has_commit_index_divergence() {
        out.push((
            "the commit-index disagrees with the worktree",
            WayOut::CommitIndex,
        ));
    }
    if report.has_lifecycle_cache_divergence() {
        out.push((
            "the lifecycle-state cache disagrees with a replay",
            WayOut::LifecycleCache,
        ));
    }
    out
}

#[cfg(test)]
mod tests;
