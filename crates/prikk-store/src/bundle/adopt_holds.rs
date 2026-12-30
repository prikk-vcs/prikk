//! **An advance never leaves out work** (0.73.0 step 1, part 1; RFC 176 §5, RFC 175 §6). `bundle import --adopt` moves a branch only to a tip whose Block holds, **through any parent**,
//! the branch's own Block and **every Block the delivered chain had on the way**. `bundle preview --adopt` says the same, because it asks the same decision.
//!
//! **Not *each step holds the step before*.** A history that left work out once and got it back by a merge is sound and is taken: the question is asked of the tip, over the whole chain
//! the delivery advances by, and a later state that holds what an earlier one left out answers it. A delivery need not carry the Block it leaves out: the walk starts at the tip and
//! reads only what lies behind it, so a Block that is not behind the tip is never read, and the refusal is this one, not *missing Block*.
//!
//! **One walk from the tip, each Block read at most once**, and it stops as soon as every Block asked about has been met. A branch **created** by an import has nothing to leave out
//! (its caller does not ask), and a state that keeps its Block (`close`, `reopen`) names a Block the tip holds.

use std::collections::BTreeSet;

use prikk_error::Result;
use prikk_object::ObjectId;

use crate::object_store::ObjectReader;

/// The first Block the delivery leaves out.
pub(super) struct LeftOut {
    /// The Block.
    pub(super) block: ObjectId,
    /// Whether it is this branch's own (where the branch is here), and not one the sender's branch had on the way.
    pub(super) is_the_branchs_own: bool,
}

/// The first of the branch's own Block and then the delivered chain's Blocks, oldest first, that `tip_block` does not hold; `None` where it holds them all.
pub(super) fn first_left_out<R: ObjectReader>(
    reader: &R,
    tip_block: ObjectId,
    branch_block: ObjectId,
    chain_blocks: impl IntoIterator<Item = ObjectId>,
) -> Result<Option<LeftOut>> {
    let mut had = vec![branch_block];
    had.extend(chain_blocks);
    let mut left: BTreeSet<ObjectId> = had.iter().copied().collect();
    let mut seen = BTreeSet::new();
    crate::history_gate::walk_ancestors(
        reader,
        tip_block,
        |block| {
            left.remove(&block);
            !left.is_empty() && seen.insert(block)
        },
        |_, _, _| {},
    )?;
    Ok(had
        .into_iter()
        .find(|block| left.contains(block))
        .map(|block| LeftOut {
            block,
            is_the_branchs_own: block == branch_block,
        }))
}

/// **The decision's question**: `Some(reason)` where the delivery's tip leaves out the branch's own Block or one the chain had on the way. `own_block` is the Block of the branch's tip (`None`: a
/// branch created here has nothing to leave out), `tip` the delivered tip's RefState and its Block, `chain` the Blocks of the states the delivery brings, and `names` the branch's name and the
/// received pointer's. Both the adoption by the chain and the one by a state of the receiver's own (`adopt_meet`) ask it.
pub(super) fn refusal<R: ObjectReader>(
    reader: &R,
    has_own_key: bool,
    own_block: Option<ObjectId>,
    tip: (ObjectId, ObjectId),
    chain: impl IntoIterator<Item = ObjectId>,
    names: (&str, &str),
) -> Result<Option<String>> {
    let Some(own_block) = own_block else {
        return Ok(None);
    };
    let Some(left_out) = first_left_out(reader, tip.1, own_block, chain)? else {
        return Ok(None);
    };
    let bring_in = super::adopt::bring_in_sentence(has_own_key, names.0, names.1, tip.0);
    Ok(Some(kept_sentence(&left_out, names.0, names.1, &bring_in)))
}

/// [`refusal`] for the advance of an existing branch: `chain` is the Blocks of the states after the branch's tip, oldest first; the last is the tip's. `None` for an empty advance.
pub(super) fn refusal_of_advance<R: ObjectReader>(
    reader: &R,
    has_own_key: bool,
    own_block: Option<ObjectId>,
    (tip_state, chain): (ObjectId, impl Iterator<Item = ObjectId> + Clone),
    names: (&str, &str),
) -> Result<Option<String>> {
    let Some(tip_block) = chain.clone().last() else {
        return Ok(None);
    };
    refusal(
        reader,
        has_own_key,
        own_block,
        (tip_state, tip_block),
        chain,
        names,
    )
}

/// The sentence of the refusal: that the delivery leaves out work, which Block is the first it lacks, and who acts, with the command. `bring_in` is the sentence for a delivery that does not
/// extend the branch (it names `merge` for a repository that has a key, and who can act for one that has none).
pub(super) fn kept_sentence(
    left_out: &LeftOut,
    origin_ref_name: &str,
    received_ref_name: &str,
    bring_in: &str,
) -> String {
    let block = left_out.block;
    if left_out.is_the_branchs_own {
        format!(
            "this delivery leaves out work of {origin_ref_name}: block {block}, where {origin_ref_name} is here, is not in its history, and moving the branch would drop that work; the history is \
             kept as {received_ref_name}. {bring_in}"
        )
    } else {
        format!(
            "this delivery leaves out block {block}, which {origin_ref_name} held on the sender's side before, and moving the branch would drop that work; the history is kept as \
             {received_ref_name}. The sender merges that block back into {origin_ref_name} and sends the branch again"
        )
    }
}
