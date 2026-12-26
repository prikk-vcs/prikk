//! 0.71.0 round 1, fix 1.1 and 1.2 (architect review v1 §1): **a retirement names every local branch of the repository that retired the key, so a private branch the follower is never given is ordinary,
//! and the thief's later work must not be told to wait for it.**
//!
//! The source has `heads/main` (a1 by the fixed maintainer, k1 by K) and a private `heads/wip` (one block by the fixed maintainer); K is retired, so the point names both. A follower with no key takes
//! the trust record and `heads/main` (the point's `heads/main` block is held; `heads/wip` is not, and never will be). K then signs one more block after the retirement (the thief) and delivers it.
//! 0.70.0 said *the point does not reach it*; 0.71.0's first build said *no key is wrong* and advised a delivery that will never come. Now: it names `heads/wip` and its block, says the key **was
//! retired**, **cannot be ruled out** and is **not damage**, and gives both ways on in order (a delivery that holds it; or, if it is not a branch you are given, treat it as signed after the
//! retirement, with that finding's way on). The same two sentences in `verify`. When **no** ref of the point is held (the trust record first), the sentence is the delivery alone: that is the control of `series1b_a_point_the_repository_does_not_hold_is_not_known_here.rs`, unchanged but for the capital letter.
//!
//! 1.2: a retired key whose point **is** held and does not reach the object: `verify` no longer says *adopt the key* beside *a retired key is not adopted again*; it says the key was retired, the point
//! does not reach this, and `prikk received remove <ref>`.
//!
//! **Red control:** `RetiredAdoption::point_not_held` returning `None` makes the first test see 0.70.0's sentence (*the point does not reach it*).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use prikk_store::MaintainerSigner as _;

const K_ID: &str = "r1fix-k";
const K_SEED: [u8; 32] = [0x33; 32];

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `commit` and `seal` of one file on `heads/main` under the maintainer key `key_id`.
fn generation_by(repo: &Path, path: &str, key_id: &str, seed: &[u8; 32]) {
    std::fs::write(repo.join(path), format!("{path}\n")).unwrap();
    support::ok(&support::commit(repo, "heads/main", path), "commit");
    support::ok(
        &support::prikk(repo)
            .env("PRIKK_MAINTAINER_KEY_ID", key_id)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(seed)),
            )
            .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
            .output()
            .unwrap(),
        &format!("seal {path} under {key_id}"),
    );
}

pub(super) fn tip_of(repo: &Path, ref_name: &str) -> String {
    let log = support::prikk(repo)
        .args(["log", "--ref", ref_name, "--limit", "1"])
        .output()
        .unwrap();
    support::ok(&log, "log");
    String::from_utf8_lossy(&log.stdout)
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|word| word.len() == 64)
        .expect("log names a block")
        .to_string()
}

pub(super) fn bundle_of(repo: &Path, ref_name: &str, tag: &str) -> PathBuf {
    let bundle =
        std::env::temp_dir().join(format!("r1fix-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(repo)
            .args([
                "bundle",
                "export",
                "--ref",
                ref_name,
                "--with-ref-log",
                "--output",
            ])
            .arg(&bundle)
            .output()
            .unwrap(),
        "bundle export --with-ref-log",
    );
    bundle
}

fn import(repo: &Path, bundle: &Path) -> Output {
    support::prikk(repo)
        .args(["bundle", "import", "--adopt", "--input"])
        .arg(bundle)
        .output()
        .unwrap()
}

pub(super) struct Source {
    pub(super) repo: PathBuf,
    pub(super) trust_record: PathBuf,
    pub(super) wip_block: String,
    /// What K signed on `heads/main` **before** the retirement, in a copy (the retired key cannot seal here any more): the thief's delivery, which the point does not reach.
    pub(super) thief: PathBuf,
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The source: `heads/main` a1 + k1, a private `heads/wip` (when `private`), K retired. Returns before the thief signs.
pub(super) fn source(tag: &str, private: bool) -> Source {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a1.txt", b"a1\n", "a1");
    let signer = prikk_store::Ed25519MaintainerSigner::from_seed(K_ID, &K_SEED).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                K_ID,
                "--public-key",
            ])
            .arg(support::hex(&signer.public_key_bytes()))
            .output()
            .unwrap(),
        "adopt K",
    );
    generation_by(&repo, "k1.txt", K_ID, &K_SEED);
    let mut wip_block = String::new();
    if private {
        let main_tip = tip_of(&repo, "heads/main");
        support::ok(
            &support::branch_create(&repo, "heads/wip", &main_tip),
            "branch create heads/wip",
        );
        support::generation(&repo, "heads/wip", "w.txt", b"w\n", "w");
        wip_block = tip_of(&repo, "heads/wip");
        support::ok(
            &support::prikk(&repo)
                .args(["branch", "switch", "heads/main"])
                .output()
                .unwrap(),
            "branch switch heads/main",
        );
    }
    // The thief's work: in a copy, before the retirement.
    let copy = support::unique_repo(&format!("{tag}-thief"));
    copy_dir(&repo, &copy);
    generation_by(&copy, "thief.txt", K_ID, &K_SEED);
    let thief = bundle_of(&copy, "heads/main", &format!("{tag}-thief"));
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "maintainer", "retire", "--key-id", K_ID])
            .output()
            .unwrap(),
        "retire K",
    );
    let trust_record =
        std::env::temp_dir().join(format!("r1fix-{tag}-{}.trust", support::unique_suffix()));
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "export"])
            .arg(&trust_record)
            .output()
            .unwrap(),
        "trust export",
    );
    Source {
        repo,
        trust_record,
        wip_block,
        thief,
    }
}

