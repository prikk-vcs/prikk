//! `sync unaccept`'s rule, in the store (0.72.0): **exactly the patches named, or nothing**.
//!
//! Each control below can fail: the comment on it says what its failing looks like. The claims are made by the test's own hand, so a patch can be in two of them and a claim can
//! build on another (a shape `sync build` makes only from particular histories).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use prikk_error::Result;
use prikk_object::ObjectId;

use super::{UnacceptOutcome, UnacceptRefusal, WhyNeeded, unaccept_patches};
use crate::MaintainerSigner;
use crate::patch_exchange::exchange_test_support::{
    author_signer, maintainer_signer, public_key_hex, signed_author_patch_envelope,
    signed_blob_envelope, signed_claim_envelope_with_parents,
};
use crate::patch_set_digest::patch_ids_pending;
use crate::test_gates::test_support::unique_temp_dir;
use crate::{
    FileObjectStore, FormatTarget, ObjectWriter, RepositoryLayout, add_trusted_maintainer,
    upgrade_repository_format_in_to,
};

fn block(byte: u8) -> ObjectId {
    ObjectId::from_bytes([byte; 32])
}

struct Fixture {
    root: std::path::PathBuf,
    layout: RepositoryLayout,
    objects: FileObjectStore,
    signer: crate::Ed25519MaintainerSigner,
    author: crate::Ed25519AuthorSigner,
    next: u8,
}

impl Fixture {
    /// A repository of format 12 with nothing accepted.
    fn new(tag: &str) -> Result<Self> {
        let root = unique_temp_dir(tag);
        RepositoryLayout::init(root.clone())?;
        upgrade_repository_format_in_to(root.clone(), FormatTarget::Twelve, |_| Ok(()), |_| Ok(()))
            .expect("upgrade to 12");
        let layout = RepositoryLayout::open(root.clone())?;
        let signer = maintainer_signer(0x31)?;
        add_trusted_maintainer(&layout, signer.key_id(), &public_key_hex(&signer))?;
        Ok(Self {
            objects: FileObjectStore::new(layout.clone()),
            layout,
            root,
            signer,
            author: author_signer(0x32)?,
            next: 0x40,
        })
    }

    fn patch(&mut self, name: &str) -> Result<ObjectId> {
        self.next += 1;
        let blob = self
            .objects
            .write_object(&signed_blob_envelope(format!("{name}\n").as_bytes())?)?;
        self.objects.write_object(&signed_author_patch_envelope(
            &self.author,
            name,
            self.next,
            blob,
        )?)
    }

    fn claim(
        &mut self,
        block_id: ObjectId,
        patches: &[ObjectId],
        parents: &[ObjectId],
    ) -> Result<ObjectId> {
        self.objects
            .write_object(&signed_claim_envelope_with_parents(
                &self.signer,
                block_id,
                patches.to_vec(),
                parents.to_vec(),
            )?)
    }

    fn log_bytes(&self) -> Vec<u8> {
        std::fs::read(self.layout.unaccepted_log_path()).expect("the log is there at 12")
    }

    fn done(&self, ids: &[ObjectId]) -> super::UnacceptDone {
        match unaccept_patches(&self.layout, ids).expect("no error") {
            UnacceptOutcome::Done(done) => done,
            UnacceptOutcome::Refused(refusal) => panic!("refused: {refusal:?}"),
        }
    }

