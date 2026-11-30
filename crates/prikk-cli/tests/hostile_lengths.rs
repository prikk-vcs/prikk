//! RFC 160 P4, at the CLI: **a damaged repository never crashes the tools that diagnose it.**
//!
//! For every container file a repository actually has -- every object container with a record, the object index, the ref log
//! container, the pointer index, the trust and author key containers, the WAL -- the first record's length field is set to 2^62 and
//! `prikk verify` and `prikk doctor` are run on it. Each must **exit with a non-zero status** (an exit status, never a signal: an
//! allocation failure aborts) and **say something** (a finding, not silence). The matrix runs on a **sealed** repository and on an
//! **unsealed** one: on an unsealed repository nothing replays a sealed block's state over the damaged object, which is how a
//! damaged header used to go unreported (`verify` printed `object items: 0 scanned, 0 failed` and exited 0).
//!
//! `PRIKK_HOSTILE_BASELINE_BINARY` names an older binary (0.47.0's); when set, the same matrix runs on it and its results are printed
//! as `BASELINE ...` lines for the round's report (G2). It asserts nothing about the baseline.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

/// One container file of a repository and where its first record's length field sits.
struct Target {
    /// Relative to `.prikk/`.
    relative: String,
    /// Byte offset of the big-endian `u64` body length in the first record's header.
    length_field: usize,
}

/// A frame header is `magic(8) version(2)` and then the length; but the ref container puts the 32-byte ref key first, and the WAL a
/// `seq(8)`. The magic says which (a magic that is none of these is not a container this matrix knows: skipped).
fn length_field_for(magic: &[u8]) -> Option<usize> {
    match magic {
        b"PREFCON1" => Some(8 + 2 + 32),
        b"PWALR001" => Some(8 + 2 + 8),
        m if m.len() == 8 && m.starts_with(b"P") && m.iter().all(|b| b.is_ascii_alphanumeric()) => {
            Some(8 + 2)
        }
        _ => None,
    }
}

fn discover(repo: &Path) -> Vec<Target> {
    let root = repo.join(".prikk");
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if bytes.len() < 50 {
                continue;
            }
            let Some(length_field) = length_field_for(&bytes[..8]) else {
                continue;
            };
            let relative = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            found.push(Target {
                relative,
                length_field,
            });
        }
    }
    found.sort_by(|a, b| a.relative.cmp(&b.relative));
    found
}

/// A second author's seed (any 32 bytes that differ from the harness's).
const SECOND_AUTHOR_SEED_HEX: &str =
    "7373737373737373737373737373737373737373737373737373737373737373";

fn unsealed_repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init_at_format(&repo, 8);
    for index in 0..3 {
        std::fs::write(
            repo.join(format!("f{index}.txt")),
            format!("file {index}\n").repeat(40),
        )
        .unwrap();
    }
    support::ok(&support::commit(&repo, "heads/main", "damage me"), "commit");
    // A **second** commit by a **second** author: the WAL holds two records and the author key index two keys, so that damage to the
    // first of each has a sound record behind it (RFC 160 F3: a partial frame is a torn tail only when nothing sound follows it).
    std::fs::write(repo.join("second.txt"), "the second commit\n").unwrap();
    let second = support::prikk(&repo)
        .env("PRIKK_AUTHOR_KEY_ID", "second-author")
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(SECOND_AUTHOR_SEED_HEX),
        )
        .args(["commit", "--ref", "heads/main", "-m", "second"])
        .output()
        .unwrap();
    support::ok(&second, "second commit");
    repo
}

fn sealed_repository(tag: &str) -> PathBuf {
    let repo = unsealed_repository(tag);
    support::ok(&support::seal(&repo, "heads/main"), "seal");
    support::ok(
        &support::tag_create(&repo, "tags/v1", "heads/main"),
        "tag create",
    );
    repo
}

/// What one run of a command did: an exit status (`None` = ended by a signal) and its combined output.
struct Ran {
    code: Option<i32>,
    text: String,
}

fn run(binary: Option<&Path>, repo: &Path, args: &[&str]) -> Ran {
    let mut command = match binary {
        Some(path) => {
            let mut command = Command::new(path);
            command.current_dir(repo);
            support::isolate_key_environment_for(&mut command, Some(repo));
            command
        }
        None => support::prikk(repo),
    };
    let output = command.args(args).output().unwrap();
    Ran {
        code: output.status.code(),
        text: format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    }
}

