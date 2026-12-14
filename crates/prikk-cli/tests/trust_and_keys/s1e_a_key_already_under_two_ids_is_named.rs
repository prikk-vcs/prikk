//! 0.68.0 Series 1e (S5 part B): **a key already under two ids is named.** A repository made by 0.67.0 or earlier can hold one public key under two ids (Series 1d stopped
//! new ones). Every command that acts on one of those ids says so and names the other: `retire`, `rotate --from`, `remove` and each one's `--plan-only` say the key stays
//! adopted as the other id and what stops it; `trust maintainer list` marks each row; `doctor` names **only the harmful state**, an id retired or removed whose key is
//! still adopted as another. Two ids that are both adopted get no `doctor` line.
//!
//! The pair is made by the test-support adopter (`adopt_unchecked_for_test_support`: what an earlier prikk's `add` did), in the root epoch, before any chain record; the
//! published 0.67.0 makes the same pair in `.git-exclude/logs/0.68.0-series-1e/walk.sh`. Every way out is walked: typed as printed, then `verify`, then a seal as each id.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

const CODE: &str = "PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED";
/// The second id of the pair. The first is the suite's fixed maintainer id (`F`), whose key and seed `seal_as` signs with.
const Y: &str = "f-second";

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

fn bytes_of(hex: &str) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap();
    }
    out
}

fn f_public() -> String {
    support::maintainer_public_key_hex()
}

/// A key made by `prikk key generate --out <path> --role maintainer`: its seed file, id and public key, as a person reads them from what the command prints.
struct Generated {
    seed: PathBuf,
    id: String,
    public: String,
}

fn generate(tag: &str) -> Generated {
    let dir = support::unique_repo(tag);
    let seed = dir.join("maintainer.seed");
    let made = run(
        &dir,
        &[
            "key",
            "generate",
            "--out",
            seed.to_str().unwrap(),
            "--role",
            "maintainer",
        ],
    );
    support::ok(&made, "key generate");
    let said = text(&made);
    let after = |label: &str| -> String {
        said.lines()
            .find_map(|line| line.strip_prefix(label))
            .unwrap_or_else(|| panic!("no `{label}` in {said}"))
            .split_whitespace()
            .next()
            .unwrap()
            .to_string()
    };
    Generated {
        id: after("key id: "),
        public: after("public key: "),
        seed,
    }
}

/// A repository whose root epoch adopts `F` and `Y` **under the same public key** (the pair an earlier prikk's `add` allowed), and, with `other`, a third key `G`.
fn pair_repo(tag: &str, other: bool) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    let layout = prikk_store::RepositoryLayout::open(&repo).unwrap();
    let public = bytes_of(&f_public());
    prikk_store::adopt_unchecked_for_test_support(&layout, support::MAINTAINER_KEY_ID, public)
        .unwrap();
    prikk_store::adopt_unchecked_for_test_support(&layout, Y, public).unwrap();
    if other {
        let g = generate(&format!("{tag}-g"));
        prikk_store::adopt_unchecked_for_test_support(&layout, "g-other", bytes_of(&g.public))
            .unwrap();
    }
    repo
}

/// Seal one new file as the pair's key, signing under `key_id` (`F` or `Y`), or under the generated key `new` when it is given.
fn seal_as(repo: &Path, key_id: &str, new: Option<&Generated>, what: &str) -> Output {
    std::fs::write(repo.join(format!("{what}.txt")), format!("{what}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", what),
        &format!("commit {what}"),
    );
    let mut command = support::prikk(repo);
    match new {
        Some(new) => {
            command.env("PRIKK_MAINTAINER_SEED_FILE", &new.seed);
        }
        None => {
            command.env("PRIKK_MAINTAINER_KEY_ID", key_id).env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            );
        }
    }
    command
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap()
}

fn verify_exit(repo: &Path) -> Option<i32> {
    support::verify(repo).status.code()
}

fn trust(repo: &Path, args: &[&str]) -> Output {
    let mut all = vec!["trust", "maintainer"];
    all.extend_from_slice(args);
    run(repo, &all)
}

/// The `doctor` lines that carry the code, and the exit code.
fn doctor_lines(repo: &Path) -> (Option<i32>, Vec<String>) {
    let out = run(repo, &["doctor"]);
    let said = text(&out);
    let lines = said
        .lines()
        .filter(|line| line.contains(CODE))
        .map(str::to_string)
        .collect();
    (out.status.code(), lines)
}

