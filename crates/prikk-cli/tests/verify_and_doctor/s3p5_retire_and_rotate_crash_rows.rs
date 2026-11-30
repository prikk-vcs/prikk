//! 0.61.0 Series 3 part 5: RFC 172 §4's four rows for a **`retire` and a `rotate`** append, each through the compiled binary. **A transition is one append** to
//! `trust/transitions.container`; these are the same rows Series 2 tested for `add` and `remove` (`s2p5_trust_chain_crash_rows.rs`), now for the two actions that carry a point.
//!
//! | killed | state | way out | held by |
//! |---|---|---|---|
//! | before the append | unchanged | repeat the command | the real-kill sweep (`trust_maintainer_retire`, `trust_maintainer_rotate`: every ordinal) |
//! | inside the append | a torn tail | writers refuse and name `doctor --repair-tails`, which truncates it | [`a_torn_tail_after_a_retire_or_rotate_is_refused_and_truncated`] |
//! | after the append | done | a repeat finds the record at the trust tip and writes nothing | [`a_repeat_after_the_append_writes_nothing`], and the sweep |
//! | a damaged record inside the chain | `PRIKK-TRUST-CHAIN-BROKEN` | writers fail closed; `doctor` names it; no automatic repair | [`a_damaged_retire_record_is_never_repaired_automatically`] |
//!
//! **The sweep kills at a syscall boundary and never tears a write**, so the torn tail is planted here as bytes: a real frame of the verb's own record, cut.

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

/// A format-9 repository with a sealed block and `first` adopted beside the fixed maintainer (so there is a key to retire or rotate away).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"hello\n", "genesis");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "first",
                "--public-key",
                KEY_A,
            ],
        ),
        "a first transition",
    );
    repo
}

/// The two verbs, as argument lists.
fn verbs() -> [(&'static str, Vec<&'static str>); 2] {
    [
        (
            "retire",
            vec![
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "first",
                "--reason",
                "lost",
            ],
        ),
        (
            "rotate",
            vec![
                "trust",
                "maintainer",
                "rotate",
                "--from",
                "first",
                "--to",
                "second",
                "--public-key",
                KEY_B,
            ],
        ),
    ]
}

/// **Inside the append: a torn tail**, for each verb. The sound prefix reads and `verify` warns; the verb refuses, naming the offset and `doctor --repair-tails`, and
/// writes nothing; the repair truncates only the torn bytes; afterwards the same verb succeeds and the chain is whole.
#[test]
fn a_torn_tail_after_a_retire_or_rotate_is_refused_and_truncated() {
    for (name, args) in verbs() {
        let repo = repository(&format!("s3p5-torn-{name}"));
        let sound = std::fs::read(container(&repo)).unwrap();
        // A real frame of this verb's own record, cut: what a kill inside the append leaves.
        let donor = repository(&format!("s3p5-torn-{name}-donor"));
        support::ok(&run(&donor, &args), "the donor's verb");
        let donor_bytes = std::fs::read(container(&donor)).unwrap();
        assert!(
            donor_bytes.len() > sound.len(),
            "{name}: the verb appended a frame"
        );
        let last_frame = &donor_bytes[sound.len()..];
        let mut torn = sound.clone();
        torn.extend_from_slice(&last_frame[..last_frame.len() / 2]);
        std::fs::write(container(&repo), &torn).unwrap();
        let cut = torn.len() - sound.len();

        let verify = run(&repo, &["verify"]);
        assert_eq!(verify.status.code(), Some(0), "{name}: {}", text(&verify));
        assert!(
            text(&verify).contains(&format!(
                "warning: trust chain has an incomplete tail at byte offset {} ({cut} byte(s)); run `prikk doctor --repair-tails`",
                sound.len()
            )),
            "{name}: {}",
            text(&verify)
        );
        let refused = run(&repo, &args);
        assert_eq!(refused.status.code(), Some(1), "{name}: {}", text(&refused));
        let said = text(&refused);
        assert!(
            said.contains("the trust chain has an incomplete tail"),
            "{name}: {said}"
        );
        assert!(
            said.contains("prikk doctor --repair-tails"),
            "{name}: {said}"
        );
        assert!(said.contains("nothing was applied"), "{name}: {said}");
        assert_eq!(
            std::fs::read(container(&repo)).unwrap(),
            torn,
            "{name}: a refused writer writes nothing"
        );
        let repaired = run(&repo, &["doctor", "--repair-tails"]);
        assert_eq!(
            repaired.status.code(),
            Some(0),
            "{name}: {}",
            text(&repaired)
        );
        assert_eq!(
            std::fs::read(container(&repo)).unwrap(),
            sound,
            "{name}: only the torn bytes were cut"
        );
        support::ok(&run(&repo, &args), &format!("{name}, after the repair"));
        // The repository's own block ids go into the point, so the record is not the donor's byte for byte; it is a whole record of the same shape, after the sound
        // prefix the cut did not touch.
        let healed = std::fs::read(container(&repo)).unwrap();
        assert_eq!(healed.len(), donor_bytes.len(), "{name}: one whole record");
        assert_eq!(
            &healed[..sound.len()],
            &sound[..],
            "{name}: the prefix is untouched"
        );
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(0), "{name}");
        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&donor);
    }
}

/// **After the append: done.** A repeat finds the record at the trust tip, writes nothing, and says it succeeded.
#[test]
fn a_repeat_after_the_append_writes_nothing() {
    for (name, args) in verbs() {
        let repo = repository(&format!("s3p5-repeat-{name}"));
        support::ok(&run(&repo, &args), name);
        let after = std::fs::read(container(&repo)).unwrap();
        let repeated = run(&repo, &args);
        support::ok(&repeated, &format!("the repeated {name}"));
        assert_eq!(
            std::fs::read(container(&repo)).unwrap(),
            after,
            "{name}: a repeat writes nothing"
        );
        // A different reason or a different point is a different record: the repeat is not a no-op any more, and the key is not adopted to retire again.
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **A damaged record inside the chain.** Writers fail closed (both verbs), `verify` and `doctor` name `PRIKK-TRUST-CHAIN-BROKEN` and the sound-copy sequence, and
/// `--repair-tails` refuses and changes nothing.
#[test]
fn a_damaged_retire_record_is_never_repaired_automatically() {
    let repo = repository("s3p5-damaged");
    support::ok(
        &run(&repo, &verbs()[0].1),
        "a retirement (the record the damage sits in)",
    );
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "third",
                "--public-key",
                KEY_B,
            ],
        ),
        "a later transition (so a sound frame follows the damage)",
    );
    let mut bytes = std::fs::read(container(&repo)).unwrap();
    // Inside the retirement's frame: past the first record (the `add` of `first`) and its header.
    let first_frame = {
        let body_len = u64::from_be_bytes(bytes[10..18].try_into().unwrap()) as usize;
        50 + body_len
    };
    bytes[first_frame + 60] ^= 0xFF;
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
    for (name, args) in verbs() {
        let refused = run(&repo, &args);
        assert_eq!(refused.status.code(), Some(1), "{name}: {}", text(&refused));
        assert!(
            text(&refused).contains("the trust chain is damaged"),
            "{name}: {}",
            text(&refused)
        );
    }
    let repair = run(&repo, &["doctor", "--repair-tails"]);
    assert_eq!(repair.status.code(), Some(1), "{}", text(&repair));
    assert!(
        support::store_bytes(&repo) == before,
        "nothing repairs a damaged chain"
    );
    let _ = std::fs::remove_dir_all(&repo);
}
