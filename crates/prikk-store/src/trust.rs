//! Repository-local publication trust store: the set of MAINTAINER keys this repository accepts as
//! having sealed a `Block`/`RefState` (DC-78 §D2). `required = 1` keeps its DC-11 meaning regardless
//! of how many keys are adopted — a block needs *one* trusted signature, never a threshold of
//! several (`rfcs/done/DC-78-HISTORY-EXCHANGE.md` §D2, confirmed against every existing
//! assumption at §D7.2). `required` is never stored anywhere -- it is a constant, and storing it
//! would let it drift into a count (design-v1.md §14 constraint 4).
//!
//! RFC 102 Stage 5, design-v1.md §14/§14.9: key material and policy are each on their own container
//! (`trust_index.rs`), replacing `trust/keys/maintainer/*.pub` and `trust/policy.toml` outright. The
//! policy is snapshot-based -- each write is the *complete* adopted-key-id list, not an incremental
//! append -- which is what makes `remove_trusted_maintainer` representable natively: append a snapshot
//! with the id absent, the same operation `add_trusted_maintainer` already performs, just shorter.

use prikk_crypto::{ED25519_KEY_LEN, verify_ed25519};
use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, Signature, SignatureAlgorithm, SignerRole, ascii_fold};

use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::maintainer_signing::MaintainerSigner;
use crate::new_key_route::{NewKeyRole, new_key_command};
use crate::trust_chain::derive::derive_trust_set;

mod retired;
mod rules;
mod signer;
pub use self::retired::RetiredAdoption;
pub(crate) use self::retired::{SIGNED_AFTER_RETIREMENT_CODE, SOUND_COPY_FROM_THE_POINT};
pub(crate) use self::rules::ADOPT_CAVEAT;
pub use self::rules::Removal;
pub(crate) use self::rules::{
    ActionRefusal, check_action, check_adopted, check_key, check_key_not_held,
};
pub use self::rules::{
    MAINTAINER_KEY_ID_MALFORMED, MAINTAINER_PUBLIC_KEY_MALFORMED, key_id_argument_problem,
};
pub(crate) use self::rules::{
    check_key_id_argument, decode_public_key_argument, key_id_bound_message,
};
use crate::trust_index::{
    TrustKeyEntry, append_trust_key_entry, append_trust_policy_snapshot,
    lookup_trust_key_entry_with_tail, read_current_trust_policy_snapshot_with_tail,
};

/// One publication-trust issue found during repository verification.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PublicationTrustIssue {
    /// Stable issue code.
    pub code: &'static str,
    /// Human-readable explanation.
    pub message: String,
    /// The object the issue is about and what its signatures came to, typed (0.57.0 step 3, S3), so a
    /// consumer never has to read the object out of `message`. `None` for an issue about no object
    /// (an unreadable trust policy).
    pub subject: Option<PublicationTrustSubject>,
}

/// The object a [`PublicationTrustIssue`] is about, with one finding per MAINTAINER signature that
/// did not verify as trusted (0.57.0 step 3, S3).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PublicationTrustSubject {
    /// The object's type (`block`, `ref-state`, `tag`, `ref-update`, ...).
    pub object_type: prikk_object::ObjectType,
    /// The object's id.
    pub object_id: prikk_object::ObjectId,
    /// Why no signature of it counted: one finding per signature that did not, or one `unsigned`
    /// finding when the object carries no MAINTAINER signature at all.
    pub findings: Vec<PublicationTrustFinding>,
}

/// One MAINTAINER signature that did not count as trusted, or the absence of any.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PublicationTrustFinding {
    /// The signature's key id; `None` exactly when the object has no MAINTAINER signature.
    pub key_id: Option<String>,
    /// `unverifiable` (the key is not adopted here), `invalid` (adopted, but the signature does not
    /// verify) or `unsigned` (no MAINTAINER signature at all): the first two are
    /// [`PublicationSignatureOutcome`]'s wire values, the third is only for this case.
    pub outcome: &'static str,
}

impl PublicationTrustIssue {
    /// Construct a publication trust issue about no particular object.
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            subject: None,
        }
    }

    /// Construct a publication trust issue about `subject`.
    #[must_use]
    fn about(
        code: &'static str,
        message: impl Into<String>,
        subject: PublicationTrustSubject,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            subject: Some(subject),
        }
    }
}

/// One adopted MAINTAINER key. DC-78 §D5's full TOFU provenance (the block id a key was first
/// accepted at, and the ref name it arrived under) is recorded only for keys adopted through
/// exchange, which lands with the import path — a key declared locally via `trust maintainer add`
/// has no such provenance to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedMaintainerKey {
    /// The adopted maintainer key id.
    pub key_id: String,
    /// The adopted Ed25519 public key.
    pub public_key: [u8; ED25519_KEY_LEN],
}

/// The repository-local set of adopted MAINTAINER keys (DC-78 §D2). A `Block`/`RefState` is trusted
/// if *any* adopted key signed it. Adopting a key moves no ref by itself (`RefStore::publish` still requires a signature from the
/// signer that publishes); from then on this repository accepts what that key signs: its seals, branch changes and closures
/// included, since a RefState is one of the objects whose signature adoption accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintainerTrustPolicy {
    /// Every currently adopted key, in the order it was adopted.
    pub keys: Vec<AdoptedMaintainerKey>,
    /// Keys a `retire` or `rotate` took out of the set: not adopted, and what each signed up to its point still counts (0.61.0 Series 3).
    pub retired: Vec<RetiredAdoption>,
}

impl MaintainerTrustPolicy {
    pub(crate) fn find(&self, key_id: &str) -> Option<&AdoptedMaintainerKey> {
        self.keys.iter().find(|key| key.key_id == key_id)
    }
}

/// What is wrong with a key-id and public-key pair that `trust maintainer add` would adopt, or that a repository already adopted (0.61.0 Series 1 part 2). **Only the
/// two cases that mislead**: a key id is a name by design (`legacy-maintainer`, `author` and `maintainer` claim nothing and stay accepted), so a label is never a defect.
/// Reading is unchanged: a repository that already binds such a pair keeps verifying exactly as before, and `trust maintainer list` marks it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BindingDefect {
    /// The id has the shape of a derived id (`ed25519-` and 16 lowercase hex digits) and is not this key's own, which is `derived`: a reader takes that shape for a
    /// fingerprint.
    IdLooksDerived {
        /// The id prikk derives for the key.
        derived: String,
    },
    /// The public key cannot verify any signature (the library's own check, `prikk_crypto::public_key_defect`).
    PublicKeyCannotVerify(prikk_crypto::PublicKeyDefect),
}

impl BindingDefect {
    /// A stable kebab id of the defect (the `defect` of `trust-list-v1`).
    #[must_use]
    pub const fn id(&self) -> &'static str {
        match self {
            Self::IdLooksDerived { .. } => "id-looks-derived-but-is-not-the-keys",
            Self::PublicKeyCannotVerify(_) => "public-key-cannot-verify",
        }
    }

    /// What is wrong, for a person reading `key_id`'s row of `trust maintainer list`. It does not call the repository damaged: what the id binds still verifies as it did.
    #[must_use]
    pub fn describe_binding(&self, key_id: &str) -> String {
        match self {
            Self::IdLooksDerived { derived } => format!(
                "{key_id} has the shape of a fingerprint but is not this key's own id, which is {derived}; what it signed verifies as before, and a reader may take the id for a fingerprint"
            ),
            Self::PublicKeyCannotVerify(defect) => format!(
                "this public key cannot verify any signature ({}), so every signature under {key_id} reads as invalid",
                defect.describe()
            ),
        }
    }
}