/// The recommendation line that follows the line with the code.
fn doctor_recommendation(repo: &Path) -> String {
    let said = text(&run(repo, &["doctor"]));
    let mut lines = said.lines();
    lines
        .find(|line| line.contains(CODE))
        .unwrap_or_else(|| panic!("no {CODE} in {said}"));
    lines.next().unwrap_or_default().trim().to_string()
}

/// **Case 1.** `F` and `Y` hold one key, both adopted. `retire F --plan-only` and `retire F` both say the key stays adopted as `Y` and name `retire --key-id Y`; `verify` exits 0.
/// The way out, typed as printed: `retire Y`; then the key seals as neither.
#[test]
fn retire_says_the_key_stays_adopted_as_the_other_id_and_the_way_out_stops_it() {
    let repo = pair_repo("s1e-retire", true);
    support::ok(
        &seal_as(&repo, support::MAINTAINER_KEY_ID, None, "one"),
        "F seals",
    );
    for args in [
        vec![
            "retire",
            "--key-id",
            support::MAINTAINER_KEY_ID,
            "--plan-only",
        ],
        vec!["retire", "--key-id", support::MAINTAINER_KEY_ID],
    ] {
        let out = trust(&repo, &args);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{said}");
        assert!(
            said.contains(&format!("is also adopted as {Y}"))
                && said.contains("still seals")
                && said.contains(&format!("`prikk trust maintainer retire --key-id {Y}`"))
                && said.contains(&format!("`prikk trust maintainer remove --key-id {Y}`")),
            "{said}"
        );
    }
    assert_eq!(verify_exit(&repo), Some(0));
    // It does still seal as Y: the harm the words name.
    support::ok(&seal_as(&repo, Y, None, "two"), "the key still seals as Y");
    support::ok(
        &trust(&repo, &["retire", "--key-id", Y]),
        "retire Y, as the sentence says",
    );
    assert_eq!(verify_exit(&repo), Some(0));
    for id in [support::MAINTAINER_KEY_ID, Y] {
        let refused = seal_as(&repo, id, None, &format!("after-{id}"));
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    }
}

/// **Case 2.** `remove F --plan-only` and `remove F` say the key stays adopted as `Y`. **What stops verifying is what was signed under `F`** (measured on 0.67.0: a block `F` sealed
/// stops verifying, a block `Y` sealed does not): with `F` having signed, the plan counts it and the result says it; with `F` having signed nothing, both say nothing stops, and
/// `verify` exits 0. Neither says *everything it signed stops verifying*.
#[test]
fn remove_says_what_stops_and_that_the_key_stays_adopted_as_the_other_id() {
    // F signed: the plan counts, the line says what was signed under F stops, and verify agrees.
    let repo = pair_repo("s1e-remove-signed", true);
    support::ok(
        &seal_as(&repo, support::MAINTAINER_KEY_ID, None, "one"),
        "F seals",
    );
    let plan = text(&trust(
        &repo,
        &[
            "remove",
            "--key-id",
            support::MAINTAINER_KEY_ID,
            "--plan-only",
        ],
    ));
    assert!(
        plan.contains("stops 3 object(s) verifying")
            && plan.contains(&format!("is also adopted as {Y}")),
        "{plan}"
    );
    let done = text(&trust(
        &repo,
        &["remove", "--key-id", support::MAINTAINER_KEY_ID],
    ));
    assert!(
        done.contains(&format!(
            "what was signed under {} stops verifying",
            support::MAINTAINER_KEY_ID
        )) && done.contains(&format!("is also adopted as {Y}"))
            && !done.contains("everything it signed stops verifying"),
        "{done}"
    );
    assert_eq!(
        verify_exit(&repo),
        Some(1),
        "what F signed stopped, as the plan said"
    );

    // F signed nothing (Y did): the plan says nothing stops, the line agrees, verify exits 0, and the key keeps sealing as Y.
    let repo = pair_repo("s1e-remove-unsigned", true);
    support::ok(&seal_as(&repo, Y, None, "one"), "Y seals");
    let plan = text(&trust(
        &repo,
        &[
            "remove",
            "--key-id",
            support::MAINTAINER_KEY_ID,
            "--plan-only",
        ],
    ));
    assert!(
        plan.contains("stops nothing verifying")
            && plan.contains(&format!("is also adopted as {Y}")),
        "{plan}"
    );
    let done = text(&trust(
        &repo,
        &["remove", "--key-id", support::MAINTAINER_KEY_ID],
    ));
    assert!(
        done.contains("nothing stops verifying")
            && done.contains(&format!("is also adopted as {Y}"))
            && !done.contains("stops verifying (`prikk verify` lists it)"),
        "{done}"
    );
    assert_eq!(verify_exit(&repo), Some(0));
    support::ok(&seal_as(&repo, Y, None, "two"), "the key still seals as Y");
}

