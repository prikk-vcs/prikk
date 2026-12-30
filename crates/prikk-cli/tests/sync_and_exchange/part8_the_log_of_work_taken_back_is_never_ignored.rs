//! 0.73.0 step 1, part 8: **the log of work taken back (`.prikk/unaccepted.container`) is never silently ignored**, through the compiled binary.
//!
//! A log that holds a byte under a marker below 12 is a contradiction: `verify` exits 1 and every command that must know what was taken back refuses (an archive, `sync seal`, `sync pending`);
//! `commit` and `seal` go on. The one way out is `prikk format upgrade --to 12` (or `prikk format upgrade` where the marker is lost), which restores the marker **whatever the log holds** and
//! then names the log's own way out (`prikk doctor --repair-tails` over an incomplete end, `prikk doctor --unaccept-all` over damage). No sentence says to move the log aside: that brings
//! the withdrawn work back. An incomplete record at the end of a log (format 12) stops `sync seal` and `archive export`, and `sync pending` and `--repair-tails` say the last command may not
//! have been done.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::s3_sync_unaccept::{Actor, log_path, two_records};
use crate::support;

/// What the log holds before the marker is moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Log {
    Sound,
    Torn,
    Damaged,
}

/// A format-12 owner with two records (work taken back), its log changed as `log` says, and its marker set to `marker` (`None`: lost).
fn contradiction(tag: &str, log: Log, marker: Option<&str>) -> Actor {
    let (owner, _colleague, _artifact, _ids, _claim) = two_records(tag);
    let path = log_path(&owner);
    let mut bytes = std::fs::read(&path).unwrap();
    match log {
        Log::Sound => {}
        Log::Torn => bytes.truncate(bytes.len() - 10),
        Log::Damaged => {
            let middle = bytes.len() / 4;
            *bytes.get_mut(middle).unwrap() ^= 0xFF;
        }
    }
    std::fs::write(&path, &bytes).unwrap();
    match marker {
        Some(text) => std::fs::write(owner.dir.join(".prikk/FORMAT"), text).unwrap(),
        None => std::fs::remove_file(owner.dir.join(".prikk/FORMAT")).unwrap(),
    }
    owner
}

fn exit_of(actor: &Actor, args: &[&str]) -> i32 {
    actor.run(args).status.code().unwrap()
}

fn said_by(actor: &Actor, args: &[&str]) -> String {
    super::s3_sync_unaccept::text_of(&actor.run(args))
}

/// The way out a sentence names, as it stands: the backticked command, typed back.
fn typed(sentence: &str, command: &str) -> Vec<String> {
    assert!(
        sentence.contains(&format!("`{command}`")) || sentence.contains(command),
        "the sentence names `{command}`: {sentence}"
    );
    command
        .split_whitespace()
        .skip(1)
        .map(str::to_string)
        .collect()
}

