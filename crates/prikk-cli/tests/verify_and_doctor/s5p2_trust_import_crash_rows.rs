//! 0.61.0 Series 5 part 2: RFC 172 §4's rows for **`trust import`**, each through the compiled binary. An import is several writes (the key container, the policy snapshot, the chain's
//! records, in that order), so **every state a kill can leave is nothing, or a prefix of exactly this file's record**:
//!
//! | killed | state | way out | held by |
//! |---|---|---|---|
//! | before the first write | unchanged | repeat | the real-kill sweep (`trust_import`: every ordinal) |
//! | between writes | a prefix of this file's record | **the same `trust import` completes it**; a different file is refused (`trust-record-exists`) | [`the_same_import_completes_every_prefix_and_a_different_file_is_refused`], and the sweep |
//! | inside a write | a torn tail | the refusal names `doctor --repair-tails`, then repeat | [`a_torn_tail_is_refused_and_the_repeat_completes_it`] |
//! | after the last write | done | a repeat writes nothing, exit 0 | [`a_repeat_after_the_last_write_writes_nothing`], and the sweep |
//!
//! **The sweep kills at a syscall boundary and never tears a write**, so a prefix is built here by importing a file that is a prefix of the whole record (keys only; keys and
//! policy; and each length of the chain), and a torn tail is planted as bytes. **0.61.0 release prep P6 (external review 064, finding 1): only an import this file started is
//! resumed.** The import writes a journal (`.prikk/trust/import.journal`, naming the hash of the file) before its first write and removes it after its last, so a prefix built
//! here is an interrupted import only once the journal naming the whole file is planted beside it (`interrupted`); **without the journal, a repository that holds a record
//! refuses the file** (`p6_a_working_repository_is_never_imported_into`). The rows P6 added: a journal and nothing written; everything written and the journal left.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::TrustRecordFile;

use crate::support;
use crate::support::json::parse;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