/// **Case 3.** `F` and `Y` are the only adopted keys: `retire F` names `Y` and the rotate route (`retire` of the last key is refused). Walked: `key generate`, `rotate --from Y`
/// with it, `verify` 0; the old key no longer seals and the new one does. And `rotate --from F` adopts a new key, so it names `retire --key-id Y`, which then works.
#[test]
fn the_only_pair_names_the_rotate_route_and_a_rotation_names_retire() {
    let repo = pair_repo("s1e-sole", false);
    support::ok(
        &seal_as(&repo, support::MAINTAINER_KEY_ID, None, "one"),
        "F seals",
    );
    let said = text(&trust(
        &repo,
        &[
            "retire",
            "--key-id",
            support::MAINTAINER_KEY_ID,
            "--plan-only",
        ],
    ));
    assert!(
        said.contains(&format!("{Y} is the only adopted key"))
            && said.contains("prikk key generate --out <path> --role maintainer")
            && said.contains(&format!("prikk trust maintainer rotate --from {Y} --to <its id> --public-key <its public key>")),
        "{said}"
    );
    let retired = trust(&repo, &["retire", "--key-id", support::MAINTAINER_KEY_ID]);
    assert_eq!(retired.status.code(), Some(0), "{}", text(&retired));
    assert!(
        text(&retired).contains(&format!("rotate --from {Y} --to <its id>")),
        "{}",
        text(&retired)
    );
    // Typed as printed.
    let new = generate("s1e-sole-new");
    support::ok(
        &trust(
            &repo,
            &[
                "rotate",
                "--from",
                Y,
                "--to",
                &new.id,
                "--public-key",
                &new.public,
            ],
        ),
        "rotate --from Y to the generated key",
    );
    assert_eq!(verify_exit(&repo), Some(0));
    let old = seal_as(&repo, Y, None, "old");
    assert_eq!(old.status.code(), Some(1), "{}", text(&old));
    support::ok(&seal_as(&repo, "", Some(&new), "new"), "the new key seals");
    assert_eq!(verify_exit(&repo), Some(0));

    // `rotate --from F`: a new key is adopted by the record, so `retire --key-id Y` is allowed, and the words say that one.
    let repo = pair_repo("s1e-sole-rotate", false);
    let new = generate("s1e-sole-rotate-new");
    let rotated = trust(
        &repo,
        &[
            "rotate",
            "--from",
            support::MAINTAINER_KEY_ID,
            "--to",
            &new.id,
            "--public-key",
            &new.public,
        ],
    );
    let said = text(&rotated);
    assert_eq!(rotated.status.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!("is also adopted as {Y}"))
            && said.contains(&format!("`prikk trust maintainer retire --key-id {Y}`")),
        "{said}"
    );
    support::ok(
        &trust(&repo, &["retire", "--key-id", Y]),
        "retire Y, as the sentence says",
    );
    assert_eq!(verify_exit(&repo), Some(0));
    let old = seal_as(&repo, Y, None, "old");
    assert_eq!(old.status.code(), Some(1), "{}", text(&old));
    support::ok(&seal_as(&repo, "", Some(&new), "new"), "the new key seals");
}