/// **Every marker that reads below 12, over every log that is not empty: the contradiction is said, and the one command ends it.** For each of 6, 9, 10, 11 (and a lost marker): `verify` exits
/// 1 and says the log contradicts the marker and names `prikk format upgrade --to 12` (`prikk format upgrade` where the marker is lost); an archive and `sync seal` refuse; `commit` and `seal` go
/// on; the sentence says **not** to move the log aside; the command typed as it stands restores the marker 12 and leaves the log's bytes as they were. Over a sound log `verify` then exits 0;
/// over an incomplete end it exits 0 and the command's output names `prikk doctor --repair-tails`, which says the last command may not have been done and names `prikk sync pending`; over damage
/// the output names `prikk doctor --unaccept-all`, which leaves `verify` at 0. Fails on the 0.72.0 behaviour (a marker below 12 made the log read as nothing: `verify` 0, the work back in an archive).
#[test]
fn a_log_under_a_marker_below_12_is_a_contradiction_and_one_command_ends_it() {
    for (index, log) in [Log::Sound, Log::Torn, Log::Damaged]
        .into_iter()
        .enumerate()
    {
        for marker in [Some("6\n"), Some("9\n"), Some("10\n"), Some("11\n"), None] {
            let tag = format!("p8-matrix-{index}-{}", marker.map_or("lost", str::trim));
            let actor = contradiction(&tag, log, marker);
            let planted = std::fs::read(log_path(&actor)).unwrap();
            let label = format!("{log:?} / {marker:?}");
            // verify says it
            let said = said_by(&actor, &["verify"]);
            assert_eq!(
                exit_of(&actor, &["verify"]),
                1,
                "{label}: verify fails: {said}"
            );
            // **A marker that is lost, or that reads 6 over trust files no format below 9 writes, is restored by the file**: `prikk format upgrade` (which every sentence names there) reads the
            // log and the chain as proof of 12 and writes it. Every other marker below 12 is a contradiction with its own one command.
            let restores = marker.is_none() || marker == Some("6\n");
            if !restores {
                assert!(
                    said.contains("unaccepted.container")
                        && said.contains("format upgrade --to 12"),
                    "{label}: verify names the one command: {said}"
                );
                assert!(
                    !said.contains("move it aside") && said.contains("Do not move"),
                    "{label}: no sentence says to move the log aside: {said}"
                );
                // every command that must know refuses; commit and seal go on
                let archive = actor.dir.join("p8.archive").display().to_string();
                let refused = actor.refused(&["archive", "export", &archive]);
                assert!(
                    refused.contains("format upgrade --to 12"),
                    "{label}: {refused}"
                );
                assert!(
                    !actor.dir.join("p8.archive").exists(),
                    "{label}: nothing written"
                );
                let refused = actor.refused(&["sync", "pending"]);
                assert!(
                    refused.contains("format upgrade --to 12"),
                    "{label}: {refused}"
                );
                std::fs::write(actor.dir.join("later.txt"), "later\n").unwrap();
                actor.ok(&["commit", "--from-worktree", "-m", "later"]);
                actor.ok(&["seal", "--allow-no-audit", "--ref", "heads/main"]);
            } else {
                assert!(said.contains("format upgrade"), "{label}: {said}");
            }
            // the one command, typed as it stands
            let way = if restores {
                "prikk format upgrade"
            } else {
                "prikk format upgrade --to 12"
            };
            let argv = typed(way, way);
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            let out = actor.ok(&argv);
            assert_eq!(
                std::fs::read(actor.dir.join(".prikk/FORMAT")).unwrap(),
                b"12\n",
                "{label}: the marker is 12: {out}"
            );
            assert_eq!(
                std::fs::read(log_path(&actor)).unwrap(),
                planted,
                "{label}: the log's bytes are as they were"
            );
            assert!(!out.contains("move it aside"), "{label}: {out}");
            match log {
                Log::Sound => {
                    assert_eq!(
                        exit_of(&actor, &["verify"]),
                        0,
                        "{label}: sound log, verify 0"
                    );
                    assert!(
                        !out.contains("prikk doctor"),
                        "{label}: nothing to repair: {out}"
                    );
                }
                Log::Torn => {
                    assert_eq!(
                        exit_of(&actor, &["verify"]),
                        0,
                        "{label}: torn end, verify 0"
                    );
                    let repair = typed(&out, "prikk doctor --repair-tails");
                    let repair: Vec<&str> = repair.iter().map(String::as_str).collect();
                    let said = actor.ok(&repair);
                    assert!(
                        said.contains("may not have been done")
                            && said.contains("prikk sync pending"),
                        "{label}: the repair says the last command may not have been done: {said}"
                    );
                    assert_eq!(exit_of(&actor, &["verify"]), 0, "{label}");
                }
                Log::Damaged => {
                    assert_eq!(
                        exit_of(&actor, &["verify"]),
                        1,
                        "{label}: damage is damage at 12"
                    );
                    let repair = typed(&out, "prikk doctor --unaccept-all");
                    let repair: Vec<&str> = repair.iter().map(String::as_str).collect();
                    actor.ok(&repair);
                    assert_eq!(exit_of(&actor, &["verify"]), 0, "{label}");
                }
            }
        }
    }
}

/// **No taken-back work reaches an archive.** Over a sound log the upgrade ends the contradiction and the archive made after it carries none of the withdrawn work (the file's own text is not in
/// it). Fails if the log read as nothing (the 0.72.0 behaviour: the contradiction ended by *not* reading the log, and the archive carried what was taken back).
#[test]
fn after_the_upgrade_no_taken_back_text_is_in_an_archive() {
    let actor = contradiction("p8-archive", Log::Sound, Some("10\n"));
    // the colleague's files are named for what they hold: `b.txt` holds `b.txt`
    actor.ok(&["format", "upgrade", "--to", "12"]);
    let archive = actor.dir.join("p8-after.archive");
    actor.ok(&["archive", "export", &archive.display().to_string()]);
    let bytes = std::fs::read(&archive).unwrap();
    for name in ["a.txt\n", "b.txt\n", "c.txt\n"] {
        assert!(
            !bytes.windows(name.len()).any(|w| w == name.as_bytes()),
            "the archive carries {name:?}, which was taken back"
        );
    }
}