/// A follower with no key of its own: the trust record, then `heads/main` as it stood at the retirement (adopted).
pub(super) fn follower_with_main(tag: &str, source: &Source) -> PathBuf {
    let before_thief = bundle_of(&source.repo, "heads/main", &format!("{tag}-before"));
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "import"])
            .arg(&source.trust_record)
            .output()
            .unwrap(),
        "trust import",
    );
    let first = import(&repo, &before_thief);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first));
    repo
}

#[test]
fn a_branch_the_follower_is_never_given_is_named_and_both_ways_on_are_given_in_order() {
    let source = source("r1fix-private", true);
    let follower = follower_with_main("r1fix-private-f", &source);
    let said = text(&import(&follower, &source.thief));
    assert!(
        said.contains(&format!("heads/wip at {}", source.wip_block)),
        "the branch is named, with its block: {said}"
    );
    assert!(
        said.contains("which was retired at"),
        "the key was retired: {said}"
    );
    assert!(
        said.contains("it cannot be ruled out that the point reaches it"),
        "{said}"
    );
    assert!(said.contains("Nothing is damaged."), "{said}");
    assert!(!said.contains("no key is wrong"), "{said}");
    assert!(
        !said.contains("the point does not reach it"),
        "not known is not no: {said}"
    );
    let delivery = said.find("import a delivery that holds it").expect(&said);
    let signed_after = said
        .find("treat this as signed after the retirement")
        .expect(&said);
    assert!(
        delivery < signed_after,
        "the delivery first, then the way for a branch that is not given: {said}"
    );
    assert!(
        said.contains("If it is not a branch you are given, or whoever retired the key says so")
            && said.contains("`prikk branch create heads/<new> --from <point block>`"),
        "{said}"
    );
    assert_eq!(support::verify(&follower).status.code(), Some(0));
    let verify = text(&support::verify(&follower));
    assert!(
        verify.contains(&format!("heads/wip at {}", source.wip_block))
            && verify.contains("treat this as signed after the retirement")
            && !verify.contains("no key is wrong")
            && !verify.contains("adopt the key with `prikk trust maintainer add"),
        "{verify}"
    );
}

/// 1.2: the point is held and does not reach the object: the key was retired, the point does not reach this, `received remove`; never *adopt the key*.
#[test]
fn a_retired_key_whose_point_is_held_is_not_told_to_be_adopted() {
    let source = source("r1fix-held", false);
    let follower = follower_with_main("r1fix-held-f", &source);
    let said = text(&import(&follower, &source.thief));
    assert!(said.contains("the point does not reach it"), "{said}");
    let verify = text(&support::verify(&follower));
    assert!(
        verify.contains("which was retired here at")
            && verify.contains("the point does not reach it")
            && verify.contains("`prikk received remove <ref>`")
            && verify.contains("a retired key is not adopted again"),
        "{verify}"
    );
    assert!(
        !verify.contains("adopt the key with `prikk trust maintainer add")
            && !verify.contains("to trust it, adopt"),
        "{verify}"
    );
}