/// The defect of `key_id` bound to `public_key`, if it has one. **One function for the refusal at `add` and the mark in `list`.** A key that cannot verify is
/// reported before an id that looks derived (its own derived id means nothing).
#[must_use]
pub fn binding_defect(key_id: &str, public_key: &[u8; ED25519_KEY_LEN]) -> Option<BindingDefect> {
    if let Some(defect) = prikk_crypto::public_key_defect(public_key) {
        return Some(BindingDefect::PublicKeyCannotVerify(defect));
    }
    let derived = prikk_crypto::derived_key_id(public_key);
    (prikk_crypto::has_derived_key_id_shape(key_id) && key_id != derived)
        .then_some(BindingDefect::IdLooksDerived { derived })
}

/// Refuse the two misleading cases before anything is written (`trust maintainer add`; `setup` too, with `public_key: None` when the key does not exist yet).
/// With no key to compare, an id of the derived shape is refused outright: a key not yet made cannot own a specific fingerprint-shaped name.
///
/// # Errors
/// [`PrikkError::Refusal`] of kind `MaintainerPublicKeyUnusable` or `MaintainerKeyIdNotTheKeys`, naming what to type.
pub fn refuse_a_misleading_binding(
    key_id: &str,
    public_key: Option<&[u8; ED25519_KEY_LEN]>,
) -> Result<()> {
    match public_key {
        Some(public_key) => match binding_defect(key_id, public_key) {
            None => Ok(()),
            Some(BindingDefect::PublicKeyCannotVerify(defect)) => Err(PrikkError::Refusal {
                kind: prikk_error::RefusalKind::MaintainerPublicKeyUnusable,
                message: format!(
                    "public key {} cannot verify any signature: {}; adopt the key `prikk key public` prints for the seed, with its own id",
                    prikk_hash::to_hex(public_key),
                    defect.describe()
                ),
            }),
            Some(BindingDefect::IdLooksDerived { derived }) => {
                Err(not_the_keys_own(key_id, Some(&derived)))
            }
        },
        None => {
            if prikk_crypto::has_derived_key_id_shape(key_id) {
                Err(not_the_keys_own(key_id, None))
            } else {
                Ok(())
            }
        }
    }
}

fn not_the_keys_own(key_id: &str, derived: Option<&str>) -> PrikkError {
    let way = match derived {
        Some(derived) => format!("adopt it as `--key-id {derived}` (`prikk key public` prints it)"),
        None => "unset the variable (a new key's own id is derived from it), or name it with a label that does not look like one".to_string(),
    };
    PrikkError::Refusal {
        kind: prikk_error::RefusalKind::MaintainerKeyIdNotTheKeys,
        message: format!(
            "key id {key_id} has the shape of a fingerprint (`ed25519-` and 16 hex digits) but is not this key's own id; {way}, or use a label that does not start with `ed25519-` (`legacy-maintainer`, `author` and `maintainer` are accepted)"
        ),
    }
}

/// Adopt a MAINTAINER key (DC-78 §D2/§D5): add it if the key id is new; succeed idempotently,
/// changing nothing, if it is already adopted with the *same* public key; **refuse** if it is
/// already adopted with a *different* public key. This is DC-78's TOFU enforcement — "a changed key
/// for a known key id is refused, not re-prompted" — not just the create path for a fresh key id.
/// **TOFU history persists across removal**: the key-material container is never pruned, so
/// re-adopting a key id that was previously removed from the active policy with a *different* public
/// key is still refused — the identity was seen once, and a changed key under a familiar id is exactly
/// what TOFU exists to catch, active policy membership or not. Both refusals are
/// [`PrikkError::MaintainerKeyIdBound`], told apart by `currently_adopted`, so the text (and the CLI's
/// `refusal-v1` id) says whether the id is adopted now or only remembered. Returns the adopted key and
/// whether this call wrote to the *policy*: re-adopting a removed id with its original key returns
/// `true` (the policy gained the id) although the key material was already on record and is not
/// rewritten.
pub fn add_trusted_maintainer(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key_hex: &str,
) -> Result<(AdoptedMaintainerKey, bool)> {
    adopt_maintainer(layout, key_id, public_key_hex, AdoptionRoute::TrustCommand)
}

/// **`prikk setup`'s adoption** (0.61.0 Series 2 part 3): in a format-9 repository with **no chain yet** it writes the root epoch exactly as it always did (the key
/// material and the policy snapshot, and **no chain record**); once a chain exists the snapshot is never rewritten, so it appends a transition like `add`. In a format-6,
/// 7 or 8 repository it is `add_trusted_maintainer`.
///
/// # Errors
/// As [`add_trusted_maintainer`].
pub fn add_trusted_maintainer_at_setup(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key_hex: &str,
) -> Result<(AdoptedMaintainerKey, bool)> {
    adopt_maintainer(layout, key_id, public_key_hex, AdoptionRoute::Setup)
}

/// Which command is adopting a key: it decides whether a format-9 repository with no chain records a transition or writes the root epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdoptionRoute {
    TrustCommand,
    Setup,
}