/// **A file planted in a repository that never had one is a contradiction too** (below 12, with a byte in it), and the one command makes the repository whole at 12 (the log is then read as the
/// log: damaged, if it is not one: `prikk doctor --unaccept-all` is named). Fails if `verify` is 0 over the planted file.
#[test]
fn a_planted_file_where_the_log_goes_is_a_contradiction_and_the_upgrade_names_the_log_way_out() {
    let (owner, _c, _a) = super::s3_sync_unaccept::world("p8-planted", false, &["a.txt"]);
    // damage, not an incomplete end (RFC 164 Rule A): a record of a real log with a byte changed, and the whole record again behind it
    let (donor, _c2, _a2, _ids, _claim) = two_records("p8-planted-donor");
    let record = std::fs::read(log_path(&donor)).unwrap();
    let mut planted = record.clone();
    *planted.get_mut(60).unwrap() ^= 0x55;
    planted.extend_from_slice(&record);
    std::fs::write(log_path(&owner), &planted).unwrap();
    let said = said_by(&owner, &["verify"]);
    assert_eq!(exit_of(&owner, &["verify"]), 1, "{said}");
    assert!(said.contains("format upgrade --to 12"), "{said}");
    let out = owner.ok(&["format", "upgrade", "--to", "12"]);
    assert!(out.contains("prikk doctor --unaccept-all"), "{out}");
    assert_eq!(std::fs::read(log_path(&owner)).unwrap(), planted);
    assert_eq!(exit_of(&owner, &["verify"]), 1, "damage at 12 is damage");
    owner.ok(&["doctor", "--unaccept-all"]);
    assert_eq!(exit_of(&owner, &["verify"]), 0);
}

/// **An empty log under a marker below 12 is what a stopped upgrade leaves** (the log is made before the marker moves): nothing is said and every command works. Fails if it is called a
/// contradiction.
#[test]
fn an_empty_log_under_a_marker_below_12_is_still_what_a_stopped_upgrade_leaves() {
    let (owner, _c, _a) = super::s3_sync_unaccept::world("p8-empty", false, &["a.txt"]);
    std::fs::write(log_path(&owner), b"").unwrap();
    assert_eq!(exit_of(&owner, &["verify"]), 0);
    owner.ok(&["status"]);
    let archive = owner.dir.join("p8-empty.archive");
    owner.ok(&["archive", "export", &archive.display().to_string()]);
}

/// **An incomplete record at the end of the log at 12: `sync seal` and `archive export` refuse** (as `sync accept` and `sync unaccept` do), naming `prikk doctor --repair-tails`; `sync pending`
/// prints a line (and JSON a count) saying the last `sync unaccept` or `sync accept` may not have been done, and the line goes when the end is repaired. Fails if a writer goes on past the end,
/// if `sync pending` is silent, or if the line stays after the repair.
#[test]
fn an_incomplete_end_stops_seal_and_archive_and_pending_says_the_last_command_may_not_have_been_done()
 {
    let actor = contradiction("p8-torn-end", Log::Torn, Some("12\n"));
    let archive = actor.dir.join("p8-torn.archive");
    let refused = actor.refused(&["archive", "export", &archive.display().to_string()]);
    assert!(refused.contains("prikk doctor --repair-tails"), "{refused}");
    assert!(!archive.exists());
    let pending = actor.ok(&["sync", "pending"]);
    assert!(
        pending.contains("note:") && pending.contains("may not have been done"),
        "{pending}"
    );
    let json = actor.pending_json();
    assert!(
        !json.contains("\"unaccepted_log_incomplete_end_bytes\": 0"),
        "{json}"
    );
    assert!(
        json.contains("\"unaccepted_log_incomplete_end_bytes\": "),
        "{json}"
    );
    let said = actor.ok(&["doctor", "--repair-tails"]);
    assert!(
        said.contains("may not have been done") && said.contains("prikk sync pending"),
        "{said}"
    );
    let pending = actor.ok(&["sync", "pending"]);
    assert!(!pending.contains("may not have been done"), "{pending}");
    assert!(
        actor
            .pending_json()
            .contains("\"unaccepted_log_incomplete_end_bytes\": 0")
    );
    actor.ok(&["archive", "export", &archive.display().to_string()]);
}

/// **Each bit of the marker.** A marker read with one bit changed is never a state in which `verify` is 0 over a log that holds records and the repository goes on as if nothing was taken back.
#[test]
fn every_bit_of_the_marker_ends_in_a_refusal_or_a_log_that_is_read() {
    let actor = contradiction("p8-bits", Log::Sound, Some("12\n"));
    let marker = actor.dir.join(".prikk/FORMAT");
    let original = std::fs::read(&marker).unwrap();
    let mut passing = Vec::new();
    for index in 0..original.len() {
        for bit in 0..8 {
            let mut changed = original.clone();
            *changed.get_mut(index).unwrap() ^= 1 << bit;
            std::fs::write(&marker, &changed).unwrap();
            if support::verify(&actor.dir).status.success() {
                passing.push((index, bit, changed.clone()));
            }
        }
    }
    std::fs::write(&marker, &original).unwrap();
    assert!(
        passing.is_empty(),
        "verify passes over a changed marker: {passing:?}"
    );
}
