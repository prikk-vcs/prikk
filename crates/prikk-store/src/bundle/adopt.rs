//! `bundle import --adopt` (0.57.0 S1b, the owner's ruling A): a delivered branch that is absent locally and **signed by a key
//! this repository has adopted, throughout its RefState chain**, lands as a real local branch, instead of under `remotes/`.
//!
//! **Why this is not `archive import --adopt`'s publish loop.** An archive carries the sender's own ref log (a `RefUpdate` per
//! step, signed by the sender), and `archive import --adopt` republishes it. A bundle carries RefStates and no RefUpdates, so
//! the receiver signs its own `RefUpdate` over each delivered, adopted-key-signed `RefState`, oldest first: the shape
//! `ref complete` already publishes (a `RefPublication` whose update names the completing key, over a RefState it never
//! re-signs) and the one `verify` accepts. The local ref log then records that **the receiver moved its branch**; the original
//! signers stay on the RefStates, and on the Blocks they point at.
//!
//! **What is shared with the archive, and not copied here:** `adopt_local_ref::begin_adoption` (the ref is absent; the active
//! queue does not own it; the received pointer's class decides) and `adopt_local_ref::capture_for_current_branch` (the clean
//! worktree, nothing in the way, the switch marker). A red control gives this importer its own copy of either and shows a test
//! fail. Only the trust proof and the publish loop are here.
//!
//! **Decided before the first write.** [`plan_adoption`] runs under the import's locks, before any object is written: the
//! shared start, the signer's standing, and the chain's trust. A delivery that cannot be adopted is not refused for that
//! (adoption is opt-in; the history is still wanted): it lands under `remotes/` exactly as without `--adopt`, **with the reason
//! in the report and the typeable way forward**, never silently. [`publish_adoption`] runs after the writes and only does I/O.

use prikk_error::{PrikkError, Result};
use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
    RefUpdatePayload,
};

use super::adopt_local_ref::{
    AdoptionInputs, AdoptionStart, CurrentBranchMaterializeReport, Importer, begin_adoption,
    capture_for_current_branch, finish_current_branch_materialization,
    refuse_current_branch_obstacles, require_queue_does_not_own,
};
use super::adopt_meet::{MeetInputs, MeetPlan, Meeting};
use super::adopt_reasons::{
    for_the_key_holder_or_not, plain_message, untrusted_reason, untrusted_record_reason,
};
use super::carried_records::CarriedRecord;
use super::{BundleConnectivityClass, RefStateChainRelation};
use crate::RepositoryLayout;
use crate::maintainer_signing::{MaintainerSigner, maintainer_signature};
use crate::object_store::ObjectReader;
use crate::refs::{RefPublication, RefStore};
use crate::trust::{MaintainerTrustPolicy, verify_trusted_publication_envelope};

/// The bundle importer's name, for the shared adoption sentences.
pub(super) const BUNDLE_IMPORTER: Importer = Importer {
    command: "bundle-import",
    verb: "bundle import",
};

/// How an importer asks its caller for the current branch. The store never reads the pointer itself (RFC 151 §2.1), and the answer
/// is only good while no `branch switch` can run, so the importer calls this **after it holds the active lock** (0.64.0 Series 2d C1).
pub type CurrentBranchReader = fn(&RepositoryLayout) -> Option<String>;

/// Opens the receiver's maintainer key (the seed), or says why it cannot.
pub type OpenSigner<'a> = dyn Fn() -> std::result::Result<Box<dyn MaintainerSigner>, String> + 'a;

/// What the caller supplies to make `--adopt` possible: the receiver's own maintainer key, **when the bundle needs one**, and the
/// current branch (adopting it also materializes it).
///
/// 0.70.0 (RFC 154 §6): a bundle that carries the sender's own ref-log records (`bundle export --with-ref-log`) is republished with
/// them and **no seed is read**, so `signer` is `None` for it; a bundle that carries none is published under the receiver's own key
/// (`Some`), as it always was. **Never a mix, per import**: the bundle's manifest scope decides, and the caller chooses by it.
pub struct BundleAdoption<'a> {
    /// The receiver's maintainer signer, for a bundle that carries no records. Its key must be adopted here
    /// (`verify_signer_trusted`), as for every publisher. `None` for a bundle that carries records.
    pub signer: Option<&'a dyn MaintainerSigner>,
    /// 0.71.0 Series 4c (rule J): opens the receiver's key **only when the import needs it for a bundle that carries records**, which publishes the sender's and reads no seed unless the branch
    /// takes the delivered block by a state of its own. `None` where the caller has no key to open. The key it opens must be adopted here, as every publisher's is.
    pub open_signer: Option<&'a OpenSigner<'a>>,
    /// Whether this repository has a usable maintainer key, **even when this import does not use it**: a refusal's way out depends on
    /// it (a key holder can `ref complete` or `merge`; a forge with none cannot). The caller says so without opening the seed.
    pub has_own_key: bool,
    /// Reads the repository's current branch, if it has one; called once, under the import's locks.
    pub current_branch: CurrentBranchReader,
}

/// What the **decision** needs to know about `--adopt` (0.58.0 B′b): the receiver's configured maintainer key id, its public key if
/// the caller can vouch for it (the import, which holds the signer, can; the preview, which does not open the seed, cannot), and the
/// current branch. No signer: nothing here can sign.
pub struct AdoptionRequest {
    /// The key id the receiver would publish under, **for a bundle that carries no records**; `None` when the caller has none (a
    /// bundle that carries records needs none).
    pub key_id: Option<String>,
    /// That key's public key as the signer reports it; `None` when the caller has not opened the seed.
    pub public_key: Option<[u8; 32]>,
    /// Whether this repository has a usable maintainer key of its own, which decides the way out a refusal names (a key holder can
    /// `ref complete` or `merge`; a forge with none cannot).
    pub has_own_key: bool,
    /// The repository's current branch, if it has one.
    pub current_branch: Option<String>,
}

impl BundleAdoption<'_> {
    /// The decision's view of this adoption: the signer's identity, never the signer.
    pub(super) fn request(&self, current_branch: Option<String>) -> AdoptionRequest {
        AdoptionRequest {
            key_id: self.signer.map(|signer| signer.key_id().to_string()),
            public_key: self.signer.map(MaintainerSigner::public_key_bytes),
            has_own_key: self.has_own_key,
            current_branch,
        }
    }
}