fn adopt_maintainer(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key_hex: &str,
    route: AdoptionRoute,
) -> Result<(AdoptedMaintainerKey, bool)> {
    layout.require_current_format()?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    // RFC 102 Stage 6 Step 2, design-v1.md §15.8: `TrustPolicy` gets its own container-scoped lock,
    // not just `ActiveLock` -- the owner's decision 2 (design-v1.md §15.7) that the exclusion
    // mechanism against the compactor must be container-scoped, so a `prikk compact` run on an
    // unrelated container never contends with this. `ActiveLock` above is unchanged and still serves
    // its original purpose (serializing this op against `seal`/`commit`); this is additional, not a
    // replacement. `trust_key` is deliberately not in this set -- it never compacts, so `ActiveLock`
    // alone remains sufficient for it, same as before this stage.
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    // 0.67.0 Series 3 C8/C9: the two arguments are named when they are not a key id and a public key.
    check_key_id_argument("--key-id", key_id)?;
    let public_key = decode_public_key_argument("--public-key", public_key_hex)?;
    // 0.61.0 Series 1 part 2: the two misleading cases are refused before anything is read or written. (Series 2: they apply to a chain's `Add` records too.)
    check_key(key_id, &public_key)?;

    if records_as_a_transition(layout, route)? {
        return add_by_transition(layout, key_id, public_key);
    }

    let (mut key_ids, policy_trailing_partial_bytes, policy_tail_offset) =
        current_adopted_key_ids(layout)?;

    // Runs before the key-material lookup, and unconditionally, so a case-insensitive collision can
    // never stand in for this check — see the function's own doc for why it now checks *active
    // policy membership*, not key-material presence (design-v1.md §14.9 §4: a removed key's identity
    // must not go on reserving its case-folded name). Excludes exact self-matches, so a real
    // idempotent or TOFU-refusal re-add of the same key id is unaffected.
    validate_no_maintainer_key_id_collision(&key_ids, key_id)?;

    // RFC 163 §2: the trust-key container's own write-side tail guard, at the one whole read this
    // function already performs before its own conditional `append_trust_key_entry` below -- no
    // second read added.
    let (existing_entry, key_trailing_partial_bytes, key_tail_offset) =
        lookup_trust_key_entry_with_tail(layout, key_id)?;

    // RFC 163 §2 Addendum 2: whether EACH of the two containers will actually be appended to is
    // decided here, before either tail guard runs and before either append -- not one file checked
    // and appended, then the other checked. Addendum 1 item 2 correctly scoped each guard to its own
    // about-to-append branch, but left them interleaved with the writes: a torn tail on the policy
    // container, found only after the trust-key container had already been appended to, left the key
    // recorded but not adopted -- one file changed, the other refused, and the refusal's own text said
    // nothing was written. Deciding both up front closes that: a conflicting key still refuses
    // unconditionally, appending nothing.
    // Whether the id is in the *active* policy now. `existing_entry` below comes from the key-material
    // container, which keeps a removed id's first key as TOFU history, so a conflict can be found for
    // an id that is no longer adopted -- and the refusal must say which of the two it is.
    let currently_adopted = key_ids.iter().any(|existing| existing == key_id);
    let key_will_append = match existing_entry {
        Some(existing) if existing.public_key == public_key => false,
        // RFC 147 §2d: a trust-on-first-use collision, detected before anything is verified -- no
        // signature was checked here, so `InvalidSignature` named the wrong axis. The arm above is
        // idempotent for the same key, which is why `prikk setup` on an existing repository always
        // lands here: fresh material every run, under the fixed key id `maintainer`.
        // 0.56.0 step T: a structural variant, and a message that tells the truth for a removed id
        // (it used to say "already adopted" for one `trust maintainer list` does not show).
        Some(_) => {
            return Err(PrikkError::MaintainerKeyIdBound {
                key_id: key_id.to_string(),
                currently_adopted,
                message: key_id_bound_message(key_id, currently_adopted, None),
            });
        }
        None => true,
    };
    let policy_will_append = !currently_adopted;
    // 0.68.0 Series 1d: a public key is adopted under one key id, ever. A repository with no chain asks the same question of the same derived set as a chain record
    // does (`check_action`'s), before the first write.
    check_key_not_held(&derive_trust_set(layout)?, key_id, &public_key)?;

    if key_will_append {
        crate::foundation::tail_guard::require_no_unclean_tail(
            "the trust key container",
            key_trailing_partial_bytes,
            key_tail_offset,
            "run `prikk doctor --repair-tails`, then retry",
        )?;
    }
    if policy_will_append {
        crate::foundation::tail_guard::require_no_unclean_tail(
            "the trust policy container",
            policy_trailing_partial_bytes,
            policy_tail_offset,
            "run `prikk doctor --repair-tails`, then retry",
        )?;
    }

    // The order is the rule: the key container, then the policy snapshot, then (a chain) the records. `TrustInput::read` reads them the other way round
    // (`trust_chain/derive.rs`), and `trust export`'s one read relies on it. Held by `test_gates/trust_chain_members_gate.rs`.
    if key_will_append {
        append_trust_key_entry(
            layout,
            &TrustKeyEntry {
                key_id: key_id.to_string(),
                public_key,
            },
        )?;
    }

    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_TRUST_KEY_APPEND");
    let adopted = AdoptedMaintainerKey {
        key_id: key_id.to_string(),
        public_key,
    };
    if !policy_will_append {
        return Ok((adopted, false));
    }
    key_ids.push(key_id.to_string());
    append_trust_policy_snapshot(layout, &key_ids)?;
    Ok((adopted, true))
}

/// Whether this adoption is a chain record. **In format 9 `trust maintainer add` always is** (the one-step verbs write unsigned records and never read a seed, RFC 172
/// §3A); `setup` is the root epoch until a chain exists, because the snapshot is never rewritten once one does. In formats 6, 7 and 8 nothing is.
fn records_as_a_transition(layout: &RepositoryLayout, route: AdoptionRoute) -> Result<bool> {
    if !layout.format().has_trust_chain() {
        return Ok(false);
    }
    match route {
        AdoptionRoute::TrustCommand => Ok(true),
        AdoptionRoute::Setup => Ok(!derive_trust_set(layout)?.chain.is_empty()),
    }
}

/// Append one unsigned transition at the trust tip: **the one durable write of a trust change.** The caller holds the locks and has read `derived` under them.
pub(crate) fn append_transition(
    layout: &RepositoryLayout,
    derived: &crate::trust_chain::derive::DerivedTrust,
    action: crate::trust_chain::TransitionAction,
) -> Result<()> {
    crate::foundation::tail_guard::require_no_unclean_tail(
        "the trust chain",
        derived.chain_tail.trailing_partial_bytes,
        derived.chain_tail.tail_offset,
        "run `prikk doctor --repair-tails`, which truncates it (nothing was applied)",
    )?;
    let seq = u64::try_from(derived.chain.len())
        .ok()
        .and_then(|len| len.checked_add(1))
        .ok_or_else(|| PrikkError::Integrity("the trust chain is too long".to_string()))?;
    crate::trust_chain::container::append_record(
        layout,
        &crate::trust_chain::TransitionRecord {
            seq,
            previous_record_hash: derived.trust_tip,
            action,
            signing: None,
        },
    )
}

/// `add` in a format-9 repository: judged against the derived set by [`check_action`] (the rules `trust apply` asks too), recorded as one `Add` transition. The rules are
/// today's: an id stays bound to its first key (a removed id too), re-adding with its key works, and a different key under a bound id is refused.
fn add_by_transition(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
) -> Result<(AdoptedMaintainerKey, bool)> {
    let derived = derive_trust_set(layout)?;
    let action = crate::trust_chain::TransitionAction::Add {
        key_id: key_id.to_string(),
        public_key,
    };
    let adopted = AdoptedMaintainerKey {
        key_id: key_id.to_string(),
        public_key,
    };
    match check_action(&derived, &action) {
        Ok(()) => {}
        // Adopted already with this key: nothing to do (an idempotent `add`).
        Err(refusal) if refusal.is_nothing_to_do() => return Ok((adopted, false)),
        Err(refusal) => return Err(refusal.into_verb_error()),
    }
    append_transition(layout, &derived, action)?;
    Ok((adopted, true))
}

/// `remove` in a format-9 repository: one `Remove` transition, or nothing for an id that is removed or was never adopted, or a refusal for a retired one and for the last
/// key; the rules are [`check_action`]'s, **asked of the one derivation** that is read here, and the words of nothing to do are the plan's.
fn remove_by_transition(
    layout: &RepositoryLayout,
    key_id: &str,
    derived: &crate::trust_chain::derive::DerivedTrust,
) -> Result<Removal> {
    let action = crate::trust_chain::TransitionAction::Remove {
        key_id: key_id.to_string(),
    };
    if let Err(refusal) = check_action(derived, &action) {
        return rules::removal_refused(refusal);
    }
    append_transition(layout, derived, action)?;
    Ok(Removal::Removed)
}

