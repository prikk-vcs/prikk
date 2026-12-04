//! 0.63.0, the lost-marker series H2 (the external architect's reply to 068 §2.3), through the compiled binary: **`verify` and `doctor` say a format-9 repository holds the
//! chain's anchor**, which format 9 holds the chain to and never adds to, and name `prikk format upgrade`. A warning: no exit code changes. (0.64.0 A2: an anchor the chain does not
//! agree with is `PRIKK-TRUST-CHAIN-BROKEN`, not this warning.)
//!
//! **Red control** (`.git-exclude/logs/release-0.63.0-lost-marker/h2-red.log`): the check removed.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::v063s2a5_the_trust_anchor::{add, anchor, chain, run, text, witness};
use super::v063s2b1_the_upgrade_holds_the_anchor::{
    assert_refused_naming_the_anchor, the_anchor_an_upgrade_of_this_repository_writes,
};
use crate::support;
use crate::support::json::{Value, parse};

const LINE: &str = "warning: this format-9 repository holds the trust chain's anchor (.prikk/anchor/trust.container), which format 9 holds the chain to and never adds to: run `prikk format upgrade`";
const CODE: &str = "PRIKK-DOCTOR-ANCHOR-NOT-READ";

/// Whether `verify` (text and JSON) and `doctor` (text and JSON) name the state; each must agree, and each must exit 0.
fn named(repo: &Path) -> bool {
    let verify = run(repo, &["verify"]);
    let doctor = run(repo, &["doctor"]);
    let verify_json = run(repo, &["verify", "--format", "json"]);
    let doctor_json = run(repo, &["doctor", "--format", "json"]);
    for (output, what) in [
        (&verify, "verify"),
        (&doctor, "doctor"),
        (&verify_json, "verify json"),
        (&doctor_json, "doctor json"),
    ] {
        assert_eq!(output.status.code(), Some(0), "{what}: {}", text(output));
    }
    let said = text(&verify).contains(LINE);
    assert_eq!(text(&doctor).contains(CODE), said, "{}", text(&doctor));
    let document = parse(&String::from_utf8_lossy(&verify_json.stdout));
    assert_eq!(
        document.get("warning_counts").get("anchor_not_read"),
        &Value::Number(u8::from(said).to_string()),
        "{}",
        text(&verify_json)
    );
    assert_eq!(
        text(&doctor_json).contains(CODE),
        said,
        "{}",
        text(&doctor_json)
    );
    said
}

fn format_9_with_a_record(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init_at_format(&repo, 9);
    let layout = prikk_store::RepositoryLayout::open(repo.clone()).unwrap();
    prikk_store::add_trusted_maintainer_at_setup(
        &layout,
        support::MAINTAINER_KEY_ID,
        &support::maintainer_public_key_hex(),
    )
    .unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(&add(&repo, "one", 0x71), "add one");
    repo
}

/// **No anchor, no warning:** an ordinary format-9 repository, and a format-10 one.
#[test]
fn a_repository_without_the_state_is_not_named() {
    let nine = format_9_with_a_record("lm-h2-plain");
    assert!(!named(&nine));
    support::ok(&run(&nine, &["format", "upgrade"]), "upgrade");
    assert!(!named(&nine), "at format 10 there is nothing to name");
    let _ = std::fs::remove_dir_all(nine);
}

/// **An upgrade stopped after the anchor's rename:** named; `format upgrade` reaches 10, and the warning is gone.
#[test]
fn a_stopped_upgrade_is_named_and_the_upgrade_completes_it() {
    let repo = format_9_with_a_record("lm-h2-stopped");
    let held = the_anchor_an_upgrade_of_this_repository_writes(&repo);
    std::fs::create_dir_all(repo.join(".prikk/anchor")).unwrap();
    std::fs::write(anchor(&repo), &held).unwrap();
    assert!(named(&repo));
    support::ok(&run(&repo, &["format", "upgrade"]), "upgrade");
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"10\n");
    assert!(!named(&repo));
    let _ = std::fs::remove_dir_all(repo);
}

/// **The marker written back from 10 to 9:** named. Then the chain and the witness from an older copy: broken, and `format upgrade` refuses with the chain's sentence.
#[test]
fn a_marker_written_back_is_named_and_a_cut_chain_is_broken() {
    let repo = format_9_with_a_record("lm-h2-rewritten");
    support::ok(&run(&repo, &["format", "upgrade"]), "upgrade");
    let older = (
        std::fs::read(chain(&repo)).unwrap(),
        std::fs::read(witness(&repo)).unwrap(),
    );
    support::ok(&add(&repo, "two", 0x72), "add two");
    std::fs::write(repo.join(".prikk/FORMAT"), b"9\n").unwrap();
    assert!(named(&repo));
    std::fs::write(chain(&repo), older.0).unwrap();
    std::fs::write(witness(&repo), older.1).unwrap();
    for args in [["verify"], ["doctor"]] {
        let out = run(&repo, &args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
        assert!(
            !text(&out).contains(CODE) && !text(&out).contains(LINE),
            "{}",
            text(&out)
        );
    }
    let refused = run(&repo, &["format", "upgrade"]);
    assert_refused_naming_the_anchor(&refused, "the cut chain");
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"9\n");
    let _ = std::fs::remove_dir_all(repo);
}