/// A [`MaintainerSigner`] over a `&dyn`, so `maintainer_signature` (which takes `&impl`) can sign with it.
pub(super) struct DynSigner<'a>(pub(super) &'a dyn MaintainerSigner);

impl MaintainerSigner for DynSigner<'_> {
    fn key_id(&self) -> &str {
        self.0.key_id()
    }
    fn sign(&self, preimage: &[u8]) -> Result<Vec<u8>> {
        self.0.sign(preimage)
    }
    fn public_key_bytes(&self) -> [u8; 32] {
        self.0.public_key_bytes()
    }
}

/// Whether `key_id` is adopted in this repository's maintainer trust policy (read-only; `false` when the policy cannot be read).
///
/// 0.70.0 (RFC 154 design review v2, Finding 2): "this repository has a usable maintainer key" means a key that can **sign here**: a
/// configured key whose seed exists **and** that this repository has adopted. The way out a refusal names (`ref complete`, `merge`,
/// `branch reopen`) signs, and refuses a key that is configured and not adopted.
#[must_use]
pub fn maintainer_key_is_adopted(layout: &RepositoryLayout, key_id: &str) -> bool {
    crate::trust::load_maintainer_trust_policy(layout)
        .is_ok_and(|policy| policy.find(key_id).is_some())
}

/// D1 (RFC 154 §6): a bundle that carries no records is published under the receiver's own key, and the receiver has none that can sign
/// here. Refused before anything is written, naming both ways on, the flag first (it is the way meant for a forge).
pub const NO_RECORDS_NO_KEY: &str = "this bundle carries no ref-log records and this repository has no usable maintainer key of its own: ask the sender for a bundle made with `prikk bundle export --with-ref-log`, or create a key with `prikk setup` (`prikk key status --role maintainer` says what is missing)";

/// The `refusal-v1` id of an advance refused because something it brings fails `prikk verify` (0.70.0 fix rounds 3 and 4; RFC 154 §4 condition 3 and §9).
pub const DELIVERED_HISTORY_FAILS_VERIFY: &str = "delivered-history-fails-verify";

/// How an adopted branch was published (0.70.0, RFC 154 §6): the sender's own signed ref-log records, republished unchanged and with
/// no seed read, or one `RefUpdate` per state signed by the receiver's own key. **Never a mix, per import**: the bundle's manifest
/// scope decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishedWith {
    /// The bundle's own records (`bundle export --with-ref-log`).
    CarriedRecords,
    /// The receiver's own maintainer key.
    OwnKey,
}

impl PublishedWith {
    /// The name in JSON and text (open: `carried-records`, `own-key`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CarriedRecords => "carried-records",
            Self::OwnKey => "own-key",
        }
    }
}

/// The decision [`plan_adoption`] reached, before any write.
pub(super) enum AdoptionDecision {
    /// `--adopt` was not asked for.
    NotRequested,
    /// `--adopt` was asked for and cannot land the branch: it lands under `remotes/` and this is why (typeable).
    FellThrough { reason: String },
    /// The branch already holds the delivered tip (A3): nothing is adopted and, unlike a fall-through, **no received pointer is
    /// written**: there is nothing received that the branch does not already hold.
    ///
    /// **`finish_files: Some(tip)`** (0.70.0 fix round): this branch is the current branch, an earlier run of an adopting import published it and was stopped
    /// before it wrote the worktree (the worktree's own marker says so), and nothing is in the way: the same import writes the files of `tip`, the local RefState,
    /// by the function the advance uses. `None`: nothing is written.
    NothingToAdopt {
        reason: String,
        finish_files: Option<ObjectId>,
        /// 0.71.0 Series 4c: the delivery's tip block is the branch's own (what rule J wrote, sent back): **nothing is written**, not even the sender's states, which no ref would reach.
        /// `false`: the objects the delivery carries are stored, as they always were.
        writes_nothing: bool,
    },
    /// Adopt: the states to publish, oldest first, and what the report says.
    Adopt(Box<AdoptionPlan>),
}

/// A trusted, complete advance ready to publish: the whole chain for a branch that is absent, the states after the local tip for one
/// that exists.
pub(super) struct AdoptionPlan {
    /// The local tip the advance extends; `None` when the ref is absent.
    pub(super) base: Option<ObjectId>,
    /// The states to publish, oldest first: (RefState id, its payload). Empty when the branch already holds the delivered tip.
    pub(super) states: Vec<(ObjectId, RefStatePayload)>,
    /// The carried record of each of `states`, in the same order; empty when published under the receiver's own key.
    pub(super) records: Vec<ObjectEnvelope>,
    /// Finding 1 (RFC 154 design review v2): the local tip's own record, missing from the ref log of an interrupted publication, which
    /// the bundle carries. Written first, so a receiver with no key finishes what only a key holder could (`ref complete`).
    pub(super) finish_first: Option<(ObjectId, ObjectEnvelope)>,
    /// 0.70.0 fix round: no state is published (`states` is empty, only `finish_first`), the branch is the current branch and an earlier run was stopped before it
    /// wrote the worktree: the files of this RefState (the local tip) are written. `None` when a state is published (its own is written) or nothing is interrupted.
    pub(super) finish_files: Option<ObjectId>,
    /// The Blocks the walk before the first write confirmed, recorded once the branch is published, so the lineage is walked once; `None` where nothing was walked
    /// there (a first adoption, or a lineage already recorded) and the walk after the publication is the one that runs.
    pub(super) confirmed_blocks: Option<Vec<ObjectId>>,
    pub(super) published_with: PublishedWith,
    pub(super) remote_reason: Option<String>,
    /// The delivered history, judged clean: kept once the branch is published.
    pub(super) judged: crate::history_gate::Judged,
    /// Rule J (0.71.0 Series 4c): the branch takes the delivered block by one state of its own, which no delivered state is; `states` is empty and `records` too.
    pub(super) meet: Option<MeetPlan>,
}

/// What an adopted import did, for the report.
pub(super) struct AdoptedOutcome {
    pub(super) materialization: Option<CurrentBranchMaterializeReport>,
}

/// **Whether the worktree's own record says an earlier run of an adopting import published `branch` and was stopped before it wrote the worktree** (0.70.0 fix round): this
/// branch is the current branch and the marker names a switch of it.
pub(super) fn files_of_the_current_branch_are_missing(
    layout: &RepositoryLayout,
    adoption: &AdoptionRequest,
    origin_ref_name: &str,
) -> Result<bool> {
    if adoption.current_branch.as_deref() != Some(origin_ref_name) {
        return Ok(false);
    }
    Ok(matches!(
        crate::worktree_marker::interrupted_target(layout)?,
        Some(crate::worktree_marker::MarkedTarget::Switch(ref marked)) if marked == origin_ref_name
    ))
}