/// **A test fixture, not a command:** adopt `key_id` bound to `public_key` **without** the 0.61.0 checks, as a 0.60.0 or earlier `trust maintainer add` could. It is how a
/// test makes the binding that `trust maintainer list` must mark and `verify` must keep verifying.
///
/// # Errors
/// Returns the store's own errors (a lock, a torn container).
#[cfg(feature = "test-support")]
pub fn adopt_unchecked_for_test_support(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: [u8; ED25519_KEY_LEN],
) -> Result<()> {
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    let (mut key_ids, _, _) = current_adopted_key_ids(layout)?;
    // Keys, then the policy: `TrustInput::read` reads them backwards (see `adopt_maintainer`).
    append_trust_key_entry(
        layout,
        &TrustKeyEntry {
            key_id: key_id.to_string(),
            public_key,
        },
    )?;
    key_ids.push(key_id.to_string());
    append_trust_policy_snapshot(layout, &key_ids)
}

/// Revoke a MAINTAINER key id: remove it from the active policy by appending a new snapshot without
/// it (design-v1.md §14.9 -- the same operation `add_trusted_maintainer` already performs, just
/// shorter; no tombstone record, no new format concept). The key's own material is never removed from
/// the key-material container -- it stays as TOFU history, so a future re-add with a *different*
/// public key under the same id is still refused. Returns [`Removal::Removed`], or [`Removal::NothingToDo`] for an id that is removed or was never adopted (matching `add`'s
/// own idempotent-no-op shape), **saying which**; the trust set is read once and the answer is that one derivation's. **A retired key is refused** (0.68.0 Series 3b):
/// what it signed before its point still counts, and `remove` does not change that.
/// **Refuses to remove the last adopted key**: an explicitly-empty-but-present policy is a state the
/// old TOML parser could never represent either (`keys = []` was rejected as malformed), and
/// introducing it now would be a new state `verify`'s trust classification does not account for.
pub fn remove_trusted_maintainer(layout: &RepositoryLayout, key_id: &str) -> Result<Removal> {
    remove_locked(layout, key_id, false).map(|done| done.removal)
}

/// What a removal did, with the facts of **the one derivation it acted on** (0.69.0 Series 1b T2): the words of a result line are of the state the removal read under its lock, not of
/// three reads made before it, so a trust change that lands beside the removal cannot make a line offer a command that is then refused.
#[derive(Debug)]
#[non_exhaustive]
pub struct RemovalDone {
    /// What the removal did.
    pub removal: Removal,
    /// The other ids the key is adopted as **at the moment the id left** (a pair an earlier prikk allowed); `None` for a key adopted under this id alone.
    pub still_adopted: Option<crate::KeyStillAdopted>,
    /// The other id under which this id's key was retired, if any: a retired key is not adopted again, so this id is not added back.
    pub retired_as: Option<String>,
    /// What the removal stopped verifying, by kind, from the same derivation. `None` when the removal did nothing or could not go through; an error is the plan's own (the
    /// removal was made regardless).
    pub plan: Option<Result<crate::DeparturePlan>>,
}

