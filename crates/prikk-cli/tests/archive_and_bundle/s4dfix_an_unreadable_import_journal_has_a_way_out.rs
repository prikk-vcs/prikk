//! 0.70.0 Series 4d-fix §4: **an archive import journal that does not read has a way out** (`archive/import.rs`: `write_journal`, `cancel_unreadable_journal`; `import_journal_marker.rs`).
//!
//! Before: a journal cut short by a full disk (or any torn or damaged one) refused every writer and every import, and **both ways the refusal named refused** (*run the same import again*,
//! *--cancel-import*). Now: a write that fails puts the file back (4.1, so a full disk leaves *no import began*), and a journal that is not empty and does not decode (too short, wrong checksum,
//! wrong magic) is cancelled by its own id: the first 16 hex characters of the SHA-256 of its bytes. The cancel **saves the bytes to the recovery log, empties the journal and touches nothing
//! else**; `prikk verify` and `prikk doctor` then name what the import left; the same import runs again. A journal of a **newer version** still refuses and names that prikk.
//!
//! | state | writers, the import, `doctor` | `--cancel-import <id>` | held by |
//! |---|---|---|---|
//! | a write cut short by a file-size limit | nothing to refuse: the file is back to empty | n/a | [`a_journal_write_cut_short_leaves_no_import_begun`] (unix), the store test `a_journal_write_that_fails_is_put_back_to_empty` (every platform) |
//! | a journal that does not read, hand-made (1, 41, 42, 400 bytes; zero-filled; wrong magic) | the one sentence, with the id | saves, empties | [`a_journal_that_does_not_read_has_one_way_out`] (every platform) |
//! | a **real** journal torn or damaged at 1, 41, 42, 400 bytes, whole less one byte, zero-filled (a begun import's) | the same | the same, then the same import, `verify` 0 | [`a_begun_imports_journal_that_was_cut_is_cancelled_and_the_import_runs_again`] (unix: a kill) |
//! | a begun import that had published a ref's pointer ahead of its log | the same | the same, then what `verify` names | [`a_begun_import_whose_ref_pointer_leads_its_log_and_whose_journal_was_cut`] (unix) |
//! | a journal of a newer version | today's sentence (it reads as far as its version) | refuses, naming that prikk, writes nothing | [`a_journal_of_a_newer_version_is_still_refused_by_name`] (every platform) |
//! | a wrong id | | refuses, naming the real id, writes nothing | [`a_wrong_id_names_the_real_one_and_writes_nothing`] |

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::s4d_the_import_journal_is_never_a_new_name::{
    a_receiver, an_archive_of_a_sender, journal, run, text, verify_is_zero,
};
use crate::support;

/// The id the sentences name: the first 16 hex characters of the SHA-256 of the journal's bytes.
fn the_id_of(bytes: &[u8]) -> String {
    prikk_hash::to_hex(&prikk_hash::sha256(bytes))
        .chars()
        .take(16)
        .collect()
}

/// The command a refusal names, as it is written: the text between the backticks that begins `prikk doctor --cancel-import`.
fn the_command_the_refusal_names(said: &str) -> Vec<String> {
    let start = said
        .find("`prikk doctor --cancel-import")
        .unwrap_or_else(|| panic!("the refusal names no cancel: {said}"))
        + 1;
    let end = said[start..].find('`').unwrap() + start;
    said[start..end]
        .split_whitespace()
        .skip(1)
        .map(str::to_string)
        .collect()
}