/// **The branch holds the delivered tip, or is ahead of it: nothing is adopted, and where an earlier run was stopped before it wrote the files, this run writes them** (0.70.0 fix
/// round; `shared-branch.md`: *the files are written by that rerun too*). The rule is the advance's own: a clean worktree apart from what the interruption explains, and nothing in
/// the way ([`refuse_current_branch_obstacles`]). Where it is not met, nothing is written and the sentence is the one the next delivery prints; exit 0 and the branch as it was.
fn nothing_to_adopt(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    adoption: &AdoptionRequest,
    origin_ref_name: &str,
    local: ObjectId,
    reason: String,
    writes_nothing: bool,
) -> Result<AdoptionDecision> {
    if !files_of_the_current_branch_are_missing(layout, adoption, origin_ref_name)? {
        return Ok(AdoptionDecision::NothingToAdopt {
            reason,
            finish_files: None,
            writes_nothing,
        });
    }
    let local_envelope = reader.read_object(local)?.ok_or_else(|| {
        PrikkError::Integrity(format!(
            "bundle import --adopt: {origin_ref_name}'s RefState {local} is not held here"
        ))
    })?;
    let local_payload = RefStatePayload::decode_canonical(
        &local_envelope.canonical_payload,
        local_envelope.schema_version,
    )?;
    Ok(
        match refuse_current_branch_obstacles(
            layout,
            adoption.current_branch.as_deref(),
            origin_ref_name,
            reader,
            local_payload.target_object_id,
        ) {
            Ok(_) => AdoptionDecision::NothingToAdopt {
                reason: format!("{reason}; the files an earlier run did not write are written"),
                finish_files: Some(local),
                writes_nothing: false,
            },
            Err(error) => AdoptionDecision::NothingToAdopt {
                reason: format!(
                    "{reason}; its files were not written: {}",
                    for_the_key_holder_or_not(plain_message(&error), adoption.has_own_key)
                ),
                finish_files: None,
                writes_nothing: false,
            },
        },
    )
}

/// The RefStates of one chain, newest first, as far as the walk went.
struct Walked {
    newest_first: Vec<(ObjectId, ObjectEnvelope, RefStatePayload)>,
    /// The walk stopped at `stop` (a held state of the same ref) rather than at the first state.
    reached_stop: bool,
}

/// Walk `tip`'s chain through `reader` (the bundle's objects, then this repository's), newest first, until `stop` or the first state.
/// `Err(reason)` is a fall-through: the chain is incomplete, or a step is not a RefState of this branch. `judge` runs on each state's
/// envelope before its payload is read, and may stop the walk with a reason of its own.
fn walk_chain(
    reader: &impl ObjectReader,
    tip: ObjectId,
    stop: Option<ObjectId>,
    origin_ref_name: &str,
    received_ref_name: &str,
    mut judge: impl FnMut(ObjectId, &ObjectEnvelope) -> Option<String>,
) -> Result<std::result::Result<Walked, String>> {
    let mut newest_first = Vec::new();
    let mut reached_stop = false;
    let mut next = Some(tip);
    while let Some(id) = next {
        if Some(id) == stop {
            reached_stop = true;
            break;
        }
        let Some(envelope) = reader.read_object(id)? else {
            return Ok(Err(format!(
                "the delivered RefState chain is incomplete: RefState {id} is neither carried by the bundle nor held here, so \
                 {origin_ref_name} cannot be published from its first state; it is kept as {received_ref_name}"
            )));
        };
        if envelope.object_type != ObjectType::RefState {
            return Ok(Err(format!(
                "{id} is a {}, not a RefState, so the chain cannot be adopted",
                envelope.object_type
            )));
        }
        if let Some(reason) = judge(id, &envelope) {
            return Ok(Err(reason));
        }
        let payload = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        if payload.ref_name != origin_ref_name || payload.kind != RefKind::Branch {
            return Ok(Err(format!(
                "RefState {id} is for {} ({:?}), not for the branch {origin_ref_name}; it is kept as {received_ref_name}",
                payload.ref_name, payload.kind
            )));
        }
        next = payload.previous_ref_state_id;
        newest_first.push((id, envelope, payload));
        if newest_first.len() > 1_000_000 {
            return Err(PrikkError::Integrity(
                "bundle import --adopt: the RefState chain is implausibly long".to_string(),
            ));
        }
    }
    Ok(Ok(Walked {
        newest_first,
        reached_stop,
    }))
}

/// The first RefState of the local chain from `local` that `bundle_ids` also holds, or `None` when the two share none.
fn common_state(
    reader: &impl ObjectReader,
    local: ObjectId,
    bundle_ids: &std::collections::BTreeSet<ObjectId>,
) -> Result<Option<ObjectId>> {
    let mut next = Some(local);
    let mut seen = std::collections::BTreeSet::new();
    while let Some(id) = next {
        if bundle_ids.contains(&id) {
            return Ok(Some(id));
        }
        if !seen.insert(id) {
            return Err(PrikkError::Integrity(format!(
                "RefState chain contains a cycle at {id}"
            )));
        }
        let envelope = reader
            .read_typed(id, ObjectType::RefState)?
            .ok_or_else(|| {
                PrikkError::Integrity(format!("missing RefState {id} in the local chain"))
            })?;
        next = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?
        .previous_ref_state_id;
    }
    Ok(None)
}

/// Whether the local tip `local` is a closing state.
fn local_is_closed(reader: &impl ObjectReader, local: ObjectId) -> Result<bool> {
    let envelope = reader
        .read_typed(local, ObjectType::RefState)?
        .ok_or_else(|| PrikkError::Integrity(format!("missing RefState {local}, the local tip")))?;
    Ok(
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?
            .closed,
    )
}

/// C5: the sentence for a closed local branch, by whether this repository has a key that can sign (reopening signs).
fn closed_sentence(
    has_own_key: bool,
    origin_ref_name: &str,
    received_ref_name: &str,
    local: ObjectId,
) -> String {
    if has_own_key {
        format!(
            "{origin_ref_name} is closed here (RefState {local}); `prikk branch reopen {origin_ref_name}` opens it, then run this import \
             again, which says how to join the two. The history is kept as {received_ref_name}"
        )
    } else {
        format!(
            "{origin_ref_name} is closed here (RefState {local}), and reopening it signs a state, which needs a maintainer key this \
             repository does not have; whoever holds one runs `prikk branch reopen {origin_ref_name}` here. The history is kept as \
             {received_ref_name}"
        )
    }
}