/// [`remove_trusted_maintainer`] that also returns the plan and the pair facts of the derivation it acted on.
///
/// # Errors
/// As [`remove_trusted_maintainer`]; a plan that cannot be made is in [`RemovalDone::plan`], not here.
pub fn remove_trusted_maintainer_planned(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<RemovalDone> {
    remove_locked(layout, key_id, true)
}

fn remove_locked(layout: &RepositoryLayout, key_id: &str, want_plan: bool) -> Result<RemovalDone> {
    layout.require_current_format()?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    // See `add_trusted_maintainer`'s identical comment: `TrustPolicy`'s own container-scoped lock,
    // additional to `ActiveLock`, per design-v1.md §15.7/§15.8.
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    // The one derivation of the trust set this removal reads: the rule, the plan and the pair facts are all of it.
    let derived = derive_trust_set(layout)?;
    let still_adopted = crate::trust_chain::key_pairs::still_adopted(&derived, key_id);
    let retired_as = crate::trust_chain::key_pairs::retired_as(&derived, key_id).cloned();
    // Planned only where the removal can go through (the last key is never removed, and a key that is not adopted has nothing to plan).
    let plan = (want_plan
        && derived.adopted.len() > 1
        && derived.adopted.iter().any(|key| key.key_id == key_id))
    .then(|| {
        crate::trust_retirement::plan_departure_of(
            layout,
            derived.clone(),
            key_id,
            crate::Departure::Remove,
        )
        .and_then(|planned| match planned {
            crate::Planned::Plan(plan) => Ok(plan),
            crate::Planned::NothingToPlan { why } => Err(PrikkError::Integrity(format!(
                "the removal's plan found nothing to plan after the rule found a key to remove: {why}"
            ))),
        })
    });
    let removal = if layout.format().has_trust_chain() {
        remove_by_transition(layout, key_id, &derived)?
    } else {
        remove_legacy(layout, key_id, &derived)?
    };
    let (still_adopted, retired_as, plan) = if removal.removed() {
        (still_adopted, retired_as, plan)
    } else {
        (None, None, None)
    };
    Ok(RemovalDone {
        removal,
        still_adopted,
        retired_as,
        plan,
    })
}

/// `remove` in a format with no chain (6, 7, 8): the policy snapshot without the id.
fn remove_legacy(
    layout: &RepositoryLayout,
    key_id: &str,
    derived: &crate::trust_chain::derive::DerivedTrust,
) -> Result<Removal> {
    let (mut key_ids, trailing_partial_bytes, tail_offset) = current_adopted_key_ids(layout)?;
    let original_len = key_ids.len();
    key_ids.retain(|existing| existing != key_id);
    if key_ids.len() == original_len {
        // Formats 6, 7 and 8 have no chain: the key was removed or never adopted. The locks are held, so what says which is the derivation read under them.
        return rules::nothing_to_remove(derived, key_id);
    }
    if key_ids.is_empty() {
        return Err(rules::last_key_refusal(
            "cannot remove the last trusted maintainer key; a repository policy must not be \
             explicitly empty"
                .to_string(),
        ));
    }
    // RFC 163 §2, Addendum 1 item 2: checked here, not earlier -- a removal that turns out to be a
    // no-op (the id was never adopted) or refused (it is the last key) appends nothing, and must not
    // refuse over a tail it will never write behind.
    crate::foundation::tail_guard::require_no_unclean_tail(
        "the trust policy container",
        trailing_partial_bytes,
        tail_offset,
        "run `prikk doctor --repair-tails`, then retry",
    )?;
    append_trust_policy_snapshot(layout, &key_ids)?;
    Ok(Removal::Removed)
}

/// The currently-adopted key ids, in adoption order — empty if no policy snapshot has ever been
/// appended (the first key ever adopted in this repository). Distinct from `load_maintainer_trust_
/// policy`'s own "missing policy" error: adding the *first* key in a fresh repository is not a trust
/// failure, so this treats "never configured" and "add" as compatible, while `load_maintainer_trust_
/// policy` (read-only callers, `verify`) must keep treating it as a hard error.
/// RFC 163 §2: also carries the trust-policy container's own tail status, from the same read, for both
/// callers (`add_trusted_maintainer`, `remove_trusted_maintainer`) to check -- **only when each is about
/// to append** (Addendum 1 item 2): a key id already adopted, or a removal that would leave the last
/// key, appends nothing, and must not refuse over a tail it will never write behind.
/// `current_adopted_key_ids` has no other caller (checked from source): every read-only trust-policy
/// question goes through `read_current_trust_policy_snapshot` directly instead, which stays lenient.
fn current_adopted_key_ids(layout: &RepositoryLayout) -> Result<(Vec<String>, usize, usize)> {
    let (snapshot, trailing_partial_bytes, tail_offset) =
        read_current_trust_policy_snapshot_with_tail(layout)?;
    Ok((
        snapshot.unwrap_or_default(),
        trailing_partial_bytes,
        tail_offset,
    ))
}

/// Reject a maintainer key id whose ASCII-folded form collides with a *currently adopted* key id
/// other than itself (DC-72). `key_ids` is the resolved active-policy set, not the key-material
/// container's own full history — design-v1.md §14.9 §4's deliberate behavior change: a removed key
/// no longer reserves its case-folded name. This check's rationale also changed with the container
/// migration: the original hazard was a case-insensitive *filesystem* silently folding two `.pub`
/// filenames onto one (APFS; found on macOS CI after Stage 1 merged —
/// `dc72_path_safety_collisions.rs::maintainer_key_id_rejects_case_insensitive_collision`). A
/// container has no filenames, so that hazard's root cause is gone; this is now a semantic guard
/// against operator confusion and ambiguous audit trails, not a filesystem workaround, which is why
/// its tests were rewritten rather than ported. Folds through `prikk_object::ascii_fold`, the one
/// shared folding definition (DC-72 design ruling, `rfcs/accepted/DC-72-PATH-SAFETY-CONFORMANCE.md`
/// §3.5) — see its doc comment for the recorded NFC/NFD limitation this inherits.
pub(crate) fn validate_no_maintainer_key_id_collision(
    key_ids: &[String],
    key_id: &str,
) -> Result<()> {
    let folded = ascii_fold(key_id);
    for existing_id in key_ids {
        if existing_id != key_id && ascii_fold(existing_id) == folded {
            return Err(PrikkError::InvalidName(format!(
                "case-insensitive maintainer key id collision involving: {existing_id}"
            )));
        }
    }
    Ok(())
}

/// Load and validate the repository-local set of adopted MAINTAINER keys. Errors if no policy
/// snapshot has ever been appended — a repository with no adopted maintainer is a trust failure for
/// every publication, exactly as the old missing-`policy.toml` case was
/// (`PublicationTrustVerifier`'s `PRIKK-TRUST-POLICY-INVALID`).
pub fn load_maintainer_trust_policy(layout: &RepositoryLayout) -> Result<MaintainerTrustPolicy> {
    // 0.61.0 Series 2 part 2: **every reader of the trust set goes through the one derivation function** (`trust_chain::derive`): the root epoch plus the chain. With no
    // chain it is the legacy read, with its errors: the missing-policy arm below fires on "nothing adopted yet" -- a caller precondition, not damage (RFC 147 §2d; a
    // damaged snapshot has its own message in `trust_index.rs`). The parenthetical stays: a container truncated below its own header length replays empty and is
    // indistinguishable from never-adopted at this read, so the message must not claim otherwise.
    maintainer_trust_policy_of(layout, derive_trust_set(layout)?)
}

/// [`load_maintainer_trust_policy`] over a trust set already derived, with the same errors: a caller that also takes the cache key from
/// that set judges under the policy the key names (0.66.0 candidate fix 3, F1), and does not derive the set a second time.
///
/// # Errors
/// As [`load_maintainer_trust_policy`] past its derivation: no key adopted, or a policy file that was cut.
pub(crate) fn maintainer_trust_policy_of(
    layout: &RepositoryLayout,
    derived: crate::trust_chain::derive::DerivedTrust,
) -> Result<MaintainerTrustPolicy> {
    if !derived.configured {
        // 0.66.0 (Q6): a policy file that was cut reads as empty too; the bytes left in it say which of the two this is.
        let partial = derived.policy_tail.trailing_partial_bytes;
        if partial != 0 {
            return Err(PrikkError::Precondition(format!(
                "no adopted maintainer key can be read: the trust policy container holds {partial} byte(s) that are not a whole \
                 snapshot (the file was cut, or the first adoption was interrupted); run `prikk doctor --repair-tails`, which drops \
                 the partial bytes, then `prikk trust maintainer add --key-id <id> --public-key <hex>` with the key's original public key"
            )));
        }
        return Err(PrikkError::Precondition(
            "no maintainer key is adopted in this repository yet; run `prikk trust maintainer add --key-id <id> --public-key <hex>` \
             (a trust policy container that replays empty reads the same way -- run `prikk doctor` \
             if a key was adopted here before)"
                .to_string(),
        ));
    }
    Ok(retired::policy_of(layout, derived))
}

/// Whether `code` is one of the two findings about the trust chain (0.61.0): `PRIKK-TRUST-CHAIN-BROKEN` and `PRIKK-TRUST-TRANSITION-INVALID`.
#[must_use]
pub(crate) fn is_trust_chain_code(code: &str) -> bool {
    matches!(
        code,
        "PRIKK-TRUST-CHAIN-BROKEN" | "PRIKK-TRUST-TRANSITION-INVALID"
    )
}

/// Whether any maintainer key was ever adopted here (a policy snapshot exists, or the chain has a record), judged by the one derivation function. `false` is "never
/// configured": a normal state, not damage. A damaged policy or chain is an error.
///
/// # Errors
/// As [`load_maintainer_trust_policy`], less the missing-policy precondition.
pub(crate) fn trust_is_configured(layout: &RepositoryLayout) -> Result<bool> {
    Ok(derive_trust_set(layout)?.configured)
}

/// Load the trust policy for a read-only question ("what does this repository currently trust?"),
/// treating "no policy has ever been adopted" as a valid empty answer rather than
/// [`load_maintainer_trust_policy`]'s hard error. That error is correct for *publication* trust — a
/// Block/RefState needs a definitively trusted signer to be sealed at all — but `prikk trust
/// maintainer list`/`check` (RFC 138) must not refuse a fresh repository that has never adopted
/// anyone; that is exactly the case those commands are asked about most. A `RecognitionClaim`'s own
/// signature check has an identical requirement for an unrelated reason (design D3 rules a claim
/// never gates on trust, so a repository that has never adopted anyone must read every claim's
/// signer as simply not adopted) — both callers share this one definition.
///
/// **Relocated here from `recognition_claim.rs` (RFC 138 carried-defects C).** RFC 130's coupling
/// gate found that leaving it there, and having this module call it by its old address, closed a
/// `trust <-> recognition_claim` cycle that existed for no better reason than this function living
/// in the wrong place. Moving the definition removes the edge outright — `recognition_claim.rs`,
/// `tag_travel.rs`, and `seal_from_accepted.rs` all already depend on `trust` for other reasons and
/// now call this from here instead of from `recognition_claim`.
///
/// A genuinely damaged trust container still propagates its error unchanged — only the "nothing has
/// ever been adopted" case is treated as empty.
pub fn load_maintainer_trust_policy_or_empty(
    layout: &RepositoryLayout,
) -> Result<MaintainerTrustPolicy> {
    Ok(policy_or_empty_of(layout, derive_trust_set(layout)?))
}

/// **The adopted keys and the chain, from one derivation** (0.67.0 N1; the external architect's reply 083 §2): what `trust maintainer list`
/// prints. Two derivations could show the keys of the state before a trust change above the chain of the state after it, a `keys` and a `chain`
/// that never held together.
///
/// # Errors
/// As [`load_maintainer_trust_policy_or_empty`] and [`crate::trust_chain_view`]: the one derivation's.
pub fn maintainer_trust_listing(
    layout: &RepositoryLayout,
) -> Result<(MaintainerTrustPolicy, crate::TrustChainView)> {
    let derived = derive_trust_set(layout)?;
    let view = crate::trust_chain::view::view_of(layout, &derived);
    Ok((policy_or_empty_of(layout, derived), view))
}

fn policy_or_empty_of(
    layout: &RepositoryLayout,
    derived: crate::trust_chain::derive::DerivedTrust,
) -> MaintainerTrustPolicy {
    if derived.configured {
        retired::policy_of(layout, derived)
    } else {
        MaintainerTrustPolicy {
            keys: Vec::new(),
            retired: Vec::new(),
        }
    }
}

/// RFC 118 stage 3: the declared set of operations that gate on [`verify_signer_trusted`] -- one
/// variant per distinct publishing act, not one per call site (`Seal` covers both `seal.rs` call
/// sites: the ordinary path and the signer-backed recovery path for an already-matching WAL, since
/// both publish the same class of object under the same terms, just entering from a different
/// precondition). This is the single source `trust-threat-model.md`'s gated-operation list derives
/// from (`trust_gated_operations_binding_gate.rs`) -- adding a variant here without naming it in
/// that page fails the binding gate, and naming an operation in the page that has no variant here
/// fails it the other way. **This enum states which operations gate; it does not, and cannot, state
/// that every operation which *ought* to gate does** -- see the page's own note on that distinction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatedOperation {
    /// `prikk seal` (`crates/prikk-cli/src/seal.rs`), both the ordinary and signer-backed-recovery
    /// paths.
    Seal,
    /// `prikk merge` (`crates/prikk-store/src/merge_execute.rs::execute_merge`).
    Merge,
    /// `prikk sync build` (`crates/prikk-store/src/sync_negotiation/sender.rs::build_sync_artifact`).
    SyncBuild,
    /// `prikk sync seal` (`crates/prikk-store/src/seal_from_accepted.rs::seal_from_accepted_claim`).
    SyncSeal,
    /// `prikk sync adopt-tag` (`crates/prikk-store/src/tag_travel.rs::adopt_tag`).
    SyncAdoptTag,
    /// `prikk tag create` (`crates/prikk-cli/src/tag.rs`).
    TagCreate,
    /// `prikk branch create` (`crates/prikk-cli/src/branch.rs::run_create`).
    BranchCreate,
    /// `prikk branch close` (`crates/prikk-cli/src/branch.rs::run_close`).
    BranchClose,
    /// `prikk branch reopen` (`crates/prikk-cli/src/branch.rs::run_reopen`).
    BranchReopen,
    /// `prikk ref complete` (RFC 165 R4, `crates/prikk-store/src/ref_completion.rs::
    /// complete_ref_publication`) -- owner decision 2 (RFC 165 §6): any adopted maintainer key may
    /// complete another's interrupted publication, so this gates the *completing* signer, separate
    /// from [`verify_trusted_publication_envelope`]'s check of the *original* signer inside
    /// `plan_ref_completion`'s own condition (a).
    RefComplete,
    /// `prikk bundle import --adopt` (0.57.0 S1b, `bundle/adopt.rs`): the receiver signs the `RefUpdate`s that publish an adopted
    /// delivered branch, so its key is gated like every other publisher's.
    BundleAdopt,
}

