//! 0.71.0 Series 1b, item 3 (external reply 100 §5): **a retirement's point whose block this repository does not hold is *not known here*, which is not *no*.**
//!
//! A follower with no key of its own takes the sender's trust record (K retired at the sender's tips, the last block `a2`), then a delivery that holds `a1`, `k1` and `k2` but not `a2`: the
//! point does reach `k1` and `k2`, and the repository cannot see that yet. 0.70.0 said *and the point does not reach it* (and three ways on that start from the block the follower does not hold,
//! from a key and from a branch it does not have), and `verify` said *adopt the key* beside *a retired key is not adopted again*. Now both say that the block is not held and what works with
//! no key: **a delivery that holds it**, which is imported here, as the sentence writes it, to `verify` exit 0.
//!
//! **Red control:** drop the `first_unheld` branch in `RetiredAdoption::after_retirement` (and the one in `received_unadopted_of`): the first test sees the old sentence.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

use super::s4b_a_restore_adopts_on_the_first_run::{has_local_branch, restoring, source, text};

/// `bundle export --with-ref-log` of `ref_name` from `repo`.
fn bundle_of(repo: &Path, ref_name: &str, tag: &str) -> PathBuf {
    let bundle = std::env::temp_dir().join(format!("s1b-{tag}-{}.pbndl", support::unique_suffix()));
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

fn import(repo: &Path, bundle: &Path) -> std::process::Output {
    support::prikk(repo)
        .args(["bundle", "import", "--adopt", "--input"])
        .arg(bundle)
        .output()
        .unwrap()
}

/// The source's `heads/main` is a1, k1, k2, a2 (K signed the middle two); a branch `heads/early` at k2 is made there (by the fixed maintainer, whom K's retirement leaves adopted), and a
/// bundle of it is the delivery that does not hold the point's block.
fn delivery_without_the_points_block(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let backup = source(&format!("s1b-{tag}-source"), false);
    let log = support::prikk(&backup.source_repo)
        .args([
            "log",
            "--ref",
            "heads/main",
            "--limit",
            "4",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    let json = support::json::parse(&String::from_utf8_lossy(&log.stdout));
    let k2 = json.get("blocks").as_array()[1]
        .get("block_id")
        .as_str()
        .to_string();
    let created = support::prikk(&backup.source_repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["branch", "create", "heads/early", "--from", &k2])
        .output()
        .unwrap();
    support::ok(&created, "branch create heads/early");
    let early = bundle_of(&backup.source_repo, "heads/early", &format!("{tag}-early"));
    let whole = bundle_of(&backup.source_repo, "heads/main", &format!("{tag}-whole"));
    let repo = restoring(&format!("s1b-{tag}-follower"), &backup, false);
    (repo, early, whole)
}

/// The import of the early delivery lands `remotes/…` and says the point's block is not held, and what to do **with no key**; it does not say the point *does not reach* anything. The
/// way the sentence writes (the delivery that holds the block) is imported, **adopts on the first run, and `verify` is 0**.
#[test]
fn a_keyless_follower_is_told_the_block_is_not_held_and_the_delivery_that_holds_it_is_the_way_on() {
    let (repo, early, whole) = delivery_without_the_points_block("walk");
    let first = import(&repo, &early);
    let said = text(&first);
    assert_eq!(first.status.code(), Some(0), "{said}");
    assert!(!has_local_branch(&repo), "{said}");
    assert!(
        said.contains("This repository does not hold") && said.contains("which the point names"),
        "{said}"
    );
    assert!(
        said.contains("it is not known here whether the point reaches it"),
        "{said}"
    );
    assert!(
        !said.contains("the point does not reach it"),
        "not known is not no: {said}"
    );
    assert!(
        said.contains("The way on needs no key of yours")
            && said.contains("`prikk bundle import --input <file> --adopt`"),
        "{said}"
    );
    assert!(
        !said.contains("`prikk branch create heads/<new> --from <point block>`"),
        "the way on in place starts from a block this repository does not hold: {said}"
    );

    // `verify`: information, exit 0, and the same truth: not verified *yet*, a delivery that holds the block, never `adopt the key`.
    let verify = support::verify(&repo);
    let said_verify = text(&verify);
    assert_eq!(verify.status.code(), Some(0), "{said_verify}");
    assert!(
        said_verify.contains("is not verified yet")
            && said_verify.contains("which the point names")
            && said_verify.contains("The way on needs no key of yours"),
        "{said_verify}"
    );
    assert!(
        !said_verify.contains("adopt the key with `prikk trust maintainer add")
            && !said_verify.contains("a retired key is not adopted again"),
        "a retired key is never adopted again, and the sentence does not say to: {said_verify}"
    );

    // The way on, as written: the delivery that holds the point's block, on the first run.
    let second = import(&repo, &whole);
    let said = text(&second);
    assert_eq!(second.status.code(), Some(0), "{said}");
    assert!(
        said.contains("heads/main: adopted as a local branch"),
        "{said}"
    );
    assert!(has_local_branch(&repo), "{said}");
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}

/// The same follower, the same early delivery, **the archive route**: `archive import --adopt` of an archive that holds the point's block adopts on the first run too.
#[test]
fn a_point_the_delivery_reaches_is_still_adopted_and_a_point_past_it_still_refuses() {
    // (a) The point's block is in the delivery: adopted (nothing here says *not held*).
    let backup = source("s1b-reached-source", false);
    let repo = restoring("s1b-reached", &backup, false);
    let adopted = text(
        &support::prikk(&repo)
            .args(["archive", "import"])
            .arg(&backup.archive)
            .arg("--adopt")
            .output()
            .unwrap(),
    );
    assert!(
        adopted.contains("heads/main: adopted as a local branch"),
        "{adopted}"
    );
    assert!(!adopted.contains("not known here"), "{adopted}");
    // (b) A retirement whose point is moved to k1: k2 is past a point this repository does hold once the delivery arrives; the sentence stays the *no* of 0.70.0.
    let past = source("s1b-past-source", true);
    let repo = restoring("s1b-past", &past, true);
    let said = text(
        &support::prikk(&repo)
            .args(["archive", "import"])
            .arg(&past.archive)
            .arg("--adopt")
            .output()
            .unwrap(),
    );
    assert!(said.contains("the point does not reach it"), "{said}");
    assert!(!said.contains("not known here"), "{said}");
}