/// The way to bring a delivery that does not extend the branch in (A5, A6), by whether this repository has a maintainer key that can sign:
/// `merge` signs, so a repository with none cannot run it, and the sentence names the sender's side instead (RFC 154 design review v2,
/// Finding 2).
pub(super) fn bring_in_sentence(
    has_own_key: bool,
    origin_ref_name: &str,
    received_ref_name: &str,
    _local: ObjectId,
) -> String {
    // **Two chains of one branch are reconciled in a repository whose `heads/main` is one of them** (Part 3 review, finding 3, measured): a
    // merge adds a state to the chain of the repository it is made in, and the other repository's tip is not on that chain, so no merge made
    // there ever extends the other. The sentence gives the commands and their order; the guide says why.
    if has_own_key {
        format!(
            "Merge it here, where {origin_ref_name} is the chain to keep: {}. If the other repository has a maintainer key of its own, send the merge (`prikk bundle export --with-ref-log \
             --ref {origin_ref_name}`): `prikk bundle import --adopt` there moves its {origin_ref_name} to it by one state of its own, because the merge holds that repository's tip, and no new \
             repository is made. If it has none, or the merge does not hold its tip, the other maintainer makes a new repository (in a new, empty \
             directory they have created: `prikk init`, then `prikk trust maintainer add` for both keys), adopts this repository's `prikk bundle export --with-ref-log \
             --ref {origin_ref_name}` bundle there with `prikk bundle import --adopt`, and works from it from then on; their original \
             repository cannot follow this one again and stays as it is",
            crate::ref_resolution::merge_received_command(origin_ref_name, received_ref_name)
        )
    } else {
        format!(
            "This repository has no maintainer key of its own, so it cannot merge. To join the two, the other maintainer, in a new \
             repository (in a new, empty directory they have created: `prikk init`), `prikk trust maintainer add` for both keys, `prikk bundle import --adopt` of this \
             repository's `prikk bundle export --with-ref-log --ref {origin_ref_name}` bundle, `prikk bundle import` of their own \
             bundle, {} there, and a bundle made with `prikk bundle export --with-ref-log`, which this repository adopts. Their \
             original repository cannot follow this one again, stays as it is, and the new repository is where they work from then on",
            crate::ref_resolution::merge_received_command(origin_ref_name, received_ref_name)
        )
    }
}