/// Verify that the signer matches one of the repository-local trust policy's adopted keys.
///
/// `operation` is accepted, not read: every call site must name which operation it is performing
/// (RFC 118 stage 3 §3), which the compiler enforces since the parameter is required, but this
/// stage does not change any refusal message (out of scope, §5) -- an operation-aware message
/// (e.g. "tag create refused: signer not trusted") is a real, separate improvement, reported as a
/// follow-up rather than built here.
pub fn verify_signer_trusted(
    layout: &RepositoryLayout,
    signer: &impl MaintainerSigner,
    _operation: GatedOperation,
) -> Result<MaintainerTrustPolicy> {
    verify_key_identity_trusted(layout, signer.key_id(), Some(signer.public_key_bytes()))
}

/// The standing check of [`verify_signer_trusted`], over an identity instead of a signer: `key_id` must be among the adopted keys, and
/// -- when `public_key` is given -- must be the adopted one. `None` is for a read-only caller that has not opened the seed (`bundle
/// preview --adopt`, 0.58.0 B′b): it can know the id and read the adopted public key from the policy, but only the signer, which holds
/// the seed, can prove the id is its own; so `None` judges membership only, with the same sentence.
pub(crate) fn verify_key_identity_trusted(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: Option<[u8; 32]>,
) -> Result<MaintainerTrustPolicy> {
    let policy = load_maintainer_trust_policy(layout)?;
    // RFC 147 §2d: policy *membership*, tested before any signature is verified -- the exported key
    // id is simply not among the adopted ones. The public-key comparison below is a different
    // question and keeps `InvalidSignature`: there the id matched and the material did not.
    let Some(matched) = policy.find(key_id) else {
        // 0.68.0 Series 1d: `prikk trust maintainer add` for this key is refused when its key is bound to an id already (a public key is adopted under one id, ever), so the
        // sentence says what is true and the way that works. A signer whose key is adopted as another id signs as that id; a retired key is not adopted again.
        if let Some(sentence) = signer::bound_elsewhere_sentence(&policy, key_id, public_key) {
            return Err(PrikkError::Precondition(sentence));
        }
        // 0.60.0 J-3d (RFC 172 §2 item 3): the ids this repository does trust, so the way out is a choice the sentence shows.
        let adopted = if policy.keys.is_empty() {
            "no maintainer key is adopted here".to_string()
        } else {
            format!(
                "adopted here: {}",
                policy
                    .keys
                    .iter()
                    .map(|key| key.key_id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        return Err(PrikkError::Precondition(format!(
            "maintainer signer key id {key_id} is not trusted by policy; run `prikk trust maintainer \
             add` for it, or export a key id this repository already trusts ({adopted})"
        )));
    };
    if let Some(signer_public_key) = public_key {
        if signer_public_key != matched.public_key {
            return Err(PrikkError::InvalidSignature(format!(
                "maintainer signer public key does not match trusted key {}",
                matched.key_id
            )));
        }
    }
    Ok(policy)
}

/// **The MAINTAINER key ids an object's envelope records**, as recorded, in the order stored: the one
/// definition of `sealed_by` (0.57.0 step 3, S2). `bundle preview` reads it from the exported RefState,
/// `log --format json` from each Block -- the same function, so the two cannot differ in what "the
/// key ids a seal records" means.
///
/// **Recorded, not trusted.** This reads the envelope's own signature list and nothing else: not the
/// adopted policy, not whether a signature verifies. So it reads the same before and after
/// `trust maintainer remove` of a sealer (adoption is local, and a key can be removed after it
/// signed), which is the whole point -- a consumer asking "who sealed this" must not get a different
/// answer from a trust edit. Which of these signatures this repository trusts is a different question
/// (`verify`, and `bundle preview`'s `sealed_by_signatures`).
#[must_use]
pub fn recorded_maintainer_key_ids(envelope: &ObjectEnvelope) -> Vec<String> {
    envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
        .map(|signature| signature.key_id.clone())
        .collect()
}

/// Verify a publication envelope against the current repository-local trust policy. Returns the
/// adopted key id whose signature matched (DC-78 §D3), the first in canonical order: the sealer's
/// identity already lives inside the envelope's own signature, non-strippably — this is reporting that
/// fact, not new state.
///
/// **Every** MAINTAINER signature made by an adopted key is checked (RFC 156 Stage 1): one that does not
/// verify is `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`, even when another adopted signature does. A
/// signature by a key this repository has not adopted cannot be checked here and is not, by itself, an
/// issue — adoption is local, and a key can be removed after it signed.
pub fn verify_trusted_publication_envelope(
    policy: &MaintainerTrustPolicy,
    envelope: &ObjectEnvelope,
) -> std::result::Result<String, PublicationTrustIssue> {
    verify_trusted_publication_envelope_with_outcomes(policy, envelope).0
}

/// [`verify_trusted_publication_envelope`]'s verdict **and** every MAINTAINER signature's own outcome,
/// from one pass: each adopted signature is verified once and the result serves both (0.57.0 step 3, S3:
/// `verify`'s per-block `sealed_by_signatures` costs no second Ed25519 verification). The verdict is
/// unchanged: any adopted signature that does not verify is `INVALID-SIGNATURE` (the first, in the
/// envelope's order), else the first one that does is the trusted key, else `UNTRUSTED`.
pub fn verify_trusted_publication_envelope_with_outcomes(
    policy: &MaintainerTrustPolicy,
    envelope: &ObjectEnvelope,
) -> (
    std::result::Result<String, PublicationTrustIssue>,
    Vec<(String, PublicationSignatureOutcome)>,
) {
    let object_id = envelope.object_id();
    let mut outcomes = Vec::new();
    let mut trusted: Option<String> = None;
    let mut first_invalid: Option<(String, PrikkError)> = None;
    for signature in envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
    {
        let outcome = if policy.counting_key(envelope, &signature.key_id).is_none() {
            PublicationSignatureOutcome::Unverifiable
        } else {
            match verify_trusted_signature(policy, envelope, signature, object_id) {
                Ok(()) => {
                    if trusted.is_none() {
                        trusted = Some(signature.key_id.clone());
                    }
                    PublicationSignatureOutcome::Sound
                }
                Err(err) => {
                    if first_invalid.is_none() {
                        first_invalid = Some((signature.key_id.clone(), err));
                    }
                    PublicationSignatureOutcome::Invalid
                }
            }
        };
        outcomes.push((signature.key_id.clone(), outcome));
    }
    if let Some((key_id, err)) = first_invalid {
        let issue = PublicationTrustIssue::about(
            "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE",
            format!(
                "{} {} carries a MAINTAINER signature by adopted key {} that does not \
                 verify: {err}",
                envelope.object_type, object_id, key_id
            ),
            PublicationTrustSubject {
                object_type: envelope.object_type,
                object_id,
                findings: vec![PublicationTrustFinding {
                    key_id: Some(key_id),
                    outcome: PublicationSignatureOutcome::Invalid.as_str(),
                }],
            },
        );
        return (Err(issue), outcomes);
    }
    let verdict = trusted.ok_or_else(|| {
        // Every MAINTAINER signature here is by a key this repository has not adopted (an adopted one
        // either verified, which made it trusted, or failed, returned above as invalid): one
        // `unverifiable` finding each, or one `unsigned` finding when there is none.
        let mut findings: Vec<PublicationTrustFinding> = outcomes
            .iter()
            .map(|(key_id, outcome)| PublicationTrustFinding {
                key_id: Some(key_id.clone()),
                outcome: outcome.as_str(),
            })
            .collect();
        if findings.is_empty() {
            findings.push(PublicationTrustFinding {
                key_id: None,
                outcome: "unsigned",
            });
        }
        PublicationTrustIssue::about(
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED",
            format!(
                "{} {} has no trusted MAINTAINER signature",
                envelope.object_type, object_id
            ),
            PublicationTrustSubject {
                object_type: envelope.object_type,
                object_id,
                findings,
            },
        )
    });
    (verdict, outcomes)
}

/// 0.56.0 step F: turn [`verify_trusted_publication_envelope`]'s own verdict into an admission
/// decision for an importer (stikk 023 part 6). `PRIKK-TRUST-PUBLICATION-UNTRUSTED` (no adopted
/// key signed at all) is left exactly as every importer already treats it today -- `Ok(())`, so a
/// sealer this repository has not adopted still imports, unchanged. Only
/// `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE` -- a signature naming an adopted key id that does
/// not verify against it -- becomes a hard refusal: a forgery, or another maintainer using the
/// same key id. Classified by `PublicationTrustIssue::code`, never by matching its own message
/// text, the same discipline `check_signatures` (`archive/verify.rs`) already follows for the
/// identical two codes.
///
/// **One shared check, not a new copy:** every caller (`bundle::import_bundle`,
/// `archive::import::land_one_ref`, `archive::import`'s own fail-fast gate) calls this directly,
/// rather than re-deriving the `issue.code` match at its own call site.
///
/// **0.56.0 F2 item 2** (review `.git-exclude/reviewed/0.56.0-step-3-f-review-v1.md`, "F2 item
/// 2"): the message named two possible causes -- a forgery, or another maintainer using the same
/// key id -- but gave no route out for the second, entirely legitimate one. Two independent,
/// pre-0.45.0 "legacy" installations that both happen to default to the shared maintainer key id
/// `"maintainer"` now correctly refuse here at import instead of importing cleanly and failing a
/// later `verify` -- right, but a dead end without a route. The route added below mirrors
/// `add_trusted_maintainer`'s own TOFU-collision refusal verbatim (same function below, "already
/// adopted with a different public key"): the *sending* maintainer signs under a distinct key id
/// next time (a key made by the new-key route, `crate::new_key_route`, pointed at by `PRIKK_MAINTAINER_SEED_FILE`; 0.68.0 Series 1e part 0: not the same seed under
/// another `PRIKK_MAINTAINER_KEY_ID`, which the sender's own repository refuses where its key is adopted under the old id), and the *receiving* repository adopts that
/// distinct id with `prikk trust maintainer add --key-id <that id> --public-key <its public key>`. Walked end to end by `distinct_default_key_ids.rs::control7_…`.
pub fn refuse_forged_publication_signature(
    command: &'static str,
    policy: &MaintainerTrustPolicy,
    envelope: &ObjectEnvelope,
) -> Result<()> {
    match verify_trusted_publication_envelope(policy, envelope) {
        Ok(_) => Ok(()),
        Err(issue) if issue.code == "PRIKK-TRUST-PUBLICATION-UNTRUSTED" => Ok(()),
        Err(issue) => Err(PrikkError::ForgedPublicationSignature {
            command,
            message: format!(
                "{} -- a forgery, or another maintainer using the same key id; if it is the \
                 latter, that maintainer should sign under a distinct id next time -- a key made \
                 by `{}` has one (point PRIKK_MAINTAINER_SEED_FILE at it) -- and you adopt it \
                 under that id with \
                 `prikk trust maintainer add --key-id <that id> --public-key <its public key>`; \
                 refusing before admitting it",
                issue.message,
                new_key_command(NewKeyRole::Maintainer)
            ),
        }),
    }
}

/// 0.56.0 step F: this envelope's own per-MAINTAINER-signature publication-trust classification,
/// one entry per signature, in the envelope's own signature order -- `sound` (adopted, verifies),
/// `unverifiable` (not adopted by this repository at all), or `invalid` (adopted, but does not
/// verify -- a forgery, or another maintainer using the same key id). `bundle preview`'s own
/// `sealed_by_signatures` needs each signature's own outcome; `verify_trusted_publication_envelope`'s
/// own aggregate answer only ever says whether *some* signature is trusted, or names the first
/// failure, which collapses several sealers into one verdict. Reuses `verify_trusted_signature`,
/// the identical per-signature Ed25519 check `verify_trusted_publication_envelope` and
/// `crate::recognition_claim::verify_claim_signature` already call, rather than a third copy of
/// that logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PublicationSignatureOutcome {
    /// Adopted, and verifies.
    Sound,
    /// Adopted, but does not verify -- a forgery, or another maintainer using the same key id.
    Invalid,
    /// Not adopted by this repository at all; not checked.
    Unverifiable,
}

impl PublicationSignatureOutcome {
    /// Stable, lowercase label -- `bundle preview --format json`'s own wire value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Invalid => "invalid",
            Self::Unverifiable => "unverifiable",
        }
    }
}