/// **The one way out, walked** for a repository whose journal holds `bytes` (which does not read): a writer refuses in the one sentence, so do the import and `doctor`; the cancel's plan writes
/// nothing; a wrong id is refused; **the refusal's own command, run as written,** saves the bytes to the recovery log and empties the journal; `doctor --recovery-restore` of that run is refused (the
/// journal is not on the repair list, so the unreadable journal is never brought back); `verify` is 0; and the same import runs, ends and `verify` is 0.
fn the_one_way_out(repo: &Path, archive: &Path, what: &str) {
    let bytes = std::fs::read(journal(repo)).unwrap();
    let id = the_id_of(&bytes);

    let refused = support::commit(repo, "heads/main", "w");
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{what}: {said}");
    assert!(said.contains("does not read"), "{what}: {said}");
    assert!(said.contains(&format!("id {id}")), "{what}: {said}");
    assert!(
        said.contains(&format!("`prikk doctor --cancel-import {id}`")),
        "{what}: {said}"
    );
    assert!(
        !said.contains("run the same import again (it resumes"),
        "{what}: no way that refuses: {said}"
    );

    // The import's own refusal is the same sentence.
    let import = run(repo, &["archive", "import", archive.to_str().unwrap()]);
    assert_ne!(import.status.code(), Some(0), "{what}: {}", text(&import));
    assert!(
        text(&import).contains("does not read") && text(&import).contains(&format!("id {id}")),
        "{what}: {}",
        text(&import)
    );
    assert!(
        !text(&import).contains("failed its own checksum"),
        "{what}: {}",
        text(&import)
    );

    // `doctor` names it as what it is, not as an import that *may have written some objects, but landed no ref*.
    let doctor = run(repo, &["doctor"]);
    let listed = text(&doctor);
    assert!(
        listed.contains("PRIKK-DOCTOR-INTERRUPTED-IMPORT"),
        "{what}: {listed}"
    );
    assert!(
        listed.contains("does not read") && listed.contains(&id),
        "{what}: {listed}"
    );
    assert!(
        listed.contains(&format!("prikk doctor --cancel-import {id}")),
        "{what}: {listed}"
    );
    assert!(!listed.contains("landed no ref"), "{what}: {listed}");

    // A wrong id names the real one and writes nothing.
    let wrong = run(repo, &["doctor", "--cancel-import", "0000000000000000"]);
    assert_eq!(wrong.status.code(), Some(1), "{what}: {}", text(&wrong));
    assert!(
        text(&wrong).contains(&format!("the one present has id {id}")),
        "{what}: {}",
        text(&wrong)
    );
    assert_eq!(
        std::fs::read(journal(repo)).unwrap(),
        bytes,
        "{what}: a wrong id writes nothing"
    );

    // `--plan-only` says the same and writes nothing.
    let mut plan = the_command_the_refusal_names(&said);
    plan.push("--plan-only".to_string());
    let plan: Vec<&str> = plan.iter().map(String::as_str).collect();
    let planned = run(repo, &plan);
    assert_eq!(planned.status.code(), Some(0), "{what}: {}", text(&planned));
    assert!(
        text(&planned).contains("did not read") && text(&planned).contains("plan only"),
        "{what}: {}",
        text(&planned)
    );
    assert_eq!(
        std::fs::read(journal(repo)).unwrap(),
        bytes,
        "{what}: --plan-only writes nothing"
    );
    assert!(
        !repo.join(".prikk/recovery/log").exists()
            || std::fs::metadata(repo.join(".prikk/recovery/log"))
                .unwrap()
                .len()
                == 0,
        "{what}: --plan-only saves nothing"
    );

    // The refusal's own command, as written.
    let command = the_command_the_refusal_names(&said);
    let command: Vec<&str> = command.iter().map(String::as_str).collect();
    let cancelled = run(repo, &command);
    assert_eq!(
        cancelled.status.code(),
        Some(0),
        "{what}: {}",
        text(&cancelled)
    );
    assert!(
        text(&cancelled).contains("bytes saved to"),
        "{what}: {}",
        text(&cancelled)
    );
    assert_eq!(
        std::fs::metadata(journal(repo)).unwrap().len(),
        0,
        "{what}: emptied, and kept"
    );

    // The bytes are in the recovery log; a restore never brings the journal back.
    let listing = text(&run(repo, &["doctor", "--recovery-list"]));
    assert!(
        listing.contains("import/journal") && listing.contains(&format!("{} bytes", bytes.len())),
        "{what}: {listing}"
    );
    let run_id = listing
        .lines()
        .find_map(|line| line.strip_prefix("run "))
        .and_then(|rest| rest.split(':').next())
        .unwrap_or_else(|| panic!("{what}: no run in {listing}"))
        .to_string();
    let restore = run(
        repo,
        &["doctor", "--recovery-restore", &run_id, "--plan-only"],
    );
    assert_ne!(restore.status.code(), Some(0), "{what}: {}", text(&restore));
    assert!(
        text(&restore).contains("a restore does not write import/journal"),
        "{what}: {}",
        text(&restore)
    );

    verify_is_zero(repo, &format!("{what}: after the cancel"));
    assert!(
        !text(&run(repo, &["doctor"])).contains("INTERRUPTED"),
        "{what}"
    );
    let again = run(repo, &["archive", "import", archive.to_str().unwrap()]);
    assert_eq!(again.status.code(), Some(0), "{what}: {}", text(&again));
    assert_eq!(std::fs::metadata(journal(repo)).unwrap().len(), 0, "{what}");
    verify_is_zero(repo, &format!("{what}: after the same import"));
}