/// **Case 4.** `trust maintainer list` marks the key on each of its rows, naming the other id, in text and in `keys[].also_adopted_as`; the rows and their order are what they
/// were; a key under one id has `[]` and no note.
#[test]
fn list_marks_a_key_adopted_under_two_ids_on_each_row() {
    let repo = pair_repo("s1e-list", true);
    let said = text(&trust(&repo, &["list"]));
    assert!(
        said.contains(&format!("note: this public key is also adopted as {Y}"))
            && said.contains(&format!(
                "note: this public key is also adopted as {}",
                support::MAINTAINER_KEY_ID
            )),
        "{said}"
    );
    assert_eq!(
        said.matches("also adopted as").count(),
        2,
        "one note on each of the two rows: {said}"
    );
    let doc = parse(&String::from_utf8_lossy(
        &trust(&repo, &["list", "--format", "json"]).stdout,
    ));
    let keys = doc.get("keys").as_array();
    assert_eq!(keys.len(), 3);
    let ids: Vec<&str> = keys.iter().map(|key| key.get("key_id").as_str()).collect();
    assert_eq!(
        ids,
        [support::MAINTAINER_KEY_ID, Y, "g-other"],
        "rows and their order are as adopted"
    );
    let also = |index: usize| -> Vec<String> {
        keys[index]
            .get("also_adopted_as")
            .as_array()
            .iter()
            .map(|id| id.as_str().to_string())
            .collect()
    };
    assert_eq!(also(0), vec![Y.to_string()]);
    assert_eq!(also(1), vec![support::MAINTAINER_KEY_ID.to_string()]);
    assert!(also(2).is_empty());

    // A repository with no pair: no note, `[]` on every row.
    let plain = support::unique_repo("s1e-list-plain");
    support::init(&plain);
    support::trust_maintainer(&plain);
    assert!(!text(&trust(&plain, &["list"])).contains("also adopted as"));
    let doc = parse(&String::from_utf8_lossy(
        &trust(&plain, &["list", "--format", "json"]).stdout,
    ));
    for key in doc.get("keys").as_array() {
        assert!(key.get("also_adopted_as").as_array().is_empty());
    }
}

/// **Case 5.** `F` retired, `Y` adopted (another key adopted too): `doctor` names it in one line, with `retire --key-id Y`; walked, `verify` 0 and the key seals as neither id,
/// and the line is gone.
#[test]
fn doctor_names_a_retired_id_whose_key_is_still_adopted_and_the_way_out_works() {
    let repo = pair_repo("s1e-doctor-retired", true);
    support::ok(
        &seal_as(&repo, support::MAINTAINER_KEY_ID, None, "one"),
        "F seals",
    );
    assert_eq!(doctor_lines(&repo).1.len(), 0, "both adopted harms nothing");
    support::ok(
        &trust(&repo, &["retire", "--key-id", support::MAINTAINER_KEY_ID]),
        "retire F",
    );
    let (code, lines) = doctor_lines(&repo);
    assert_eq!(code, Some(0), "a warning, not an error");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert!(
        line.contains("warning")
            && line.contains(&format!(
                "the key of {} was retired by transition",
                support::MAINTAINER_KEY_ID
            ))
            && line.contains(&format!("still adopted as {Y}")),
        "{line}"
    );
    let advice = doctor_recommendation(&repo);
    assert!(
        advice.contains(&format!("`prikk trust maintainer retire --key-id {Y}`")),
        "{advice}"
    );
    // The harm is real before the way out: the key still seals as Y.
    support::ok(&seal_as(&repo, Y, None, "still"), "the key seals as Y");
    support::ok(
        &trust(&repo, &["retire", "--key-id", Y]),
        "retire Y, as doctor says",
    );
    assert_eq!(verify_exit(&repo), Some(0));
    assert_eq!(doctor_lines(&repo).1.len(), 0, "the line is gone");
    for id in [support::MAINTAINER_KEY_ID, Y] {
        assert_eq!(
            seal_as(&repo, id, None, &format!("after-{id}"))
                .status
                .code(),
            Some(1)
        );
    }
}