/// Every MAINTAINER signature on `envelope`, classified by [`PublicationSignatureOutcome`].
#[must_use]
pub fn classify_publication_signatures(
    policy: &MaintainerTrustPolicy,
    envelope: &ObjectEnvelope,
) -> Vec<(String, PublicationSignatureOutcome)> {
    let object_id = envelope.object_id();
    envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
        .map(|signature| {
            let outcome = if policy.counting_key(envelope, &signature.key_id).is_none() {
                PublicationSignatureOutcome::Unverifiable
            } else {
                match verify_trusted_signature(policy, envelope, signature, object_id) {
                    Ok(()) => PublicationSignatureOutcome::Sound,
                    Err(_) => PublicationSignatureOutcome::Invalid,
                }
            };
            (signature.key_id.clone(), outcome)
        })
        .collect()
}

/// 0.56.0 step 3i: a carried maintainer key's classification against the *receiving* repository's
/// own adopted trust policy -- never the archive's own carried policy
/// (`archive::verify::verify_archive` keeps reporting *"internally consistent"*, never
/// *"trusted"*; this is the receiver-side join that module's own doc comment says belongs outside
/// it). The planeter letter's fourth case ("carried, not checked against a repository" -- outside
/// any repository, so there is no policy at all) has no counterpart here and is decided at the CLI
/// layer before this is ever called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CarriedKeyRepositoryStatus {
    /// No entry under this key id in the receiving repository's adopted policy.
    NotAdopted,
    /// An entry under this key id, with the identical public key.
    Adopted,
    /// An entry under this key id, with a *different* public key -- the same key id adopted here
    /// under different key material.
    Conflicts,
}

