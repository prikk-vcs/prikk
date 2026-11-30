//! 0.61.0 Series 2 part 5: RFC 172 §4's four rows for a transition, each through the compiled binary. **A transition is one append** to
//! `trust/transitions.container` (the snapshot is not rewritten once a chain exists).
//!
//! | killed | state | way out | held by |
//! |---|---|---|---|
//! | before the append | unchanged | repeat the command | the real-kill sweep (`trust_maintainer_add`, `trust_maintainer_remove`: every ordinal) |
//! | inside the append | a torn tail | writers refuse and name `doctor --repair-tails`, which truncates it | [`a_torn_tail_is_refused_by_writers_and_truncated_by_repair_tails`] |
//! | after the append | done | a repeat finds the record and writes nothing | [`a_repeat_after_the_append_writes_nothing`], and the sweep |
//! | a damaged record inside the chain | `PRIKK-TRUST-CHAIN-BROKEN` | writers fail closed; `doctor` names it; no automatic repair | [`a_damaged_record_inside_the_chain_is_never_repaired_automatically`] |
//!
//! **The sweep kills at a syscall boundary and never tears a write**, so a torn tail is planted here as bytes (a real frame, cut) and a second, deliberately broken
//! writer (a record appended in two steps) is how its control showed the sweep can carry a torn tail through the named repair
//! (`.git-exclude/logs/0.61.0-series-2/red-control-part5-*.log`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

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

fn container(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

const KEY_A: &str = "8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c";
const KEY_B: &str = "7932d43f16f14de409b93577edb2c40ddc55f475e50a260a4d8ed40cc58e9164";

fn add(repo: &Path, id: &str, key: &str) -> Output {
    run(
        repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            id,
            "--public-key",
            key,
        ],
    )
}

fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"hello\n", "genesis");
    support::ok(&add(&repo, "first", KEY_A), "a first transition");
    repo
}

/// **Inside the append: a torn tail.** The sound prefix still reads and `verify` warns (a tail alone is never a failure); every writer refuses, naming the tail's
/// offset and `doctor --repair-tails`, and writes nothing; `--repair-tails --plan-only` says what it would cut; the repair truncates **only** the torn bytes, saving them in
/// the recovery log first; and afterwards the same command succeeds and the chain is whole.
#[test]
fn a_torn_tail_is_refused_by_writers_and_truncated_by_repair_tails() {
    let repo = repository("s2p5-torn");
    let sound = std::fs::read(container(&repo)).unwrap();
    // A real frame, cut: what a kill inside the append leaves.
    let scratch = repository("s2p5-torn-donor");
    support::ok(&add(&scratch, "second", KEY_B), "a donor transition");
    let donor = std::fs::read(container(&scratch)).unwrap();
    let last_frame = &donor[sound.len()..];
    let mut torn = sound.clone();
    torn.extend_from_slice(&last_frame[..last_frame.len() / 2]);
    std::fs::write(container(&repo), &torn).unwrap();
    let cut = torn.len() - sound.len();

    let verify = run(&repo, &["verify"]);
    assert_eq!(
        verify.status.code(),
        Some(0),
        "a tail alone never fails verify: {}",
        text(&verify)
    );
    assert!(
        text(&verify).contains(&format!(
            "warning: trust chain has an incomplete tail at byte offset {} ({cut} byte(s)); run `prikk doctor --repair-tails`",
            sound.len()
        )),
        "{}",
        text(&verify)
    );
    for refused in [
        add(&repo, "second", KEY_B),
        run(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "first"],
        ),
    ] {
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        let said = text(&refused);
        assert!(
            said.contains("the trust chain has an incomplete tail"),
            "{said}"
        );
        assert!(
            said.contains(&format!("byte offset {}", sound.len())),
            "{said}"
        );
        assert!(said.contains("prikk doctor --repair-tails"), "{said}");
        assert!(said.contains("nothing was applied"), "{said}");
    }
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        torn,
        "a refused writer writes nothing"
    );

    let plan = run(&repo, &["doctor", "--repair-tails", "--plan-only"]);
    assert_eq!(plan.status.code(), Some(0), "{}", text(&plan));
    assert!(
        text(&plan).contains(&format!(
            "trust chain: would truncate {cut} trailing byte(s)"
        )),
        "{}",
        text(&plan)
    );
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        torn,
        "a plan writes nothing"
    );

    let repaired = run(&repo, &["doctor", "--repair-tails"]);
    assert_eq!(repaired.status.code(), Some(0), "{}", text(&repaired));
    assert!(
        text(&repaired).contains(&format!("trust chain: truncated {cut} trailing byte(s)")),
        "{}",
        text(&repaired)
    );
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        sound,
        "only the torn bytes were cut"
    );
    let listed = text(&run(&repo, &["doctor", "--recovery-list"]));
    assert!(
        listed.contains("transitions.container"),
        "the cut bytes are in the recovery log: {listed}"
    );

    support::ok(
        &add(&repo, "second", KEY_B),
        "the same command, after the repair",
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// **After the append: done.** A repeat of `add` or `remove` finds the change made and writes nothing: the container is byte for byte what it was, and the
/// command's own words are the idempotent ones.
#[test]
fn a_repeat_after_the_append_writes_nothing() {
    let repo = repository("s2p5-repeat");
    support::ok(&add(&repo, "second", KEY_B), "add");
    let after_add = std::fs::read(container(&repo)).unwrap();
    let repeated = add(&repo, "second", KEY_B);
    support::ok(&repeated, "the repeated add");
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        after_add,
        "a repeated add writes nothing"
    );
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "second"],
        ),
        "remove",
    );
    let after_remove = std::fs::read(container(&repo)).unwrap();
    assert!(after_remove.len() > after_add.len());
    let repeated = run(
        &repo,
        &["trust", "maintainer", "remove", "--key-id", "second"],
    );
    support::ok(&repeated, "the repeated remove");
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        after_remove,
        "a repeated remove writes nothing"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// **A damaged record inside the chain.** Writers fail closed, `verify` and `doctor` name `PRIKK-TRUST-CHAIN-BROKEN` and the sound-copy sequence, and **`--repair-tails`
/// refuses and changes nothing**: nothing repairs a chain automatically, because that would change what is trusted.
#[test]
fn a_damaged_record_inside_the_chain_is_never_repaired_automatically() {
    let repo = repository("s2p5-damaged");
    support::ok(
        &add(&repo, "second", KEY_B),
        "a second transition (so a sound frame follows the damage)",
    );
    let mut bytes = std::fs::read(container(&repo)).unwrap();
    bytes[60] ^= 0xFF;
    std::fs::write(container(&repo), &bytes).unwrap();
    let before = support::store_bytes(&repo);
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{}",
        text(&verify)
    );
    assert!(
        text(&verify).contains("sound-copy sequence"),
        "{}",
        text(&verify)
    );
    let doctor = text(&run(&repo, &["doctor"]));
    assert!(
        doctor.contains("PRIKK-TRUST-CHAIN-BROKEN") && doctor.contains("sound-copy sequence"),
        "{doctor}"
    );
    let repair = run(&repo, &["doctor", "--repair-tails"]);
    assert_eq!(repair.status.code(), Some(1), "{}", text(&repair));
    assert!(
        text(&repair).contains("trust chain"),
        "the refusal names the file: {}",
        text(&repair)
    );
    assert!(
        text(&repair).contains("nothing was touched"),
        "{}",
        text(&repair)
    );
    assert!(
        support::store_bytes(&repo) == before,
        "nothing repairs a damaged chain"
    );
    let _ = std::fs::remove_dir_all(&repo);
}