    fn refused(&self, ids: &[ObjectId]) -> UnacceptRefusal {
        let before = self.log_bytes();
        let outcome = unaccept_patches(&self.layout, ids).expect("no error");
        assert_eq!(self.log_bytes(), before, "a refusal writes nothing");
        match outcome {
            UnacceptOutcome::Refused(refusal) => refusal,
            UnacceptOutcome::Done(done) => panic!("not refused: {done:?}"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn sorted(mut ids: Vec<ObjectId>) -> Vec<ObjectId> {
    ids.sort_unstable();
    ids
}

/// **One of three claims**: naming the patch of one claim takes back that claim and no other. Fails if the other claims' patches stop being pending, or the one named stays.
#[test]
fn one_of_three_claims_is_taken_back_and_the_others_stay() -> Result<()> {
    let mut f = Fixture::new("unaccept-one-of-three")?;
    let (p1, p2, p3) = (f.patch("one")?, f.patch("two")?, f.patch("three")?);
    f.claim(block(0xA1), &[p1], &[])?;
    f.claim(block(0xA2), &[p2], &[])?;
    f.claim(block(0xA3), &[p3], &[])?;
    let done = f.done(&[p2]);
    assert_eq!(done.patch_ids, vec![p2]);
    assert_eq!(done.claim_ids.len(), 1);
    assert_eq!(patch_ids_pending(&f.layout)?, sorted(vec![p1, p3]));
    Ok(())
}

/// **A patch in two claims** (made by this test's hand): naming a patch of the first claim alone is refused, because taking back the first claim would leave the second naming a
/// patch that is no longer accepted; the reasons are *same claim* (the first claim's other patch) and *another claim* (the second claim's other patch), and **nothing is written**.
/// Naming all three works and takes back both claims. Fails if the refusal misses either patch or writes, or if the full set leaves a claim pending.
#[test]
fn a_patch_in_two_claims_takes_both_claims_with_it_or_nothing() -> Result<()> {
    let mut f = Fixture::new("unaccept-two-claims")?;
    let (p1, p2, p3, p4) = (
        f.patch("one")?,
        f.patch("two")?,
        f.patch("three")?,
        f.patch("four")?,
    );
    let a = f.claim(block(0xA1), &[p1, p2], &[])?;
    let b = f.claim(block(0xA2), &[p2, p3], &[])?;
    f.claim(block(0xA3), &[p4], &[])?;
    let UnacceptRefusal::Incomplete { named, missing } = f.refused(&[p1]) else {
        panic!("expected an incomplete refusal");
    };
    assert_eq!(named, vec![p1]);
    let why: std::collections::BTreeMap<_, _> = missing
        .iter()
        .map(|m| (m.patch_id, (m.why, m.claim_id)))
        .collect();
    assert_eq!(why.len(), 2, "{missing:?}");
    assert_eq!(why[&p2], (WhyNeeded::SameClaim, a));
    assert_eq!(why[&p3], (WhyNeeded::AnotherClaim, b));
    let done = f.done(&[p1, p2, p3]);
    assert_eq!(done.patch_ids, sorted(vec![p1, p2, p3]));
    assert_eq!(done.claim_ids, sorted(vec![a, b]));
    assert_eq!(patch_ids_pending(&f.layout)?, vec![p4]);
    Ok(())
}

/// **Work that builds on it**: a pending claim whose parent block is the named claim's block goes with it, and so does a claim that builds on *that* one (transitively). Fails if
/// the taking back leaves the later work pending on top of nothing.
#[test]
fn a_claim_that_builds_on_it_goes_with_it_and_so_does_the_one_building_on_that() -> Result<()> {
    let mut f = Fixture::new("unaccept-builds-on")?;
    let (p1, p2, p3, p4) = (
        f.patch("one")?,
        f.patch("two")?,
        f.patch("three")?,
        f.patch("four")?,
    );
    f.claim(block(0xB1), &[p1], &[block(0xB0)])?;
    f.claim(block(0xB2), &[p2], &[block(0xB1)])?;
    f.claim(block(0xB3), &[p3], &[block(0xB2)])?;
    f.claim(block(0xC1), &[p4], &[block(0xB0)])?;
    let UnacceptRefusal::Incomplete { missing, .. } = f.refused(&[p1]) else {
        panic!("expected an incomplete refusal");
    };
    let needed: Vec<ObjectId> = missing.iter().map(|m| m.patch_id).collect();
    assert_eq!(needed, sorted(vec![p2, p3]));
    assert!(missing.iter().all(|m| m.why == WhyNeeded::BuildsOn));
    // The leaf alone is fine; then its parent; the unrelated claim never moves.
    f.done(&[p3]);
    assert_eq!(patch_ids_pending(&f.layout)?, sorted(vec![p1, p2, p4]));
    f.done(&[p1, p2]);
    assert_eq!(patch_ids_pending(&f.layout)?, vec![p4]);
    Ok(())
}

/// **Taken back already counts as named; all of them taken back is nothing to do**, and writes nothing. Fails if a repeat appends a record or refuses.
#[test]
fn what_is_taken_back_already_counts_as_named_and_a_repeat_writes_nothing() -> Result<()> {
    let mut f = Fixture::new("unaccept-repeat")?;
    let (p1, p2) = (f.patch("one")?, f.patch("two")?);
    f.claim(block(0xA1), &[p1], &[])?;
    f.claim(block(0xA2), &[p2], &[block(0xA1)])?;
    f.done(&[p1, p2]);
    let before = f.log_bytes();
    let again = f.done(&[p1, p2]);
    assert!(again.patch_ids.is_empty() && again.claim_ids.is_empty());
    assert_eq!(again.already_taken_back, sorted(vec![p1, p2]));
    assert_eq!(f.log_bytes(), before);
    Ok(())
}

/// **Naming one taken back and one not**: the taken-back one counts as named, so the rule is judged on the whole. Fails if the already-taken-back id is refused as unknown.
#[test]
fn an_id_taken_back_before_goes_along_with_one_that_is_not() -> Result<()> {
    let mut f = Fixture::new("unaccept-mixed")?;
    let (p1, p2) = (f.patch("one")?, f.patch("two")?);
    f.claim(block(0xA1), &[p1], &[])?;
    f.claim(block(0xA2), &[p2], &[])?;
    f.done(&[p1]);
    let done = f.done(&[p1, p2]);
    assert_eq!(done.patch_ids, vec![p2]);
    assert_eq!(done.already_taken_back, vec![p1]);
    Ok(())
}

/// **An id that is no accepted patch** is refused naming it, and a refusal over several ids lists all of them. Fails if it is ignored.
#[test]
fn an_id_that_is_no_accepted_patch_is_refused() -> Result<()> {
    let mut f = Fixture::new("unaccept-unknown")?;
    let p1 = f.patch("one")?;
    f.claim(block(0xA1), &[p1], &[])?;
    let nothing = block(0x99);
    assert_eq!(
        f.refused(&[p1, nothing]),
        UnacceptRefusal::NotAccepted(vec![nothing])
    );
    // a patch held and named by no claim is not accepted either
    let unclaimed = f.patch("unclaimed")?;
    assert_eq!(
        f.refused(&[unclaimed]),
        UnacceptRefusal::NotAccepted(vec![unclaimed])
    );
    Ok(())
}

/// **A log that cannot be read refuses before anything is decided**, and a log that ends in an incomplete record names `--repair-tails`. Fails if either reads as "nothing taken back".
#[test]
fn a_log_that_does_not_read_refuses_and_names_the_way_out() -> Result<()> {
    let mut f = Fixture::new("unaccept-bad-log")?;
    let p1 = f.patch("one")?;
    let p2 = f.patch("two")?;
    f.claim(block(0xA1), &[p1], &[])?;
    f.claim(block(0xA2), &[p2], &[])?;
    f.done(&[p1]);
    let good = f.log_bytes();
    // a tail
    let mut torn = good.clone();
    torn.extend_from_slice(&good[..5]);
    std::fs::write(f.layout.unaccepted_log_path(), &torn).unwrap();
    let said = unaccept_patches(&f.layout, &[p2]).unwrap_err().to_string();
    assert!(said.contains("prikk doctor --repair-tails"), "{said}");
    // damage inside: the first record's bytes changed, with more after it
    let mut damaged = good.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0xFF;
    damaged.extend_from_slice(&good);
    std::fs::write(f.layout.unaccepted_log_path(), &damaged).unwrap();
    let said = unaccept_patches(&f.layout, &[p2]).unwrap_err().to_string();
    assert!(said.contains("prikk doctor --unaccept-all"), "{said}");
    // missing
    std::fs::remove_file(f.layout.unaccepted_log_path()).unwrap();
    let said = unaccept_patches(&f.layout, &[p2]).unwrap_err().to_string();
    assert!(
        said.contains("is missing") && said.contains("prikk doctor --unaccept-all"),
        "{said}"
    );
    assert!(
        patch_ids_pending(&f.layout).is_err(),
        "the pending list refuses too"
    );
    Ok(())
}

// ---- more claims than one record holds -------------------------------------------------------------

/// **`sync unaccept` is one record, all or nothing, and over what one record holds it refuses before it writes.** The writer's limit is lowered to 2; three claims are named; the log is
/// byte for byte as it was, all three are still pending, and at the real limit the same call works. Fails if it writes a part (two records) or a record the reader would refuse.
#[test]
fn unaccept_over_what_one_record_holds_refuses_before_it_writes() -> Result<()> {
    let mut f = Fixture::new("unaccept-over-limit")?;
    let (p1, p2, p3) = (f.patch("one")?, f.patch("two")?, f.patch("three")?);
    for (byte, patch) in [(0xA1, p1), (0xA2, p2), (0xA3, p3)] {
        f.claim(block(byte), &[patch], &[])?;
    }
    let before = f.log_bytes();
    let said = crate::unaccepted_log::with_write_limit(2, || {
        unaccept_patches(&f.layout, &[p1, p2, p3])
            .unwrap_err()
            .to_string()
    });
    assert!(
        said.contains("one record, all or nothing") && said.contains("Nothing was written"),
        "{said}"
    );
    assert_eq!(f.log_bytes(), before, "nothing was written");
    assert_eq!(patch_ids_pending(&f.layout)?.len(), 3);
    f.done(&[p1, p2, p3]);
    assert!(patch_ids_pending(&f.layout)?.is_empty());
    Ok(())
}

/// **The claims `sync accept` brings back may be more than one record holds: several records, and a stop between two is safe.** Three claims are taken back; with the limit at 2,
/// `append_all` writes two records and all three are back. Then again, with the stop *between* the two records simulated (only the first is written): the one claim left is still taken
/// back, and the run again (the claims still taken back among those carried) writes the rest. Fails if a claim is in no record, in two, or if a rerun after the stop writes the whole again.
#[test]
fn accepting_again_over_the_limit_writes_several_records_and_a_stop_between_is_safe() -> Result<()>
{
    use crate::foundation::layout::DEFAULT_ACTIVE_NAME;
    use crate::lock::ActiveLock;
    use crate::unaccepted_log::{Kind, append, append_all, encode_records, taken_back_claims};
    let mut f = Fixture::new("unaccept-several-records")?;
    let (p1, p2, p3) = (f.patch("one")?, f.patch("two")?, f.patch("three")?);
    let claims: Vec<ObjectId> = [(0xA1, p1), (0xA2, p2), (0xA3, p3)]
        .iter()
        .map(|(byte, patch)| f.claim(block(*byte), &[*patch], &[]))
        .collect::<Result<_>>()?;
    f.done(&[p1, p2, p3]);
    let all: std::collections::BTreeSet<ObjectId> = claims.iter().copied().collect();
    assert_eq!(taken_back_claims(&f.layout)?, all);
    let records_before = f.log_bytes();

    // All at once: two records, every claim in exactly one.
    crate::unaccepted_log::with_write_limit(2, || -> Result<()> {
        let lock = ActiveLock::acquire_for_write(&f.layout, DEFAULT_ACTIVE_NAME)?;
        append_all(&f.layout, &lock, Kind::Accepted, &all)
    })?;
    assert!(taken_back_claims(&f.layout)?.is_empty());
    let added = f.log_bytes()[records_before.len()..].to_vec();
    let frames =
        crate::trust_chain::framed::decode_frames::<crate::unaccepted_log::LogSpec>(&added)?;
    assert_eq!(
        frames.items.len(),
        2,
        "two records for three claims at a limit of 2"
    );
    let mut seen: Vec<ObjectId> = frames.items.iter().flat_map(|r| r.claims.clone()).collect();
    seen.sort_unstable();
    assert_eq!(
        seen,
        sorted(claims.clone()),
        "each claim is in exactly one record"
    );

    // Taken back again; a stop after the first of two records.
    f.done(&[p1, p2, p3]);
    let first_only = crate::unaccepted_log::with_write_limit(2, || {
        encode_records(Kind::Accepted, &all).map(|frames| frames[0].clone())
    })?;
    let one_record_claims: std::collections::BTreeSet<ObjectId> = {
        let replay = crate::trust_chain::framed::decode_frames::<crate::unaccepted_log::LogSpec>(
            &first_only,
        )?;
        replay.items[0].claims.iter().copied().collect()
    };
    {
        let lock = ActiveLock::acquire_for_write(&f.layout, DEFAULT_ACTIVE_NAME)?;
        append(&f.layout, &lock, Kind::Accepted, &one_record_claims)?;
    }
    let left: std::collections::BTreeSet<ObjectId> =
        all.difference(&one_record_claims).copied().collect();
    assert_eq!(
        taken_back_claims(&f.layout)?,
        left,
        "the claims after the stop are still taken back"
    );
    // The run again: what is still taken back among the carried claims.
    let still: std::collections::BTreeSet<ObjectId> = all
        .intersection(&taken_back_claims(&f.layout)?)
        .copied()
        .collect();
    {
        let lock = ActiveLock::acquire_for_write(&f.layout, DEFAULT_ACTIVE_NAME)?;
        append_all(&f.layout, &lock, Kind::Accepted, &still)?;
    }
    assert!(taken_back_claims(&f.layout)?.is_empty());
    Ok(())
}
