//! **What a retired AUTHOR key does** (RFC 175 §3; 0.72.0 Series 3), the reading side: the judge of a patch's outcome and the refusal of the commands that author. The retirement itself (`prikk trust
//! author retire`, its plan and its record) is [`crate::trust_retirement`]'s, which takes the locks and writes; this module reads the chain only.
//!
//! The retirement is **one record of the trust chain** (`TransitionAction::RetireAuthor`: the id, the point, the reason), written unsigned, in a repository of **format 12** only. It reads no seed
//! and it **refuses nothing but the key's own use**: from the record on, `commit` and `rollback-draft` refuse to sign with the key (before the first write), and a patch under the key that
//! was **not on a local branch when the record was written** reads `retired` where it would read `sound` (`show`, `status`, `sync pending`). `invalid` and `unverifiable` stay as they are,
//! `verify` prints nothing for it, and there is no un-retire.
//!
//! **What *on a local branch* means:** the patches a block under the point's tips names (`TrustPoint`: every local ref's tip, closed branches and tags included, never `remotes/`).
//! **A patch no held block names** (queued, pending) is not on a branch whatever the point is, so **its outcome needs no walk**; only a patch a held block names asks the point, and the
//! point's walk (one pass over the blocks under the tips, reading no patch) is done at most once for one judge.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReadSnapshot;
use crate::trust_chain::derive::{RetiredAuthor, derive_trust_set};
use crate::trust_chain::point_reach::patches_named_under;

/// What a caller knows about where a patch stands, which decides whether the point is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// **No held block names the patch** (it is queued, pending, or held and claimed by nothing): it was on no branch.
    NamedByNoBlock,
    /// A held block may name it (sealed, or not known): the point decides.
    MayBeNamedByABlock,
}

/// The author keys this repository retired, and the point each one's work stays `sound` under. **Read once** (one derivation of the trust chain) and kept for as many patches as the
/// caller judges; the point's walk is done on the first patch that needs it and kept.
pub(crate) struct RetirementJudge<'a> {
    layout: &'a RepositoryLayout,
    retired: Vec<RetiredAuthor>,
    on_a_branch: RefCell<BTreeMap<u64, BTreeSet<ObjectId>>>,
}

impl<'a> RetirementJudge<'a> {
    /// Read what is retired. **A repository of a format below 12 retires nothing and reads nothing** (no chain is derived), so every judgement there is a plain `false`.
    ///
    /// # Errors
    /// The trust chain's own errors (a container that cannot be read, a defective chain), which fail closed as every reader of the chain does.
    pub(crate) fn open(layout: &'a RepositoryLayout) -> Result<Self> {
        let retired = if layout.format().admits_author_retirement() {
            derive_trust_set(layout)?.retired_authors
        } else {
            Vec::new()
        };
        Ok(Self {
            layout,
            retired,
            on_a_branch: RefCell::new(BTreeMap::new()),
        })
    }

    /// Whether any AUTHOR key is retired here.
    pub(crate) fn any_retired(&self) -> bool {
        !self.retired.is_empty()
    }

    /// The record that retired `key_id`, if one did.
    pub(crate) fn retirement_of(&self, key_id: &str) -> Option<&RetiredAuthor> {
        self.retired.iter().find(|gone| gone.key_id == key_id)
    }

    /// Whether the patch `patch_id` signed by `key_id` reads `retired`: the key is retired and the patch was not on a local branch at its point.
    ///
    /// # Errors
    /// An object read that fails.
    pub(crate) fn reads_retired(
        &self,
        key_id: &str,
        patch_id: ObjectId,
        standing: Standing,
    ) -> Result<bool> {
        let Some(gone) = self.retirement_of(key_id) else {
            return Ok(false);
        };
        if standing == Standing::NamedByNoBlock {
            return Ok(true);
        }
        let mut walked = self.on_a_branch.borrow_mut();
        if let std::collections::btree_map::Entry::Vacant(slot) = walked.entry(gone.seq) {
            let store = ObjectReadSnapshot::open(self.layout)?;
            slot.insert(patches_named_under(&store, &gone.point)?);
        }
        Ok(walked
            .get(&gone.seq)
            .is_some_and(|reached| !reached.contains(&patch_id)))
    }
}

/// **Whether `key_id` is retired here, and why** (`key status --role author`, `trust author list`, the refusal of `commit` and `rollback-draft`): `None` for a key that is not retired and
/// for a repository of a format below 12.
///
/// # Errors
/// The trust chain's own errors.
pub fn author_key_retirement(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<Option<AuthorKeyRetirement>> {
    let judge = RetirementJudge::open(layout)?;
    Ok(judge.retirement_of(key_id).map(|gone| AuthorKeyRetirement {
        key_id: gone.key_id.clone(),
        seq: gone.seq,
        reason: gone.reason.clone(),
    }))
}

/// A retired AUTHOR key.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthorKeyRetirement {
    /// The id.
    pub key_id: String,
    /// The chain record that retired it.
    pub seq: u64,
    /// Why, as the maintainer wrote it.
    pub reason: Option<String>,
}

/// The `refusal-v1` id of a writer that refuses to sign with a retired AUTHOR key.
pub const AUTHOR_KEY_RETIRED_REFUSAL: &str = "author-key-retired";

/// **Every command that authors refuses a key retired here, before it writes anything** (`commit` and `rollback-draft`, under the active lock, in the store and so for every caller of
/// the library). `Ok` for a key that is not retired and for a repository of a format below 12.
///
/// # Errors
/// A [`PrikkError::Refusal`] with the id [`AUTHOR_KEY_RETIRED_REFUSAL`] naming the key; the trust chain's own errors.
pub(crate) fn refuse_a_retired_author_key(layout: &RepositoryLayout, key_id: &str) -> Result<()> {
    if !layout.format().admits_author_retirement() {
        return Ok(());
    }
    if author_key_retirement(layout, key_id)?.is_some() {
        return Err(PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named {
                id: AUTHOR_KEY_RETIRED_REFUSAL,
            },
            message: format!(
                "author key {key_id} was retired in this repository, so it will not sign here. Nothing was written"
            ),
        });
    }
    Ok(())
}