/// **4.2 on every platform**, with journals made by hand: the five ways a journal does not read. **Red control:** `cancel_unreadable_journal` taken out (the cancel refuses again), or the id
/// not the SHA-256 one (a journal shorter than its header has none).
#[test]
fn a_journal_that_does_not_read_has_one_way_out() {
    let archive = an_archive_of_a_sender("s4dfix-hand-sender");
    let body_of_a_right_checksum = {
        let mut body = b"NOTAJRNL".to_vec();
        body.extend_from_slice(&[0u8; 2 + 32 + 2]);
        let checksum = prikk_hash::sha256(&body);
        body.extend_from_slice(&checksum);
        body
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("one byte", b"P".to_vec()),
        (
            "41 bytes (a byte short of the header's identity)",
            b"PRIMPJ01".iter().copied().cycle().take(41).collect(),
        ),
        (
            "42 bytes (the header, no body)",
            b"PRIMPJ01".iter().copied().cycle().take(42).collect(),
        ),
        ("400 bytes of something else", vec![0xAB; 400]),
        ("882 zero bytes", vec![0; 882]),
        (
            "the right checksum and another magic",
            body_of_a_right_checksum,
        ),
    ];
    for (what, bytes) in cases {
        let repo = a_receiver("s4dfix-hand");
        std::fs::write(journal(&repo), &bytes).unwrap();
        the_one_way_out(&repo, &archive, what);
        let _ = std::fs::remove_dir_all(repo);
    }
    let _ = std::fs::remove_file(archive);
}