/// A source with a root epoch (two keys adopted in format 8, then upgraded) and a chain of three transitions: the record has keys, a policy and a chain.
fn source() -> (PathBuf, PathBuf) {
    let repo = support::unique_repo("s5p2-source");
    support::init_at_format(&repo, 8);
    for (id, seed) in [("first", 0x11), ("second", 0x22)] {
        support::ok(
            &run(
                &repo,
                &[
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    id,
                    "--public-key",
                    &key_hex(seed),
                ],
            ),
            "add",
        );
    }
    support::ok(&run(&repo, &["format", "upgrade"]), "upgrade");
    for (id, seed) in [("third", 0x33), ("fourth", 0x44)] {
        support::ok(
            &run(
                &repo,
                &[
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    id,
                    "--public-key",
                    &key_hex(seed),
                ],
            ),
            "add",
        );
    }
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "third"],
        ),
        "remove",
    );
    let file = support::unique_repo("s5p2-source-out").join("record.trust");
    support::ok(
        &run(&repo, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    (repo, file)
}

fn tip(repo: &Path) -> String {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    parse(&String::from_utf8_lossy(&listed.stdout))
        .get("trust_tip")
        .as_str()
        .to_string()
}

fn stage() -> PathBuf {
    let dir = support::unique_repo("s5p2-stage");
    support::init(&dir);
    dir
}

/// The journal `trust import` writes before its first write, naming `file` (the SHA-256 of its bytes): what an interrupted import of `file` leaves beside its prefix.
fn plant_journal(stage: &Path, file: &Path) {
    let hash = prikk_hash::to_hex(&prikk_hash::sha256(&std::fs::read(file).unwrap()));
    std::fs::write(
        stage.join(".prikk/trust/import.journal"),
        format!("prikk-trust-import-journal-v1\n{hash}\n"),
    )
    .unwrap();
}

fn journal_exists(stage: &Path) -> bool {
    stage.join(".prikk/trust/import.journal").exists()
}

fn import(stage: &Path, file: &Path) -> Output {
    run(
        stage,
        &[
            "trust",
            "import",
            file.to_str().unwrap(),
            "--format",
            "json",
        ],
    )
}

/// A file that is a prefix of `whole`'s record: the keys written so far, the policy when `with_policy`, and the first `chain` records.
fn prefix(
    whole: &TrustRecordFile,
    keys: usize,
    with_policy: bool,
    chain: usize,
    name: &str,
) -> PathBuf {
    let record = TrustRecordFile {
        policy: if with_policy {
            whole.policy.clone()
        } else {
            None
        },
        keys: whole.keys[..keys].to_vec(),
        chain: whole.chain[..chain].to_vec(),
    };
    let path = support::unique_repo(&format!("s5p2-prefix-{name}")).join("prefix.trust");
    std::fs::write(&path, record.encode().unwrap()).unwrap();
    path
}

/// **Between writes**: every prefix the order of the writes can leave (some keys; the keys; the keys and the policy; each length of the chain) is completed by the same import, to
/// the source's trust tip; and a different file over any of them is refused, writing nothing.
#[test]
fn the_same_import_completes_every_prefix_and_a_different_file_is_refused() {
    let (source, file) = source();
    let whole = TrustRecordFile::decode(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(whole.keys.len(), 2);
    assert_eq!(whole.chain.len(), 3);
    let expected = tip(&source);
    let mut states: Vec<(String, PathBuf)> =
        vec![("one key".into(), prefix(&whole, 1, false, 0, "k1"))];
    states.push(("both keys".into(), prefix(&whole, 2, false, 0, "k2")));
    states.push(("keys and policy".into(), prefix(&whole, 2, true, 0, "kp")));
    for n in 1..whole.chain.len() {
        states.push((
            format!("{n} transition(s)"),
            prefix(&whole, 2, true, n, &format!("c{n}")),
        ));
    }
    // A different record, to meet each prefix with.
    let other = {
        let desk = support::unique_repo("s5p2-other-source");
        support::init_at_format(&desk, 8);
        support::ok(
            &run(
                &desk,
                &[
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    "stranger",
                    "--public-key",
                    &key_hex(0x88),
                ],
            ),
            "add",
        );
        let path = support::unique_repo("s5p2-other-out").join("other.trust");
        support::ok(
            &run(&desk, &["trust", "export", path.to_str().unwrap()]),
            "export",
        );
        path
    };
    for (what, partial) in states {
        let stage = stage();
        support::ok(&import(&stage, &partial), &format!("the prefix: {what}"));
        // The state an interrupted import of the whole file leaves: the prefix, and the journal naming the whole file.
        plant_journal(&stage, &file);
        let before = support::store_bytes(&stage);
        // A different file over a partial import is a trust record that exists.
        let refused = import(&stage, &other);
        assert_eq!(refused.status.code(), Some(1), "{what}: {}", text(&refused));
        assert!(
            text(&refused).contains("trust-record-exists"),
            "{what}: {}",
            text(&refused)
        );
        assert!(
            support::store_bytes(&stage) == before,
            "{what}: a refusal writes nothing"
        );
        // The same file completes it.
        let completed = import(&stage, &file);
        support::ok(&completed, &format!("complete: {what}"));
        let doc = parse(&String::from_utf8_lossy(&completed.stdout));
        assert!(doc.get("imported").as_bool(), "{what}");
        assert!(
            doc.get("resumed").as_bool(),
            "{what}: it completed a prefix"
        );
        assert_eq!(tip(&stage), expected, "{what}: the source's trust tip");
        assert_eq!(run(&stage, &["verify"]).status.code(), Some(0), "{what}");
        assert!(
            !journal_exists(&stage),
            "{what}: the journal is removed after the last write"
        );
    }
}

/// **A journal and nothing written** (a kill after the journal, before the first write): the same file completes it, a different file is refused, writing nothing.
#[test]
fn a_journal_and_nothing_written_is_completed_by_the_same_file_only() {
    let (source, file) = source();
    let stage = stage();
    plant_journal(&stage, &file);
    let other = {
        let desk = support::unique_repo("s5p2-journal-other-source");
        support::init_at_format(&desk, 8);
        support::ok(
            &run(
                &desk,
                &[
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    "stranger",
                    "--public-key",
                    &key_hex(0x88),
                ],
            ),
            "add",
        );
        let path = support::unique_repo("s5p2-journal-other-out").join("other.trust");
        support::ok(
            &run(&desk, &["trust", "export", path.to_str().unwrap()]),
            "export",
        );
        path
    };
    let before = support::store_bytes(&stage);
    let refused = import(&stage, &other);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("trust-record-exists"),
        "{}",
        text(&refused)
    );
    assert!(
        support::store_bytes(&stage) == before,
        "a refusal writes nothing"
    );
    let completed = import(&stage, &file);
    support::ok(&completed, "the same file");
    assert_eq!(tip(&stage), tip(&source));
    assert!(
        !journal_exists(&stage),
        "the journal is removed after the last write"
    );
}

/// **Everything written and the journal left** (a kill between the last write and the journal's removal): the same file removes the journal and writes nothing else.
#[test]
fn everything_written_and_the_journal_left_is_cleared_by_the_same_file() {
    let (source, file) = source();
    let stage = stage();
    support::ok(&import(&stage, &file), "import");
    plant_journal(&stage, &file);
    let repeated = import(&stage, &file);
    support::ok(&repeated, "the repeat");
    let doc = parse(&String::from_utf8_lossy(&repeated.stdout));
    assert!(
        !doc.get("imported").as_bool(),
        "it wrote nothing of the record"
    );
    assert!(!journal_exists(&stage), "and removed the journal");
    assert_eq!(tip(&stage), tip(&source));
}

/// **Inside a write**: a torn tail on the chain refuses naming `doctor --repair-tails`, writing nothing; after the repair the same import completes.
#[test]
fn a_torn_tail_is_refused_and_the_repeat_completes_it() {
    let (source, file) = source();
    let whole = TrustRecordFile::decode(&std::fs::read(&file).unwrap()).unwrap();
    let stage = stage();
    support::ok(
        &import(&stage, &prefix(&whole, 2, true, 1, "torn")),
        "a prefix: one transition",
    );
    plant_journal(&stage, &file);
    let container = stage.join(".prikk/trust/transitions.container");
    let sound = std::fs::read(&container).unwrap();
    // A real next frame, cut: take it from the source's own container.
    let donor = std::fs::read(source.join(".prikk/trust/transitions.container")).unwrap();
    let next = &donor[sound.len()..];
    let mut torn = sound.clone();
    torn.extend_from_slice(&next[..next.len() / 2]);
    std::fs::write(&container, &torn).unwrap();
    let refused = import(&stage, &file);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("prikk doctor --repair-tails"),
        "{}",
        text(&refused)
    );
    assert_eq!(
        std::fs::read(&container).unwrap(),
        torn,
        "a refusal writes nothing"
    );
    support::ok(&run(&stage, &["doctor", "--repair-tails"]), "repair");
    assert_eq!(
        std::fs::read(&container).unwrap(),
        sound,
        "only the torn bytes were cut"
    );
    support::ok(&import(&stage, &file), "the same import, after the repair");
    assert_eq!(tip(&stage), tip(&source));
}

/// **After the last write**: a repeat writes nothing and exits 0.
#[test]
fn a_repeat_after_the_last_write_writes_nothing() {
    let (source, file) = source();
    let stage = stage();
    support::ok(&import(&stage, &file), "import");
    let before = support::store_bytes(&stage);
    let again = import(&stage, &file);
    support::ok(&again, "the repeat");
    let doc = parse(&String::from_utf8_lossy(&again.stdout));
    assert!(!doc.get("imported").as_bool());
    assert!(
        support::store_bytes(&stage) == before,
        "a repeat writes nothing"
    );
    assert_eq!(tip(&stage), tip(&source));
}