/// Decide, before the first write, whether the delivered branch is adopted (see the module doc). Hard refusals (the queue owns
/// the name for an absent branch; a non-fast-forward without `--allow-non-fast-forward`; a signer this repository has not adopted; a
/// ref whose pointer and log disagree) are `Err`; everything else that stops adoption is a [`AdoptionDecision::FellThrough`] with a
/// reason.
///
/// **An existing branch (0.70.0, RFC 154 §6)** is advanced when the delivery extends it: the local tip is a state of the delivered
/// chain, every state after it is signed by an adopted key, the delivered history is judged, and the advance is published by the
/// bundle's own carried records (one per state, each judged separately) or, for a bundle that carries none, by the receiver's key
/// (that second route for an existing branch is the next part's: today it keeps the sentence it always had).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn plan_adoption(
    layout: &RepositoryLayout,
    adoption: Option<&AdoptionRequest>,
    scope_carries: bool,
    carried: &[CarriedRecord],
    origin_ref_name: &str,
    received_ref_name: &str,
    tip_ref_state_id: ObjectId,
    class: BundleConnectivityClass,
    chain: Option<RefStateChainRelation>,
    allow_non_fast_forward: bool,
    adopted_policy: &MaintainerTrustPolicy,
    bundle_author_keys: &[crate::author::author_key_index::AuthorKeyEntry],
    reader: &impl ObjectReader,
) -> Result<AdoptionDecision> {
    let Some(adoption) = adoption else {
        return Ok(AdoptionDecision::NotRequested);
    };
    // **Every judgement of a delivered object here is made through `trusted`**: a retired key's signature counts where its point reaches the object, and the point is
    // walked over `reader`, the delivery and the repository together, before the first judgement that meets a retired key's signature (0.70.0 Series 4b-fix). Made
    // from the repository alone the walk ends at every block the delivery has not stored, and a point that does reach the object is said not to.
    // **No test shows this priming alone:** the forgery check (`decide`) runs first and primes the same policy value, so removing this one leaves every test green (4b-fix control C2,
    // not red). It stays so that each judgement here is right whatever runs before it (an order-independence backstop, kept on the architect's ruling).
    let trusted = |envelope: &ObjectEnvelope| {
        adopted_policy.walk_retired_over(envelope, reader);
        verify_trusted_publication_envelope(adopted_policy, envelope)
    };
    // Only branches are adopted: `heads/<name>` becomes a local branch; a tag or anything else stays a received ref.
    if !origin_ref_name.starts_with("heads/") {
        return Ok(AdoptionDecision::FellThrough {
            reason: format!(
                "{origin_ref_name} is not a branch (only a delivered heads/ ref is adopted); it is kept as {received_ref_name}"
            ),
        });
    }
    let published_with = if scope_carries {
        PublishedWith::CarriedRecords
    } else {
        PublishedWith::OwnKey
    };
    if published_with == PublishedWith::OwnKey {
        // The receiver signs the local ref log: its key must be adopted here, like every publisher's, and a refusal is before any write.
        let Some(key_id) = adoption.key_id.as_deref() else {
            return Err(PrikkError::Precondition(NO_RECORDS_NO_KEY.to_string()));
        };
        crate::trust::verify_key_identity_trusted(layout, key_id, adoption.public_key)
            // Already a `Precondition`, which prints its own *precondition not met:*; wrapping its text in another printed it twice (0.69.0 Series 5, D4).
            .map_err(|err| match err {
                precondition @ PrikkError::Precondition(_) => precondition,
                other => PrikkError::Precondition(other.to_string()),
            })?;
    }

    let ref_store = RefStore::new(layout.clone());
    let local_tip = ref_store.read_current_ref_state_id(origin_ref_name)?;
    let inputs = AdoptionInputs {
        layout,
        ref_store: &ref_store,
        importer: BUNDLE_IMPORTER,
        ref_name: origin_ref_name,
        destination: received_ref_name,
        allow_non_fast_forward,
        may_hold: None,
    };
    // Over the metadata pass 1 already computed (the bundle importer's own classifier); the *decision* is shared.
    let classify = || {
        Ok((
            class,
            chain.ok_or_else(|| {
                PrikkError::Integrity(
                    "bundle import --adopt: a received pointer exists but the delivery's chain relation was not computed"
                        .to_string(),
                )
            })?,
        ))
    };
    let kept = |reason: String| AdoptionDecision::FellThrough { reason };
    let remote_reason = match local_tip {
        None => match begin_adoption(&inputs, classify)? {
            AdoptionStart::FellThrough { reason } => return Ok(kept(reason)),
            AdoptionStart::Ready { remote_reason, .. } => remote_reason,
        },
        Some(_) => {
            // (D3) a bundle with no records advances an existing branch under the receiver's own key, by the same rule.
            // Queued, unsealed work for the ref: a seal built on it would undo what is adopted (RFC 154 §6). Not a refusal: the
            // history is wanted, and `seal` first is the way.
            if let Err(error) = require_queue_does_not_own(&inputs) {
                return Ok(kept(format!(
                    "{}; the history is kept as {received_ref_name}",
                    for_the_key_holder_or_not(plain_message(&error), adoption.has_own_key)
                )));
            }
            // Not judged against the received pointer (Part 3 review, finding 4): what `--adopt` asks about an existing branch is whether
            // the delivery extends **the branch**. The pointer is neither rewritten nor refused for it; when the delivery lands as
            // received, the import's own class refusal judges it, and when it is adopted E1 decides what becomes of the pointer.
            None
        }
    };

    // The delivered chain, newest first. For an absent branch every step must be a held-or-carried RefState of this ref, signed by an
    // adopted key through the predicate `verify` uses, down to the first state (a ref is published from nothing). For an existing
    // branch the walk first finds the relation (it stops at the local tip), and only the states after it are judged.
    let walked = match local_tip {
        None => walk_chain(
            reader,
            tip_ref_state_id,
            None,
            origin_ref_name,
            received_ref_name,
            |id, envelope| {
                trusted(envelope).err().map(|issue| {
                    untrusted_reason(adopted_policy, &issue, envelope, id, received_ref_name)
                })
            },
        )?,
        Some(local) => walk_chain(
            reader,
            tip_ref_state_id,
            Some(local),
            origin_ref_name,
            received_ref_name,
            |_, _| None,
        )?,
    };
    let walked = match walked {
        Ok(walked) => walked,
        Err(reason) => return Ok(kept(reason)),
    };
    let mut local_payload: Option<RefStatePayload> = None;
    if let Some(local) = local_tip {
        let bring_in = bring_in_sentence(
            adoption.has_own_key,
            origin_ref_name,
            received_ref_name,
            local,
        );
        if !walked.reached_stop {
            // The delivery does not extend the local branch: it lands as received, naming which of the three it is.
            if super::ref_state_chain_contains(reader, local, tip_ref_state_id)? {
                // Nothing in it is new, and a pointer under `remotes/` for a state the branch already holds says something false (E1): none is written.
                return nothing_to_adopt(
                    layout,
                    reader,
                    adoption,
                    origin_ref_name,
                    local,
                    format!(
                        "{origin_ref_name} already holds RefState {local}, which contains this bundle's tip {tip_ref_state_id}; there is \
                         nothing to adopt, and no pointer under {received_ref_name} is written"
                    ),
                    false,
                );
            }
            let bundle_ids: std::collections::BTreeSet<ObjectId> =
                walked.newest_first.iter().map(|(id, _, _)| *id).collect();
            let common = common_state(reader, local, &bundle_ids)?;
            // C5: a **closed** local branch is not built on, and what closed it is a state of its own, so a related delivery never extends
            // it; the sentence says it is closed, not only that both moved on (the merge it would name refuses a closed branch).
            if common.is_some() && local_is_closed(reader, local)? {
                return Ok(kept(closed_sentence(
                    adoption.has_own_key,
                    origin_ref_name,
                    received_ref_name,
                    local,
                )));
            }
            // Rule J (0.71.0 Series 4c): the delivered block holds the branch's own, and the branch takes it by one state of its own.
            let local_envelope =
                reader
                    .read_typed(local, ObjectType::RefState)?
                    .ok_or_else(|| {
                        PrikkError::Integrity(format!(
                            "missing RefState {local}, the local tip of {origin_ref_name}"
                        ))
                    })?;
            let local_state = RefStatePayload::decode_canonical(
                &local_envelope.canonical_payload,
                local_envelope.schema_version,
            )?;
            match super::adopt_meet::meet(&MeetInputs {
                layout,
                adoption,
                reader,
                policy: adopted_policy,
                bundle_author_keys,
                origin_ref_name,
                received_ref_name,
                tip_ref_state_id,
                local,
                local_payload: &local_state,
                newest_first: &walked.newest_first,
                common,
                ref_store: &ref_store,
            })? {
                Meeting::Not => {}
                Meeting::SameBlock(reason) => {
                    return nothing_to_adopt(
                        layout,
                        reader,
                        adoption,
                        origin_ref_name,
                        local,
                        reason,
                        true,
                    );
                }
                Meeting::Kept(reason) => return Ok(kept(reason)),
                Meeting::Meet(plan) => return Ok(AdoptionDecision::Adopt(plan)),
            }
            return Ok(kept(match common {
                Some(common) => format!(
                    "{origin_ref_name} (RefState {local}) and this bundle (RefState {tip_ref_state_id}) both advanced from RefState \
                     {common}, so neither holds the other; the history is kept as {received_ref_name}. {bring_in}"
                ),
                None => format!(
                    "this bundle's history for {origin_ref_name} shares no RefState with the local {origin_ref_name} (RefState \
                     {local}); the history is kept as {received_ref_name}. If they are unrelated, the only route today is a new \
                     repository: {new_repository}, then `prikk trust maintainer add` for the sender's key and `prikk \
                     bundle import --adopt` there",
                    new_repository = if adoption.has_own_key {
                        "`prikk setup <new-dir>`"
                    } else {
                        "in a new, empty directory you have created, `prikk init`"
                    }
                ),
            }));
        }
        let local_envelope = reader
            .read_typed(local, ObjectType::RefState)?
            .ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "missing RefState {local}, the local tip of {origin_ref_name}"
                ))
            })?;
        let payload = RefStatePayload::decode_canonical(
            &local_envelope.canonical_payload,
            local_envelope.schema_version,
        )?;
        // Each new state continues the sequence of the one before it: a chain that does not is not one this branch can have grown into.
        let mut previous_seq = payload.update_seq;
        for (id, _, state) in walked.newest_first.iter().rev() {
            if state.update_seq != previous_seq.saturating_add(1) {
                return Ok(kept(format!(
                    "RefState {id} has update_seq {} where {origin_ref_name}'s chain needs {}; the history is kept as \
                     {received_ref_name}. Read it with `prikk log --ref {received_ref_name}`. {bring_in}",
                    state.update_seq,
                    previous_seq.saturating_add(1)
                )));
            }
            previous_seq = state.update_seq;
        }
        local_payload = Some(payload);
    }
    // Only the states after the local tip are judged: the ones before it were adopted here already.
    for (id, envelope, _) in &walked.newest_first {
        if local_tip.is_some() {
            if let Err(issue) = trusted(envelope) {
                return Ok(kept(untrusted_reason(
                    adopted_policy,
                    &issue,
                    envelope,
                    *id,
                    received_ref_name,
                )));
            }
        }
    }
    let advance: Vec<(ObjectId, ObjectEnvelope, RefStatePayload)> =
        walked.newest_first.into_iter().rev().collect();

    // A bundle that carries records publishes by them: one per state of the advance, each judged by the same predicate as the state
    // (`verify` judges a record's signer apart from its state's), and never a gap filled by the receiver's key.
    let mut records: Vec<ObjectEnvelope> = Vec::new();
    if published_with == PublishedWith::CarriedRecords {
        let by_state: std::collections::BTreeMap<ObjectId, &CarriedRecord> = carried
            .iter()
            .map(|record| (record.update.new_ref_state_id, record))
            .collect();
        let missing: Vec<ObjectId> = advance
            .iter()
            .map(|(id, _, _)| *id)
            .filter(|id| !by_state.contains_key(id))
            .collect();
        if let Some(first_missing) = missing.first() {
            return Ok(kept(format!(
                "the bundle carries ref-log records for {} of the {} states of the advance (none for RefState {}); ask the sender for a \
                 bundle made with `prikk bundle export --with-ref-log` from a repository that holds all of them. The history is kept \
                 as {received_ref_name}",
                advance.len() - missing.len(),
                advance.len(),
                first_missing
            )));
        }
        for (id, _, _) in &advance {
            let Some(&record) = by_state.get(id) else {
                return Err(PrikkError::Integrity(format!(
                    "bundle import --adopt: the record for RefState {id} was found and then was not"
                )));
            };
            if let Err(issue) = trusted(&record.envelope) {
                return Ok(kept(untrusted_record_reason(
                    adopted_policy,
                    &issue,
                    record,
                    received_ref_name,
                )));
            }
            records.push(record.envelope.clone());
        }
    }

    // 0.66.0: nothing is adopted onto history this repository does not trust: not the RefStates alone, every Block behind them too.
    let judged = match crate::history_gate::judge_delivered(
        layout,
        reader,
        &[crate::history_gate::Behind::Branch(tip_ref_state_id)],
    )? {
        Ok(judged) => judged,
        Err((_, finding)) => {
            return Ok(kept(crate::history_gate::not_adopted_reason(
                &finding,
                received_ref_name,
            )));
        }
    };

    // Part 1 (0.73.0 step 1): an advance never leaves out work (`adopt_holds`), asked once the history is judged.
    if let Some((_, _, tip)) = advance.last()
        && let Some(reason) = super::adopt_holds::refusal(
            reader,
            adoption.has_own_key,
            local_payload.as_ref().map(|local| local.target_object_id),
            (tip_ref_state_id, tip.target_object_id),
            advance.iter().map(|(_, _, state)| state.target_object_id),
            (origin_ref_name, received_ref_name),
        )?
    {
        return Ok(kept(reason));
    }

    let mut note = remote_reason;
    let mut finish_first = None;
    let mut finish_files = None;
    let mut confirmed_blocks = None;
    // **A first adoption brings the whole history, and it passes what `verify` checks before the first write** (0.71.0 Series 3c): a branch new here has no base, so every Block behind its tip is judged. An
    // import that succeeded and left `verify` failing is what this refuses; the plain import (no `--adopt`) lands the same history as a received branch, which `verify` notes and does not fail.
    if local_tip.is_none() {
        let verdict = super::advance_check::verify_advance(
            layout,
            reader,
            bundle_author_keys,
            None,
            crate::confirmed_history::tip_block(reader, tip_ref_state_id)?,
        )?;
        match verdict {
            super::advance_check::AdvanceVerdict::Sound { confirmed } => {
                confirmed_blocks = Some(confirmed);
            }
            super::advance_check::AdvanceVerdict::Fails(failure) => {
                return Err(first_adoption_refusal(&failure));
            }
        }
    }
    if let (Some(local), Some(local_payload)) = (local_tip, local_payload.as_ref()) {
        // A closed branch is not built on; reopening it is a state of its own, so a delivery that extends it no longer is. Reopening signs.
        if local_payload.closed {
            return Ok(kept(closed_sentence(
                adoption.has_own_key,
                origin_ref_name,
                received_ref_name,
                local,
            )));
        }
        let is_current = adoption.current_branch.as_deref() == Some(origin_ref_name);
        if is_current && advance.last().is_some_and(|(_, _, state)| state.closed) {
            let others: Vec<String> = ref_store
                .list_ref_pointers()?
                .into_iter()
                .map(|pointer| pointer.ref_name)
                .filter(|name| name.starts_with("heads/") && name != origin_ref_name)
                .collect();
            let way = match others.first() {
                Some(other) => format!(
                    "stop it being the current branch with `prikk branch switch {other}`, then run the import again"
                ),
                None if !adoption.has_own_key => format!(
                    "this repository has no other branch, and making one signs a state, which needs a maintainer key this repository does not have; whoever holds one runs \
                     `prikk branch create heads/<name> --from {origin_ref_name}` here and `prikk branch switch heads/<name>`, then the import again (or the sender reopens {origin_ref_name})"
                ),
                None => format!(
                    "this repository has no other branch: create one with `prikk branch create heads/<name> --from {origin_ref_name}` \
                     and switch to it with `prikk branch switch heads/<name>`, then run the import again"
                ),
            };
            return Ok(kept(format!(
                "this delivery closes {origin_ref_name}, which is the current branch here; {way}. The history is kept as {received_ref_name}"
            )));
        }
        // The ref's pointer and log must agree before anything is written (D7). The one disagreement that is finished here is the
        // interrupted publication of the local tip (Finding 1): the pointer leads the log by exactly that state, and the bundle carries
        // its record (a bundle with no records cannot, and a key holder runs `ref complete`).
        {
            let replay = ref_store.replay_log(origin_ref_name)?;
            if replay.has_item_failure() {
                return Err(PrikkError::Precondition(format!(
                    "{origin_ref_name}'s ref log has a damaged record; run `prikk doctor` before adopting onto it"
                )));
            }
            let mut log_tip = None;
            for record in &replay.records {
                log_tip = Some(
                    prikk_object::RefUpdatePayload::decode_canonical(
                        &record.envelope.canonical_payload,
                    )?
                    .new_ref_state_id,
                );
            }
            if log_tip != Some(local) {
                let leads_by_one = log_tip == local_payload.previous_ref_state_id;
                let record = carried
                    .iter()
                    .find(|record| record.update.new_ref_state_id == local);
                match (leads_by_one, record, published_with) {
                    (true, Some(record), PublishedWith::CarriedRecords) => {
                        if let Err(issue) = trusted(&record.envelope) {
                            return Ok(kept(untrusted_record_reason(
                                adopted_policy,
                                &issue,
                                record,
                                received_ref_name,
                            )));
                        }
                        finish_first = Some((local, record.envelope.clone()));
                        note = Some(match note {
                            Some(existing) => format!(
                                "{existing}; finished the interrupted publication of RefState {local} from the bundle's record"
                            ),
                            None => format!(
                                "finished the interrupted publication of RefState {local} from the bundle's record"
                            ),
                        });
                    }
                    (true, _, _) if adoption.has_own_key => {
                        return Err(PrikkError::Precondition(format!(
                            "{origin_ref_name}'s pointer and ref log disagree (an interrupted publication): `prikk ref complete \
                             {origin_ref_name}` finishes it, then run the import again"
                        )));
                    }
                    (true, _, _) => {
                        return Err(PrikkError::Precondition(format!(
                            "{origin_ref_name}'s pointer and ref log disagree (an interrupted publication), and this bundle cannot \
                             finish it: run this import again with a bundle made by `prikk bundle export --with-ref-log` that \
                             carries RefState {local}'s record (the sender's own repository has it)"
                        )));
                    }
                    // Not by exactly one state: `ref complete` refuses that, so it is not named; `verify` names the way out.
                    (false, _, _) => {
                        return Err(PrikkError::Precondition(format!(
                            "{origin_ref_name}'s pointer and ref log disagree by more than one state: run `prikk verify`, which names \
                             the way out of this state"
                        )));
                    }
                }
            }
        }
        if advance.is_empty() && finish_first.is_none() {
            return nothing_to_adopt(
                layout,
                reader,
                adoption,
                origin_ref_name,
                local,
                format!(
                    "{origin_ref_name} already holds RefState {local}, the bundle's tip, so there is nothing to adopt; no pointer under \
                     {received_ref_name} is written"
                ),
                false,
            );
        }
        // Only the interrupted publication is finished (no state follows it): its files too, where the run that published it was stopped before it wrote them.
        if advance.is_empty()
            && files_of_the_current_branch_are_missing(layout, adoption, origin_ref_name)?
        {
            match refuse_current_branch_obstacles(
                layout,
                adoption.current_branch.as_deref(),
                origin_ref_name,
                reader,
                local_payload.target_object_id,
            ) {
                Ok(_) => {
                    finish_files = Some(local);
                    note = Some(match note.take() {
                        Some(existing) => {
                            format!(
                                "{existing}; the files an earlier run did not write are written"
                            )
                        }
                        None => "the files an earlier run did not write are written".to_string(),
                    });
                }
                // A changed file holds back the files, **not the publication**: the record touches no file, so it is written, and the note says the files are not.
                Err(error) => {
                    let said = format!(
                        "its files were not written: {}",
                        for_the_key_holder_or_not(plain_message(&error), adoption.has_own_key)
                    );
                    note = Some(match note.take() {
                        Some(existing) => format!("{existing}; {said}"),
                        None => said,
                    });
                }
            }
        }
        // **What the advance brings must pass what `verify` checks, before the first write** (0.70.0 fix rounds 3 and 4): every Block reachable from the new tip through all parents and not
        // from the branch's own tip, with its Patches (`advance_check`). `judge_delivered` judges signatures and replays nothing; this is the rest, over the delivery and the repository as
        // they are read here, and the roots it recomputes are kept for the record, so the lineage is walked once.
        if let Some((tip_state, _, _)) = advance.last() {
            let verdict = super::advance_check::verify_advance(
                layout,
                reader,
                bundle_author_keys,
                Some(crate::confirmed_history::tip_block(reader, local)?),
                crate::confirmed_history::tip_block(reader, *tip_state)?,
            )?;
            match verdict {
                super::advance_check::AdvanceVerdict::Sound { confirmed } => {
                    confirmed_blocks = Some(confirmed);
                }
                super::advance_check::AdvanceVerdict::Fails(failure) => {
                    return Err(PrikkError::Refusal {
                        kind: prikk_error::RefusalKind::Named {
                            id: DELIVERED_HISTORY_FAILS_VERIFY,
                        },
                        message: format!(
                            "bundle import --adopt: {} {} of the delivered history fails `prikk verify`: {}; nothing was written and no file was changed. \
                             The sender runs `prikk verify` there",
                            failure.object_type, failure.object_id, failure.reason
                        ),
                    });
                }
            }
        }
        // The current branch also writes its worktree, by `merge`'s own rule: a clean worktree and nothing in the way. Not met: nothing
        // is adopted, and the sentence is the one `merge` gives.
        if is_current && !advance.is_empty() {
            let target = advance
                .last()
                .map_or(local_payload.target_object_id, |(_, _, state)| {
                    state.target_object_id
                });
            if let Err(error) = refuse_current_branch_obstacles(
                layout,
                adoption.current_branch.as_deref(),
                origin_ref_name,
                reader,
                target,
            ) {
                return Ok(kept(format!(
                    "{}; the history is kept as {received_ref_name}",
                    for_the_key_holder_or_not(plain_message(&error), adoption.has_own_key)
                )));
            }
        }
    }

    Ok(AdoptionDecision::Adopt(Box::new(AdoptionPlan {
        base: local_tip,
        states: advance
            .into_iter()
            .map(|(id, _, state)| (id, state))
            .collect(),
        records,
        finish_first,
        finish_files,
        confirmed_blocks,
        published_with,
        remote_reason: note,
        judged,
        meet: None,
    })))
}