/// **A journal of a newer version** has the right checksum and magic, so it is not this: it refuses, naming that prikk, and the cancel writes nothing.
#[test]
fn a_journal_of_a_newer_version_is_still_refused_by_name() {
    let repo = a_receiver("s4dfix-newer");
    let mut body = b"PRIMPJ01".to_vec();
    body.extend_from_slice(&4_u16.to_be_bytes());
    body.extend_from_slice(&[7u8; 32]);
    body.extend_from_slice(&[0u8; 2]);
    let checksum = prikk_hash::sha256(&body);
    body.extend_from_slice(&checksum);
    std::fs::write(journal(&repo), &body).unwrap();
    let refused = run(
        &repo,
        &["doctor", "--cancel-import", &prikk_hash::to_hex(&[7u8; 8])],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let real_id = prikk_hash::to_hex(&[7u8; 32])
        .chars()
        .take(16)
        .collect::<String>();
    let by_id = run(&repo, &["doctor", "--cancel-import", &real_id]);
    assert_eq!(by_id.status.code(), Some(1), "{}", text(&by_id));
    assert!(
        text(&by_id).contains("was written by a newer prikk"),
        "{}",
        text(&by_id)
    );
    assert!(!text(&by_id).contains("does not read"), "{}", text(&by_id));
    assert_eq!(
        std::fs::read(journal(&repo)).unwrap(),
        body,
        "nothing was written"
    );
    assert!(
        !repo.join(".prikk/recovery/log").exists()
            || std::fs::metadata(repo.join(".prikk/recovery/log"))
                .unwrap()
                .len()
                == 0
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// **A wrong id** is refused, names the real one, and writes nothing (the id is the SHA-256 one for a journal that does not read, the archive's for one that reads).
#[test]
fn a_wrong_id_names_the_real_one_and_writes_nothing() {
    let repo = a_receiver("s4dfix-wrong-id");
    std::fs::write(journal(&repo), b"half a journal").unwrap();
    let real = the_id_of(b"half a journal");
    let wrong = run(&repo, &["doctor", "--cancel-import", "ffffffffffffffff"]);
    assert_eq!(wrong.status.code(), Some(1), "{}", text(&wrong));
    assert!(
        text(&wrong).contains(&format!("the one present has id {real}")),
        "{}",
        text(&wrong)
    );
    assert_eq!(std::fs::read(journal(&repo)).unwrap(), b"half a journal");
    let _ = std::fs::remove_dir_all(repo);
}

#[cfg(unix)]
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// An `sh` command that runs `prikk` with a file-size limit of `blocks` 512-byte blocks and `SIGXFSZ` ignored (so a write past the limit is a short write and then `EFBIG`, which is what a full
/// disk is), in `repo`, with the harness's environment.
#[cfg(unix)]
fn prikk_with_a_file_size_limit(repo: &Path, blocks: u32, args: &[&str]) -> std::process::Output {
    let template = support::prikk(repo);
    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(format!(
            "trap '' 25; ulimit -f {blocks}; exec \"$0\" \"$@\""
        ))
        .arg(template.get_program())
        .args(args)
        .current_dir(repo);
    for (key, value) in template.get_envs() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    command.output().unwrap()
}

/// **4.1: the write that fails puts the file back.** A file-size limit of one block (512 bytes) cuts the journal's one write short (a journal of this archive is more than that); the import
/// fails, **the journal is empty again** (no import began), `verify` is 0, `doctor` names no import, and the same import works once there is room. **Red control:** the truncation taken out of
/// `write_journal`'s error path leaves a 512-byte prefix and every writer refuses.
#[cfg(unix)]
#[test]
fn a_journal_write_cut_short_leaves_no_import_begun() {
    let archive = an_archive_of_a_sender("s4dfix-limit-sender");
    let repo = a_receiver("s4dfix-limit");
    let cut =
        prikk_with_a_file_size_limit(&repo, 1, &["archive", "import", archive.to_str().unwrap()]);
    assert_eq!(
        cut.status.code(),
        Some(1),
        "the fixture: the import fails: {}",
        text(&cut)
    );
    assert!(
        text(&cut).contains("File too large"),
        "the fixture: the write was cut short: {}",
        text(&cut)
    );
    assert_eq!(
        std::fs::metadata(journal(&repo)).unwrap().len(),
        0,
        "the file is put back to empty"
    );
    verify_is_zero(&repo, "after the cut-short write");
    assert!(!text(&run(&repo, &["doctor"])).contains("INTERRUPTED"));
    std::fs::write(repo.join("w.txt"), b"w\n").unwrap();
    support::ok(&support::commit(&repo, "heads/main", "w"), "a writer works");
    let again = run(&repo, &["archive", "import", archive.to_str().unwrap()]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again));
    verify_is_zero(&repo, "after the same import");
    let _ = std::fs::remove_file(archive);
    let _ = std::fs::remove_dir_all(repo);
}

/// **4.2, a begun import whose journal was then cut** (before any ref is published: the import was killed after its second object). The journal is a real one; it is cut at 1, 41, 42 and 400
/// bytes, whole less one byte, and zero-filled to its length; each is walked ([`the_one_way_out`]) to the same import and `verify` 0. **Red control:** as for the hand-made ones.
#[cfg(unix)]
#[test]
fn a_begun_imports_journal_that_was_cut_is_cancelled_and_the_import_runs_again() {
    use super::s4d_the_import_journal_is_never_a_new_name::{
        killed_import, unlock_what_a_kill_left,
    };
    let archive = an_archive_of_a_sender("s4dfix-begun-sender");
    let begun = a_receiver("s4dfix-begun");
    let mut child = killed_import(&begun, &archive, "s4dfix-begun");
    child.kill().expect("SIGKILL");
    let _ = child.wait();
    unlock_what_a_kill_left(&begun);
    let whole = std::fs::read(journal(&begun)).unwrap();
    assert!(
        whole.len() > 400,
        "the fixture: a real journal ({} bytes)",
        whole.len()
    );
    let cuts: Vec<(String, Vec<u8>)> = vec![
        ("cut at 1".to_string(), whole[..1].to_vec()),
        ("cut at 41".to_string(), whole[..41].to_vec()),
        ("cut at 42".to_string(), whole[..42].to_vec()),
        ("cut at 400".to_string(), whole[..400].to_vec()),
        (
            "whole less one byte".to_string(),
            whole[..whole.len() - 1].to_vec(),
        ),
        ("zero-filled".to_string(), vec![0; whole.len()]),
    ];
    for (what, bytes) in cuts {
        let repo =
            std::env::temp_dir().join(format!("s4dfix-begun-copy-{}", support::unique_suffix()));
        copy_tree(&begun, &repo);
        std::fs::write(journal(&repo), &bytes).unwrap();
        the_one_way_out(
            &repo,
            &archive,
            &format!("a begun import's journal, {what}"),
        );
        let _ = std::fs::remove_dir_all(repo);
    }
    let _ = std::fs::remove_file(archive);
    let _ = std::fs::remove_dir_all(begun);
}
