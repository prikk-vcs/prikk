//! 0.71.0 Series 3a (handoff, addendum 1): **a record nobody was promised is a leftover, not damage; a record an index entry names is damage, before and after a rebuild.**
//!
//! * A frame that is all there and does not parse (a size that reached the disk before its data leaves zeros) and that **a whole object index does not name** is the leftover of a stopped write:
//!   `verify` exits 0 and says so, more work goes on, `doctor --repair-index` changes nothing about it, and the archive of the repository imports. Both shapes (the whole body zeros; the first half
//!   of the body intact, then zeros -- the S04z shape), in every object container.
//! * A frame that an index entry names is damage. **`doctor --repair-index` keeps the entry** (the old index named it), and when the old index cannot say what it named (missing, emptied, cut) it
//!   writes one for every such frame: `verify` says the same before the repair, after it and after a second one, and the second changes nothing.
//! * After a repair with a damaged record, `commit`, `seal` and `log` do what they did before it.
//!
//! Red control (the one the first draft of the rule failed, 20 of 70): in `foundation/index.rs`, `repair_index_from_containers` with `kept` empty turns the flip test red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

fn run(repo: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = support::prikk(repo).args(args).output().unwrap();
    (
        output.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

fn verify_code(repo: &Path) -> Option<i32> {
    support::verify(repo).status.code()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

const TYPES: [(&str, &[u8; 8]); 7] = [
    ("patch", b"PCONPAT1"),
    ("block", b"PCONBLK1"),
    ("ref-state", b"PCONRFS1"),
    ("tag", b"PCONTAG1"),
    ("attestation", b"PCONATT1"),
    ("blob", b"PCONBLB1"),
    ("recognition-claim", b"PCONRCL1"),
];

fn container(repo: &Path, kind: &str) -> PathBuf {
    repo.join(".prikk")
        .join("containers")
        .join(kind)
        .join("a.container")
}

/// A repository with `generations` sealed generations on `heads/main`.
fn repo_with(tag: &str, generations: usize) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    for index in 0..generations {
        support::generation(
            &repo,
            "heads/main",
            &format!("f{index}.txt"),
            format!("content {index}\n").as_bytes(),
            &format!("generation {index}"),
        );
    }
    repo
}

/// A receiver that holds **accepted work not yet sealed** (`sync accept`: patches and a recognition claim nothing in a sealed block names): the records whose loss only the object index's naming
/// can tell from a stopped write -- the 20 of 70 that the first draft of the rule let through were these.
fn repo_with_accepted_unsealed_work(tag: &str) -> PathBuf {
    let receiver = repo_with(&format!("{tag}-r"), 1);
    let sender = repo_with(&format!("{tag}-s"), 0);
    for (file, message) in [("k1.txt", "k1"), ("k2.txt", "k2")] {
        support::generation(&sender, "heads/main", file, b"k\n", message);
    }
    let have = receiver.join("receiver.have");
    let artifact = sender.join("delta.artifact");
    let claims = receiver.join("claims.out");
    for (repo, args) in [
        (
            &receiver,
            vec![
                "sync",
                "have",
                "heads/main",
                "--output",
                have.to_str().unwrap(),
            ],
        ),
        (
            &sender,
            vec![
                "sync",
                "build",
                "heads/main",
                "--have",
                have.to_str().unwrap(),
                "--output",
                artifact.to_str().unwrap(),
            ],
        ),
        (
            &receiver,
            vec![
                "sync",
                "accept",
                artifact.to_str().unwrap(),
                "--claims-out",
                claims.to_str().unwrap(),
            ],
        ),
    ] {
        support::ok(
            &support::prikk(repo)
                .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
                .env(
                    "PRIKK_MAINTAINER_SEED_FILE",
                    support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
                )
                .args(&args)
                .output()
                .unwrap(),
            &format!("the accepted unsealed work: {args:?}"),
        );
    }
    assert_eq!(verify_code(&receiver), Some(0), "the base is sound");
    receiver
}

/// One frame of `kind`'s container whose header is whole and whose body is `body_len` bytes of zeros (`half`: the first half of a patterned body, then zeros), appended with no index entry.
fn append_zero_filled(repo: &Path, kind: &str, magic: &[u8; 8], half: bool) {
    let version = std::fs::read(container(repo, "blob")).unwrap()[8..10].to_vec();
    let body_len = 300_usize;
    let mut body = vec![0_u8; body_len];
    if half {
        for (index, byte) in body.iter_mut().take(body_len / 2).enumerate() {
            *byte = u8::try_from((7 + index) % 251).unwrap();
        }
    }
    let mut frame = Vec::new();
    frame.extend_from_slice(magic);
    frame.extend_from_slice(&version);
    frame.extend_from_slice(&(body_len as u64).to_be_bytes());
    frame.extend_from_slice(&[0xAB; 32]);
    frame.extend_from_slice(&body);
    let path = container(repo, kind);
    let mut bytes = std::fs::read(&path).unwrap_or_default();
    bytes.extend_from_slice(&frame);
    std::fs::write(&path, bytes).unwrap();
}

/// Every record `(offset, body_len)` of a container, in file order.
fn records(path: &Path) -> Vec<(usize, usize)> {
    let bytes = std::fs::read(path).unwrap_or_default();
    let mut found = Vec::new();
    let mut offset = 0;
    while offset + 50 <= bytes.len() {
        let body_len = u64::from_be_bytes(bytes[offset + 10..offset + 18].try_into().unwrap());
        let body_len = usize::try_from(body_len).unwrap();
        if offset + 50 + body_len > bytes.len() {
            break;
        }
        found.push((offset, body_len));
        offset += 50 + body_len;
    }
    found
}

/// The leftover shape, both ways, in every container: `verify` 0 (and says what it is), more work, a repair, a second repair, the archive imports, `commit`, `seal`, `log`.
#[test]
fn a_zero_filled_record_nobody_was_promised_is_a_leftover_in_every_container() {
    for (kind, magic) in TYPES {
        for half in [false, true] {
            let shape = if half { "half" } else { "whole" };
            let repo = repo_with(&format!("s3a-zero-{kind}-{shape}"), 2);
            append_zero_filled(&repo, kind, magic, half);
            let (code, text) = run(&repo, &["verify"]);
            assert_eq!(code, Some(0), "{kind}/{shape}: verify\n{text}");
            assert!(
                text.contains("interrupted append"),
                "{kind}/{shape}: verify says what it is\n{text}"
            );

            support::generation(&repo, "heads/main", "more.txt", b"more\n", "more work");
            assert_eq!(verify_code(&repo), Some(0), "{kind}/{shape}: more work");

            let index = repo.join(".prikk/containers/index.container");
            for round in 1..=2 {
                let (_, text) = run(&repo, &["doctor", "--repair-index"]);
                assert_eq!(
                    verify_code(&repo),
                    Some(0),
                    "{kind}/{shape}: repair {round}\n{text}"
                );
            }
            let after_two = std::fs::read(&index).unwrap();
            let (_, text) = run(&repo, &["doctor", "--repair-index"]);
            assert_eq!(
                std::fs::read(&index).unwrap(),
                after_two,
                "{kind}/{shape}: a repair of a repaired index changes nothing\n{text}"
            );

            let archive = repo.join("a.prepo");
            support::ok(
                &support::prikk(&repo)
                    .args(["archive", "export", archive.to_str().unwrap()])
                    .output()
                    .unwrap(),
                "archive export",
            );
            let into = support::unique_repo(&format!("s3a-zero-{kind}-{shape}-imp"));
            support::init(&into);
            support::trust_maintainer(&into);
            support::ok(
                &support::prikk(&into)
                    .args(["archive", "import", archive.to_str().unwrap(), "--adopt"])
                    .output()
                    .unwrap(),
                "archive import",
            );
            assert_eq!(
                verify_code(&into),
                Some(0),
                "{kind}/{shape}: the imported repository"
            );

            // `generation` is commit and seal, each asserted to succeed: they work after the repair.
            support::generation(&repo, "heads/main", "after.txt", b"after\n", "after repair");
            assert_eq!(
                run(&repo, &["log"]).0,
                Some(0),
                "{kind}/{shape}: log after the repair"
            );
            assert_eq!(verify_code(&repo), Some(0), "{kind}/{shape}: at the end");
        }
    }
}

/// One object index entry: a 50-byte frame header and a 83-byte body.
const INDEX_ENTRY: usize = 133;

/// How the object index file is damaged before the repair (the addendum's list).
fn damage_index(repo: &Path, how: &str) {
    let index = repo.join(".prikk/containers/index.container");
    let bytes = std::fs::read(&index).unwrap();
    match how {
        "whole" => {}
        "missing" => std::fs::remove_file(&index).unwrap(),
        "emptied" => std::fs::write(&index, b"").unwrap(),
        // Cut in half **in the middle of an entry**: a cut on an entry boundary loses whole entries, which is the case the addendum leaves open (see the last test).
        "half" => {
            let mut cut = bytes.len() / 2;
            if cut % INDEX_ENTRY == 0 {
                cut += 1;
            }
            std::fs::write(&index, &bytes[..cut]).unwrap();
        }
        "minus1" => std::fs::write(&index, &bytes[..bytes.len() - 1]).unwrap(),
        other => panic!("unknown index damage {other}"),
    }
}

/// A byte flipped in a record (the middle of its body, or one byte of its checksum), under every state of the index: `verify` fails before a repair, after it and after a second one, and the
/// second repair writes nothing. The **20 of 70** the first draft of the rule let through are these cases with the index whole.
#[test]
fn a_flipped_record_stays_damage_before_and_after_a_repair_whatever_the_index_was() {
    let base = repo_with_accepted_unsealed_work("s3a-flip-base");
    let mut cases = 0;
    for kind in ["blob", "patch", "block", "ref-state", "recognition-claim"] {
        let all = records(&container(&base, kind));
        assert!(!all.is_empty(), "{kind}: the base holds records");
        // The first and the last record of the container: the ones a rule that reads position would treat differently.
        for (offset, body_len) in [all[0], all[all.len() - 1]] {
            for where_ in ["body", "checksum"] {
                for how in ["whole", "missing", "emptied", "half", "minus1"] {
                    let repo = support::unique_repo("s3a-flip");
                    copy_dir(&base, &repo);
                    let path = container(&repo, kind);
                    let mut bytes = std::fs::read(&path).unwrap();
                    let at = if where_ == "body" {
                        offset + 50 + body_len / 2
                    } else {
                        offset + 20
                    };
                    bytes[at] ^= 0xFF;
                    std::fs::write(&path, bytes).unwrap();
                    damage_index(&repo, how);
                    let label = format!("{kind}@{offset} {where_} index {how}");
                    assert_eq!(verify_code(&repo), Some(1), "{label}: before a repair");
                    run(&repo, &["doctor", "--repair-index"]);
                    assert_eq!(verify_code(&repo), Some(1), "{label}: after a repair");
                    let index = std::fs::read(repo.join(".prikk/containers/index.container"));
                    run(&repo, &["doctor", "--repair-index"]);
                    assert_eq!(verify_code(&repo), Some(1), "{label}: after a second one");
                    assert_eq!(
                        std::fs::read(repo.join(".prikk/containers/index.container")).ok(),
                        index.ok(),
                        "{label}: the second repair changes nothing"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 100);
}

/// After a repair with a damaged record, `commit`, `seal` and `log` do what they did before it (the repaired repository is the unrepaired one, with the index whole again).
#[test]
fn a_repair_with_a_damaged_record_leaves_commit_seal_and_log_as_they_were() {
    let base = repo_with_accepted_unsealed_work("s3a-after-base");
    for kind in ["blob", "patch", "block", "ref-state", "recognition-claim"] {
        let all = records(&container(&base, kind));
        let (offset, body_len) = all[0];
        let outcomes: Vec<Vec<Option<i32>>> = [false, true]
            .into_iter()
            .map(|repair| {
                let repo = support::unique_repo("s3a-after");
                copy_dir(&base, &repo);
                let path = container(&repo, kind);
                let mut bytes = std::fs::read(&path).unwrap();
                bytes[offset + 50 + body_len / 2] ^= 0xFF;
                std::fs::write(&path, bytes).unwrap();
                if repair {
                    run(&repo, &["doctor", "--repair-index"]);
                }
                std::fs::write(repo.join("q.txt"), "queued\n").unwrap();
                vec![
                    support::commit(&repo, "heads/main", "q").status.code(),
                    support::seal(&repo, "heads/main").status.code(),
                    run(&repo, &["log"]).0,
                    verify_code(&repo),
                ]
            })
            .collect();
        assert_eq!(
            outcomes[0], outcomes[1],
            "{kind}: commit/seal/log/verify with and without the repair"
        );
    }
}

/// **The case the addendum leaves open, pinned so that closing it is a decision and not an accident**: an index that lost whole entries at its end **and** a damaged record among the ones it named. Two damages; the
/// second leaves nothing that marks the first (an append-only file cut at an entry boundary reads as an index that never held them), so the damaged record reads as the leftover of a stopped write.
/// `docs/src/reference/integrity-recovery.md` says so in one sentence.
#[test]
fn an_index_that_lost_the_entry_of_a_damaged_record_is_the_one_case_not_closed() {
    let repo = repo_with_accepted_unsealed_work("s3a-open");
    let index = repo.join(".prikk/containers/index.container");
    let bytes = std::fs::read(&index).unwrap();
    // The last entry names the record written last; find it in its container by offset and header checksum.
    let last = &bytes[bytes.len() - INDEX_ENTRY..];
    let body = &last[50..];
    let offset = usize::try_from(u64::from_be_bytes(body[35..43].try_into().unwrap())).unwrap();
    let checksum = &body[51..83];
    let (kind, _) = TYPES
        .iter()
        .find(|(kind, _)| {
            let container = std::fs::read(container(&repo, kind)).unwrap_or_default();
            container.len() > offset + 50 && &container[offset + 18..offset + 50] == checksum
        })
        .expect("the last index entry names a record of some container");
    let path = container(&repo, kind);
    let mut record = std::fs::read(&path).unwrap();
    let body_len = usize::try_from(u64::from_be_bytes(
        record[offset + 10..offset + 18].try_into().unwrap(),
    ))
    .unwrap();
    record[offset + 50 + body_len / 2] ^= 0xFF;
    std::fs::write(&path, record).unwrap();
    assert_eq!(
        verify_code(&repo),
        Some(1),
        "the damaged record is named by the whole index: damage"
    );
    std::fs::write(&index, &bytes[..bytes.len() - INDEX_ENTRY]).unwrap();
    assert_eq!(
        verify_code(&repo),
        Some(0),
        "{kind}: the entry that named it is gone with the tail, and nothing marks that"
    );
}

/// **Series 3 fix round §3: an index entry is a promise, so a record it names that reads as incomplete is damage.** A flipped length field makes a whole record read as a torn tail (its header claims
/// more bytes than are there, or a later sound frame starts inside the range it claims). With the index whole, `verify` fails before a repair, after it and after a second one (the repair keeps the entry,
/// as for a complete failed record), and the second repair writes nothing. The first and the last record of every container, both ends of the length field: 20 cases here (`flipsweep-len.sh` does every record, 70 cases: none quiet).
/// **Red control:** `entries_naming_failed_frames` keeping no entry for an incomplete frame leaves 6 of 70 quiet after the repair (20 of 70 before `is_damage` asked the index at all).
#[test]
fn a_flipped_length_field_stays_damage_before_and_after_a_repair_with_the_index_whole() {
    let base = repo_with_accepted_unsealed_work("s3a-len-base");
    let mut cases = 0;
    for kind in ["blob", "patch", "block", "ref-state", "recognition-claim"] {
        let all = records(&container(&base, kind));
        assert!(!all.is_empty(), "{kind}: the base holds records");
        for (offset, _body_len) in [all[0], all[all.len() - 1]] {
            for at in [offset + 10, offset + 17] {
                let repo = support::unique_repo("s3a-len");
                copy_dir(&base, &repo);
                let path = container(&repo, kind);
                let mut bytes = std::fs::read(&path).unwrap();
                bytes[at] ^= 0xFF;
                std::fs::write(&path, bytes).unwrap();
                let label = format!("{kind}@{offset} length byte {}", at - offset);
                assert_eq!(verify_code(&repo), Some(1), "{label}: before a repair");
                run(&repo, &["doctor", "--repair-index"]);
                assert_eq!(verify_code(&repo), Some(1), "{label}: after a repair");
                let index = std::fs::read(repo.join(".prikk/containers/index.container"));
                run(&repo, &["doctor", "--repair-index"]);
                assert_eq!(verify_code(&repo), Some(1), "{label}: after a second one");
                assert_eq!(
                    std::fs::read(repo.join(".prikk/containers/index.container")).ok(),
                    index.ok(),
                    "{label}: the second repair changes nothing"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 20);
}

/// **Where the index cannot say, an incomplete record stays a leftover** (else a first write of a new repository stopped half way would be damage): a fresh repository whose containers hold the first
/// `cut` bytes of another repository's first record, with the index empty or missing, as a first write stopped at that byte leaves them. `verify` exits 0 at every byte of every container's first record
/// (2,158 cases in the sweep `firstwrite.sh`; the test samples every 7th byte and the two ends). **Red control:** a first write counted as damage whenever its last record reads as cut short, whatever the index says, turns it red.
#[test]
fn a_first_write_stopped_at_any_byte_with_an_index_that_cannot_say_is_a_leftover() {
    let donor = repo_with("s3a-first-donor", 1);
    let mut cases = 0;
    for kind in ["blob", "patch", "block", "ref-state"] {
        let bytes = std::fs::read(container(&donor, kind)).unwrap();
        let (_, body_len) = records(&container(&donor, kind))[0];
        let frame_len = 50 + body_len;
        let cuts: Vec<usize> = (1..frame_len)
            .filter(|cut| cut % 7 == 0 || *cut == 1 || *cut == frame_len - 1)
            .collect();
        for cut in cuts {
            for how in ["emptied", "missing"] {
                let repo = support::unique_repo("s3a-first");
                support::init(&repo);
                std::fs::write(container(&repo, kind), &bytes[..cut]).unwrap();
                damage_index(&repo, how);
                assert_eq!(
                    verify_code(&repo),
                    Some(0),
                    "{kind} cut at {cut}/{frame_len}, index {how}"
                );
                cases += 1;
                let _ = std::fs::remove_dir_all(&repo);
            }
        }
    }
    assert!(cases > 200, "{cases} cases");
}