/// **Case 6.** `F` retired and `Y` the only adopted key: `doctor` names the rotate route (`retire` of the last key is refused); walked: `verify` 0, the old key no longer seals, the
/// new one does.
#[test]
fn doctor_names_the_rotate_route_when_the_pair_is_the_only_adopted_key() {
    let repo = pair_repo("s1e-doctor-sole", false);
    support::ok(
        &trust(&repo, &["retire", "--key-id", support::MAINTAINER_KEY_ID]),
        "retire F",
    );
    let advice = doctor_recommendation(&repo);
    assert!(
        advice.contains(&format!("{Y} is the only adopted key"))
            && advice.contains(&format!(
                "rotate --from {Y} --to <its id> --public-key <its public key>"
            )),
        "{advice}"
    );
    // What `retire` says of the route, typed: refused.
    let refused = trust(&repo, &["retire", "--key-id", Y]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let new = generate("s1e-doctor-sole-new");
    support::ok(
        &trust(
            &repo,
            &[
                "rotate",
                "--from",
                Y,
                "--to",
                &new.id,
                "--public-key",
                &new.public,
            ],
        ),
        "rotate, as doctor says",
    );
    assert_eq!(verify_exit(&repo), Some(0));
    assert_eq!(seal_as(&repo, Y, None, "old").status.code(), Some(1));
    support::ok(&seal_as(&repo, "", Some(&new), "new"), "the new key seals");
    assert!(doctor_lines(&repo).1.is_empty());
}

/// **Case 7.** `F` removed (it signed nothing), `Y` adopted: `doctor` names both ways; each is walked on its own copy. `retire Y` keeps what `Y` signed verifying (`verify` 0);
/// `remove Y` (plan first) leaves the revocation whole, and `verify` is what the plan said.
#[test]
fn doctor_names_a_removed_id_whose_key_is_still_adopted_and_each_way_out_works() {
    let setup = |tag: &str| {
        let repo = pair_repo(tag, true);
        support::ok(&seal_as(&repo, Y, None, "one"), "Y seals");
        support::ok(
            &trust(&repo, &["remove", "--key-id", support::MAINTAINER_KEY_ID]),
            "remove F",
        );
        repo
    };
    let repo = setup("s1e-doctor-removed-retire");
    let (code, lines) = doctor_lines(&repo);
    assert_eq!(code, Some(0));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(&format!(
            "the key of {} was removed",
            support::MAINTAINER_KEY_ID
        )),
        "{}",
        lines[0]
    );
    let advice = doctor_recommendation(&repo);
    assert!(
        advice.contains(&format!("`prikk trust maintainer retire --key-id {Y}`"))
            && advice.contains(&format!("`prikk trust maintainer remove --key-id {Y}`")),
        "{advice}"
    );
    assert_eq!(verify_exit(&repo), Some(0));
    support::ok(&trust(&repo, &["retire", "--key-id", Y]), "retire Y");
    assert_eq!(verify_exit(&repo), Some(0), "what Y signed keeps verifying");
    assert!(doctor_lines(&repo).1.is_empty());
    assert_eq!(seal_as(&repo, Y, None, "after").status.code(), Some(1));

    let repo = setup("s1e-doctor-removed-remove");
    let plan = text(&trust(&repo, &["remove", "--key-id", Y, "--plan-only"]));
    assert!(plan.contains("stops 3 object(s) verifying"), "{plan}");
    support::ok(&trust(&repo, &["remove", "--key-id", Y]), "remove Y");
    assert_eq!(verify_exit(&repo), Some(1), "verify is what the plan said");
    assert!(doctor_lines(&repo).1.is_empty());
}

/// **Case 8.** Both ids adopted: `doctor` says nothing of the pair (`list` marks it).
#[test]
fn doctor_says_nothing_of_a_pair_that_is_adopted_under_both_ids() {
    let repo = pair_repo("s1e-doctor-both", true);
    support::ok(
        &seal_as(&repo, support::MAINTAINER_KEY_ID, None, "one"),
        "F seals",
    );
    let out = run(&repo, &["doctor"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(!text(&out).contains(CODE), "{}", text(&out));
}

/// **Case 9.** The record of case 5's repository, exported and imported into a fresh repository, carries the pair as it has it: `doctor` there gives the same line. The import
/// itself prints nothing new.
#[test]
fn an_imported_record_with_the_harmful_pair_is_named_by_doctor_too() {
    let repo = pair_repo("s1e-import-source", true);
    support::ok(
        &trust(&repo, &["retire", "--key-id", support::MAINTAINER_KEY_ID]),
        "retire F",
    );
    let file = support::unique_repo("s1e-import-file").join("record.bin");
    support::ok(
        &run(&repo, &["trust", "export", file.to_str().unwrap()]),
        "trust export",
    );
    let fresh = support::unique_repo("s1e-import-fresh");
    support::init(&fresh);
    let imported = run(&fresh, &["trust", "import", file.to_str().unwrap()]);
    support::ok(&imported, "trust import");
    assert!(
        !text(&imported).contains("also adopted"),
        "the import prints nothing new: {}",
        text(&imported)
    );
    let (_, here) = doctor_lines(&repo);
    let (code, there) = doctor_lines(&fresh);
    assert_eq!(code, Some(0));
    assert_eq!(there.len(), 1, "{there:?}");
    assert_eq!(here.len(), 1, "{here:?}");
    assert_eq!(doctor_recommendation(&fresh), doctor_recommendation(&repo));
}