fn damage(repo: &Path, target: &Target, claimed: u64) {
    let path = repo.join(".prikk").join(&target.relative);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[target.length_field..target.length_field + 8].copy_from_slice(&claimed.to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
}

const CLAIMED: u64 = 1 << 62;

/// **Rows allowed to exit 0: the object index, on both repository kinds** (RFC 162 rule 1). Before
/// that round these four exited 0 on 0.47.0 as well -- the unsealed WAL, the unsealed object index and
/// the author key index (sealed and unsealed): each reader took a frame that claims more bytes than
/// remain for a *torn tail*, whatever sound records followed it. The fixtures now hold **two** records
/// of each (two queued commits by two authors), so the damaged first record has a sound one behind it;
/// the rule is "a torn tail is a prefix of one frame", and the object index's fixed width makes its
/// damaged header malformed regardless. **A file whose only record is damaged, with nothing behind it,
/// is still indistinguishable from an interrupted append** and stays a tail (the report's ambiguous
/// cases). **RFC 162 rule 1 then widened the object index's own row deliberately**: "the index is
/// never evidence of anything" -- a reader (or, for `doctor --repair-index`, a writer) rebuilds it from
/// the containers instead of refusing, on *any* damage to the index file, structural or otherwise, so
/// `containers/index.container` exits 0 on both repository kinds now. This is not a blind spot: the
/// containers themselves are what `verify` still checks (this fixture's damage never touches them),
/// and `m1_a_queued_patch_referencing_a_damaged_blob_...` (`rfc162_recovery_matrix.rs`) proves the
/// index's own rebuildability does not let a *referenced* object's own damage go unreported.
/// **A fifth row, added by RFC 166: the unsealed commit witness** (`active/default/witness`; a
/// sealed repository has no active witness file -- seal clears it -- so this row never appears for
/// `"sealed"`). RFC 166 §5 row 8, by design: a damaged witness over a WAL that is otherwise wholly
/// sound (this fixture's two queued WAL records are untouched) is a warning, never a refusal --
/// "nothing is at risk (the witness only ever decides tails)" (§5), and the alternative this matrix's
/// own blanket rule would otherwise demand was considered and rejected in the accepted RFC itself:
/// "Refusing on a damaged witness over a sound WAL (row 8): a dead end that protects nothing" (§8).
/// `doctor --repair-tails` rebuilds the witness from the sound WAL rather than refusing over it. The
/// warning line (`print_commit_witness_verdict`) still fires, so this is not a blind spot for the rest
/// of this test's own "say something" half -- only the "non-zero" half is the named exception, the
/// same shape RFC 162 rule 1's object-index rows use below.
const OPEN: &[(&str, &str, &str)] = &[
    (
        "sealed",
        "containers/index.container",
        "RFC 162 rule 1: the object index is a pure cache and no command refuses over damage to it",
    ),
    (
        "unsealed",
        "containers/index.container",
        "RFC 162 rule 1: the object index is a pure cache and no command refuses over damage to it",
    ),
    (
        "unsealed",
        "active/default/witness",
        "RFC 166 §5 row 8: a damaged witness over an otherwise wholly sound WAL is a warning, never \
         a refusal -- nothing is at risk, and `doctor --repair-tails` rebuilds it",
    ),
];

/// One row of the matrix.
struct Row {
    repository: &'static str,
    target: String,
    verify: Ran,
    doctor: Ran,
}

fn matrix(binary: Option<&Path>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (kind, build) in [
        ("sealed", sealed_repository as fn(&str) -> PathBuf),
        ("unsealed", unsealed_repository as fn(&str) -> PathBuf),
    ] {
        let template = build(&format!("hostile-{kind}"));
        for target in discover(&template) {
            let copy = support::unique_repo(&format!("hostile-{kind}-copy"));
            let _ = std::fs::remove_dir_all(&copy);
            support::copy_dir_recursive(&template, &copy);
            damage(&copy, &target, CLAIMED);
            let verify = run(binary, &copy, &["verify"]);
            let doctor = run(binary, &copy, &["doctor"]);
            rows.push(Row {
                repository: kind,
                target: target.relative,
                verify,
                doctor,
            });
            let _ = std::fs::remove_dir_all(&copy);
        }
        let _ = std::fs::remove_dir_all(&template);
    }
    rows
}

/// **P4 at the CLI.** Every damaged first record, in every container file the repository has, on a sealed and on an unsealed
/// repository: `verify` and `doctor` end by an exit status (never a signal), non-zero, saying something. A run that "succeeds" (exit
/// 0) over a record whose length is 2^62 is the blind spot RFC 160 §7 names, and is red here.
/// **Perturb:** (a) remove the ranged reader's clamp and the frame-length comparison (either alone leaves the other guarding): the
/// object-container rows end by a signal; (b) restore the `continue` in `verify/objects.rs`'s index pass: the unsealed blob and
/// patch rows exit 0.
#[test]
fn verify_and_doctor_end_by_an_exit_status_and_say_something_on_every_damaged_first_record() {
    let rows = matrix(None);
    // The matrix must have covered the container types each repository really has.
    for (kind, needed) in [
        (
            "sealed",
            &[
                "containers/blob/a.container",
                "containers/patch/a.container",
                "containers/block/a.container",
                "containers/index.container",
                "refs/containers/log-a.container",
                "refs/containers/pointer-index-a.container",
            ][..],
        ),
        (
            "unsealed",
            &[
                "containers/blob/a.container",
                "containers/index.container",
                "active/default/queue.wal",
                "active/default/witness",
            ][..],
        ),
    ] {
        let mine: Vec<&Row> = rows.iter().filter(|row| row.repository == kind).collect();
        for needed in needed {
            assert!(
                mine.iter().any(|row| row.target == *needed),
                "{kind}: the matrix found no {needed}: {:?}",
                mine.iter().map(|row| &row.target).collect::<Vec<_>>()
            );
        }
    }
    let mut failures = Vec::new();
    for row in &rows {
        let open = OPEN
            .iter()
            .find(|(repository, target, _)| *repository == row.repository && *target == row.target);
        for (command, ran) in [("verify", &row.verify), ("doctor", &row.doctor)] {
            let label = format!("{} / {} / {command}", row.repository, row.target);
            match ran.code {
                None => failures.push(format!("{label}: ended by a signal\n{}", ran.text)),
                Some(0) if open.is_none() => {
                    failures.push(format!(
                        "{label}: exit 0 over a damaged first record\n{}",
                        ran.text
                    ));
                }
                Some(_) if ran.text.trim().is_empty() => {
                    failures.push(format!("{label}: exited silently"));
                }
                Some(_) => {}
            }
            if ran.text.contains("memory allocation") {
                failures.push(format!("{label}: attempted the claimed allocation"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

/// **An undecodable trust-policy snapshot** (RFC 160 F3): a record whose body claims 2^32 - 1 keys and holds none, with a **matching**
/// checksum (the checksums are unkeyed), replaces the policy. `trust maintainer list` has always refused it ("run doctor before
/// reading"); `verify` and `doctor` used to exit 0, because the policy is read only when a block or ref state needs its signer
/// checked. Both must now exit non-zero and say so.
///
/// **RFC 164 Rule A**: a checksum-valid-but-undecodable record with *nothing sound after it* is now a tail, not damage (the same
/// rule RFC 162 rule 3 already gives the WAL and the pointer index) -- so this fixture appends one further, genuinely sound policy
/// record after the hostile one, making it **interior** damage (a sound record follows), which Rule A explicitly keeps as damage.
/// A single-hostile-record-with-nothing-after fixture is covered separately, as a tail, by this round's own matrix rows.
/// **Perturb:** drop the trust policy row of `verify_objects`'s container check: both rows exit 0 and this goes red.
#[test]
fn an_undecodable_trust_policy_snapshot_is_reported_by_verify_and_doctor() {
    for (kind, build) in [
        ("sealed", sealed_repository as fn(&str) -> PathBuf),
        ("unsealed", unsealed_repository as fn(&str) -> PathBuf),
    ] {
        let repo = build(&format!("hostile-policy-{kind}"));
        // An unsealed repository has no adopted maintainer yet: adopt one, so there is a policy container to damage.
        support::trust_maintainer(&repo);
        let container = repo.join(".prikk/trust/policy-a.container");
        let before = std::fs::read(&container).unwrap();
        assert!(
            before.len() > 50,
            "{kind}: a policy snapshot exists to replace"
        );
        let header = &before[..10]; // magic and version
        let body = u32::MAX.to_be_bytes().to_vec();
        let body_len = (body.len() as u64).to_be_bytes();
        let mut preimage = header.to_vec();
        preimage.extend_from_slice(&body_len);
        preimage.extend_from_slice(&body);
        let mut hostile = header.to_vec();
        hostile.extend_from_slice(&body_len);
        hostile.extend_from_slice(&prikk_hash::sha256(&preimage));
        hostile.extend_from_slice(&body);
        // RFC 164 Rule A: a sound record after the hostile one, so this stays interior damage rather
        // than becoming a tail -- an empty policy snapshot (count = 0, no key ids), the smallest valid
        // body this format has.
        let sound_body = 0_u32.to_be_bytes().to_vec();
        let sound_body_len = (sound_body.len() as u64).to_be_bytes();
        let mut sound_preimage = header.to_vec();
        sound_preimage.extend_from_slice(&sound_body_len);
        sound_preimage.extend_from_slice(&sound_body);
        let mut sound_record = header.to_vec();
        sound_record.extend_from_slice(&sound_body_len);
        sound_record.extend_from_slice(&prikk_hash::sha256(&sound_preimage));
        sound_record.extend_from_slice(&sound_body);
        hostile.extend_from_slice(&sound_record);
        std::fs::write(&container, hostile).unwrap();
        for command in ["verify", "doctor"] {
            let ran = run(None, &repo, &[command]);
            assert!(
                ran.code.is_some_and(|code| code != 0),
                "{kind} / {command}: exit {:?} over a policy snapshot that cannot be decoded\n{}",
                ran.code,
                ran.text
            );
            assert!(
                ran.text
                    .contains("trust policy container has a damaged entry"),
                "{kind} / {command}: the finding names the container\n{}",
                ran.text
            );
        }
        let _ = std::fs::remove_dir_all(repo);
    }
}

#[path = "../../../tools/corpus/tests/support/budget.rs"]
#[cfg(target_os = "linux")]
mod budget;

/// **G2's budget**, a constant of this file as an instrument's is: the unit stops itself at twice this.
#[cfg(target_os = "linux")]
const G2_BUDGET: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// **G2** -- the same matrix on this build and on an older binary (`PRIKK_HOSTILE_BASELINE_BINARY`), under the measurement watcher
/// (budget 5 min), printed as a table of exit statuses and written to `.git-exclude/measurements/rfc160/`. Run deliberately
/// (`--ignored --nocapture`); it asserts nothing.
#[test]
#[ignore = "measurement unit G2 (RFC 160 P4's CLI matrix on this build and 0.47.0); run deliberately"]
#[cfg(target_os = "linux")]
fn hostile_lengths_g2_table() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.git-exclude/measurements/rfc160");
    std::fs::create_dir_all(&dir).unwrap();
    let report = dir.join("g2-hostile-lengths-cli-matrix.md");
    let unit = budget::Unit::begin("RFC 160 G2: P4's CLI matrix", G2_BUDGET, &report);
    let baseline = std::env::var("PRIKK_HOSTILE_BASELINE_BINARY").ok();
    let mine = unit.step("this build: the matrix", || matrix(None));
    let theirs = baseline
        .as_deref()
        .map(|path| unit.step("0.47.0: the matrix", || matrix(Some(Path::new(path)))));
    let show = |ran: &Ran| match ran.code {
        Some(code) => format!("exit {code}"),
        None => "SIGNAL".to_string(),
    };
    let mut table = String::from(
        "| repository | file | this: verify | this: doctor | 0.47.0: verify | 0.47.0: doctor |\n|---|---|---|---|---|---|\n",
    );
    for (index, row) in mine.iter().enumerate() {
        let (old_verify, old_doctor) = theirs
            .as_ref()
            .and_then(|rows| rows.get(index))
            .map_or(("-".to_string(), "-".to_string()), |old| {
                (show(&old.verify), show(&old.doctor))
            });
        table.push_str(&format!(
            "| {} | `{}` | {} | {} | {} | {} |\n",
            row.repository,
            row.target,
            show(&row.verify),
            show(&row.doctor),
            old_verify,
            old_doctor
        ));
    }
    let steps = unit.finish();
    println!("{table}\n{steps}");
    let mut text = std::fs::read_to_string(&report).unwrap_or_default();
    text.push_str(&format!(
        "\n## Results (boot `{}`, load {})\n\n{table}",
        budget::boot_id(),
        budget::load_average()
    ));
    std::fs::write(&report, text).unwrap();
}