/// The refusal of a first adoption whose history fails `verify` (0.71.0 Series 3c).
fn first_adoption_refusal(failure: &super::advance_check::DeliveredFailure) -> PrikkError {
    PrikkError::Refusal {
        kind: prikk_error::RefusalKind::Named {
            id: DELIVERED_HISTORY_FAILS_VERIFY,
        },
        message: format!(
            "bundle import --adopt: {} {} of the delivered history fails `prikk verify`: {}; nothing was written and no file was changed. \
             The sender runs `prikk verify` there; {}",
            failure.object_type,
            failure.object_id,
            failure.reason,
            super::advance_check::THE_ROUTE_THAT_STILL_READS_FILES
        ),
    }
}

/// Publish the planned advance as the local branch, after the importer has written every carried object. Each state is published with
/// the bundle's own record for it, unchanged, or with a `RefUpdate` the receiver signs (oldest first, over the delivered RefState,
/// never re-signed). A record the interrupted publication of the local tip lacks is written first. When the branch is the current
/// branch it is materialized into the worktree afterwards, by the shared capture and `materialize_after_publish`.
#[allow(clippy::too_many_arguments)]
pub(super) fn publish_adoption(
    layout: &RepositoryLayout,
    object_store: &mut crate::object_store::ObjectWriteSession,
    container_locks: &crate::lock::ContainerLockGuard,
    signer: Option<&dyn MaintainerSigner>,
    plan: &AdoptionPlan,
    origin_ref_name: &str,
    current_branch: Option<&str>,
) -> Result<AdoptedOutcome> {
    if plan.meet.is_some() {
        return super::adopt_meet::publish_meeting(
            layout,
            object_store,
            container_locks,
            signer,
            plan,
            origin_ref_name,
            current_branch,
        );
    }
    let ref_store = RefStore::new(layout.clone());
    // Nothing moves when there is nothing to publish, so no worktree is captured or written for it.
    let materialize_tip = plan
        .states
        .last()
        .map(|(final_state, _)| *final_state)
        .or(plan.finish_files);
    let pending = match materialize_tip {
        Some(final_state) => capture_for_current_branch(
            layout,
            current_branch,
            origin_ref_name,
            &*object_store,
            final_state,
            Some(
                "this bundle's own objects are already written; run the same import again to resume, picking up from here",
            ),
        )?,
        None => None,
    };
    if let Some((state_id, record)) = &plan.finish_first {
        let ref_state = object_store.read_object(*state_id)?.ok_or_else(|| {
            PrikkError::Integrity(format!(
                "bundle import --adopt: RefState {state_id} is not held here"
            ))
        })?;
        let payload = RefStatePayload::decode_canonical(
            &ref_state.canonical_payload,
            ref_state.schema_version,
        )?;
        ref_store.publish_with_object_store_under_held_lock(
            object_store,
            &RefPublication {
                ref_name: origin_ref_name.to_string(),
                expected_previous_ref_state_id: payload.previous_ref_state_id,
                ref_state,
                ref_update: record.clone(),
            },
            container_locks,
        )?;
    }
    let mut expected_previous: Option<ObjectId> = plan.base;
    for (index, (state_id, state)) in plan.states.iter().enumerate() {
        let ref_state = object_store.read_object(*state_id)?.ok_or_else(|| {
            PrikkError::Integrity(format!(
                "bundle import --adopt: RefState {state_id} was not written by the import"
            ))
        })?;
        let update_envelope = match plan.published_with {
            PublishedWith::CarriedRecords => plan.records.get(index).cloned().ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "bundle import --adopt: no carried record for RefState {state_id}"
                ))
            })?,
            PublishedWith::OwnKey => {
                let signer = DynSigner(signer.ok_or_else(|| {
                    PrikkError::Integrity(
                        "bundle import --adopt: a bundle with no records needs the receiver's key, and none was given".to_string(),
                    )
                })?);
                let update = RefUpdatePayload {
                    ref_name: origin_ref_name.to_string(),
                    old_ref_state_id: expected_previous,
                    new_ref_state_id: *state_id,
                    new_target_object_id: state.target_object_id,
                    update_seq: state.update_seq,
                    created_at: 0,
                    author_key_id: signer.key_id().to_string(),
                };
                let mut envelope = ObjectEnvelope::unsigned(
                    ObjectType::RefUpdate,
                    1,
                    update.to_canonical_bytes()?,
                );
                let update_id = envelope.object_id();
                envelope.add_signature(maintainer_signature(
                    &signer,
                    ObjectType::RefUpdate,
                    update_id,
                )?)?;
                envelope
            }
        };
        ref_store.publish_with_object_store_under_held_lock(
            object_store,
            &RefPublication {
                ref_name: origin_ref_name.to_string(),
                expected_previous_ref_state_id: expected_previous,
                ref_state,
                ref_update: update_envelope,
            },
            container_locks,
        )?;
        expected_previous = Some(*state_id);
    }
    let materialization = pending
        .map(|pending| finish_current_branch_materialization(layout, pending))
        .transpose()?;
    Ok(AdoptedOutcome { materialization })
}

/// **The branch holds the delivered tip, and an earlier run was stopped before it wrote its files** (0.70.0 fix round): write them now, by the same capture and
/// [`finish_current_branch_materialization`] the advance uses. Called by the importer, under the locks it holds, for `NothingToAdopt { finish_files: Some(tip) }`.
pub(super) fn finish_interrupted_files(
    layout: &RepositoryLayout,
    object_store: &crate::object_store::ObjectWriteSession,
    tip: ObjectId,
    origin_ref_name: &str,
    current_branch: Option<&str>,
) -> Result<Option<CurrentBranchMaterializeReport>> {
    capture_for_current_branch(
        layout,
        current_branch,
        origin_ref_name,
        object_store,
        tip,
        Some("this bundle's own objects are already written; run the same import again to resume, picking up from here"),
    )?
    .map(|pending| finish_current_branch_materialization(layout, pending))
    .transpose()
}