impl CarriedKeyRepositoryStatus {
    /// Stable, lowercase label -- the planeter letter's own fixed `status` string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotAdopted => "carried, not adopted",
            Self::Adopted => "adopted",
            Self::Conflicts => "carried, conflicts with an adopted key",
        }
    }
}

/// Classify one carried key id/public key (as `archive::verify::CarriedMaintainerKeySummary`
/// already holds them, lowercase hex) against `policy`. Reuses the identical `policy.find` +
/// public-key comparison shape `add_trusted_maintainer`'s own TOFU-collision check already uses
/// (this function's own doc, "already adopted with a different public key") -- not a new
/// comparison mechanism. Re-encodes the adopted key's raw bytes with the same `prikk_hash::to_hex`
/// archive verification already uses, rather than decoding `public_key_hex` back to bytes, so the
/// one comparison this function makes stays in one representation.
#[must_use]
pub fn classify_carried_key_against_repository(
    policy: &MaintainerTrustPolicy,
    key_id: &str,
    public_key_hex: &str,
) -> CarriedKeyRepositoryStatus {
    match policy.find(key_id) {
        None => CarriedKeyRepositoryStatus::NotAdopted,
        Some(existing) if prikk_hash::to_hex(&existing.public_key) == public_key_hex => {
            CarriedKeyRepositoryStatus::Adopted
        }
        Some(_) => CarriedKeyRepositoryStatus::Conflicts,
    }
}

pub(crate) fn verify_trusted_signature(
    policy: &MaintainerTrustPolicy,
    envelope: &ObjectEnvelope,
    signature: &Signature,
    object_id: prikk_object::ObjectId,
) -> Result<()> {
    if signature.algorithm != SignatureAlgorithm::Ed25519 {
        return Err(PrikkError::InvalidSignature(
            "publication signature is not Ed25519".to_string(),
        ));
    }
    if signature.signer_role != SignerRole::Maintainer {
        return Err(PrikkError::InvalidSignature(
            "publication signature role is not MAINTAINER".to_string(),
        ));
    }
    // O(adopted keys) string comparisons to find which key this signature claims, then at most one
    // Ed25519 verification (DC-78 §D7.4) — never one verification per adopted key.
    let Some(public_key) = policy.counting_key(envelope, &signature.key_id) else {
        return Err(PrikkError::InvalidSignature(
            "publication signature key id is not trusted".to_string(),
        ));
    };
    let preimage = Signature::signed_bytes(
        SignatureAlgorithm::Ed25519,
        envelope.object_type,
        object_id,
        SignerRole::Maintainer,
        &signature.key_id,
    )?;
    verify_ed25519(&public_key, &preimage, &signature.signature_bytes)
}

pub(crate) fn decode_public_key_hex(hex: &str) -> Result<[u8; ED25519_KEY_LEN]> {
    if let Some(problem) = self::rules::public_key_hex_problem(hex) {
        return Err(PrikkError::MalformedData(format!(
            "maintainer public key {problem}"
        )));
    }
    let mut out = [0_u8; ED25519_KEY_LEN];
    for (slot, pair) in out.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
        let hi =
            hex_value(pair.first().copied().ok_or_else(|| {
                PrikkError::MalformedData("truncated public key hex".to_string())
            })?)?;
        let lo =
            hex_value(pair.get(1).copied().ok_or_else(|| {
                PrikkError::MalformedData("truncated public key hex".to_string())
            })?)?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_value(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(PrikkError::MalformedData(
            "maintainer public key must use lowercase hex".to_string(),
        )),
    }
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); the
// test that injects a directory sync carries its own narrower gate.
#[cfg(test)]
mod tests;
