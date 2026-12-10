//! 0.66.0 Series 4c, through the compiled binary: **nothing is built on history the repository no longer trusts**, writer by writer, and
//! the cache of what was judged clean can only skip a judgement, never grant one.
//!
//! **Red controls:** remove a writer's judgement and its test goes red; keep the judgement before the publication and
//! `a_refused_write_keeps_nothing` goes red. (`sync seal`'s test is in the store, `seal_from_accepted`.)

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::v065s3_branch_reopen::{
    SEED_ONE, adopt, as_maintainer, commit_on, commit_on_main, ok, one, pointer, prikk, seal_main,
    seeded, state_of, stderr, unique_repo,
};

const SEED_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";

fn tip(repo: &Path, name: &str) -> String {
    state_of(repo, pointer(repo, name))
        .target_object_id
        .to_string()
}

fn switch(repo: &Path, name: &str) {
    ok(&one(repo, &["branch", "switch", name]), "branch switch");
}

fn seal(repo: &Path, key_id: &str, seed: &str, reference: &str) {
    ok(
        &as_maintainer(
            repo,
            key_id,
            seed,
            &["seal", "--allow-no-audit", "--ref", reference],
        ),
        "seal",
    );
}

/// `heads/side` from the root, sealed by key one.
fn with_side(repo: &Path) {
    ok(
        &one(
            repo,
            &["branch", "create", "heads/side", "--from", "heads/main"],
        ),
        "branch create heads/side",
    );
    switch(repo, "heads/side");
    commit_on(repo, "heads/side", "side.txt", "side\n");
    seal(repo, "key-one", SEED_ONE, "heads/side");
    switch(repo, "heads/main");
}

fn remove_key_two(repo: &Path) {
    ok(
        &one(
            repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "remove key-two",
    );
}

/// `heads/main`: the root by key one, then a block by key two, whose key is then removed. `heads/side` is trusted. Returns the root block.
fn distrusted(tag: &str) -> (PathBuf, String) {
    let repo = seeded(tag);
    let root = tip(&repo, "heads/main");
    with_side(&repo);
    adopt(&repo, "key-two", SEED_TWO);
    commit_on(&repo, "heads/main", "main.txt", "main\n");
    seal_main(&repo, "key-two", SEED_TWO);
    remove_key_two(&repo);
    (repo, root)
}

/// The refusal of a writer: exit 1, the one sentence, the first finding's code and the removed key's way out.
fn assert_refused(out: &Output, action: &str, of: &str) {
    let said = stderr(out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!(
            "precondition not met: cannot {action}: the history of {of} holds records this repository does not trust ("
        )),
        "{said}"
    );
    assert!(said.contains("PRIKK-TRUST-PUBLICATION-UNTRUSTED"), "{said}");
    assert!(
        said.contains("). Ways out: if the key was removed by mistake"),
        "{said}"
    );
}

fn refs(repo: &Path) -> String {
    let mut out = one(repo, &["branch", "list", "--all"]).stdout;
    out.extend(one(repo, &["tag", "list"]).stdout);
    String::from_utf8_lossy(&out).to_string()
}

#[test]
fn seal_refuses_and_the_removed_keys_way_out_works() {
    let (repo, _) = distrusted("v066c-seal");
    // The queue writers are not asked: the work is queued, and kept.
    commit_on(&repo, "heads/main", "queued.txt", "queued\n");
    let before = pointer(&repo, "heads/main");
    let out = one(&repo, &["seal", "--allow-no-audit", "--ref", "heads/main"]);
    assert_refused(&out, "seal", "heads/main");
    assert!(
        stderr(&out).contains("first take it back with `prikk uncommit <patch-id>`, newest first"),
        "{}",
        stderr(&out)
    );
    assert_eq!(pointer(&repo, "heads/main"), before);
    adopt(&repo, "key-two", SEED_TWO);
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "retire", "--key-id", "key-two"],
        ),
        "retire",
    );
    seal(&repo, "key-one", SEED_ONE, "heads/main");
    assert_ne!(pointer(&repo, "heads/main"), before);
    ok(&one(&repo, &["verify"]), "verify");
    let _ = std::fs::remove_dir_all(&repo);
}

/// The compromised-key route of a refused `seal`, followed with the work still queued: without taking it back there is no way to leave
/// the branch.
#[test]
fn queued_work_can_be_taken_to_a_new_branch() {
    let (repo, root) = distrusted("v066c-queued");
    commit_on(&repo, "heads/main", "queued.txt", "queued\n");
    ok(
        &one(&repo, &["branch", "create", "heads/n", "--from", &root]),
        "create",
    );
    assert_eq!(
        one(&repo, &["branch", "switch", "heads/n"]).status.code(),
        Some(1),
        "the queue holds the worktree on heads/main"
    );
    let status = one(&repo, &["status", "--format", "json"]);
    let status = String::from_utf8_lossy(&status.stdout).to_string();
    let patch = status
        .split("\"patch_id\"")
        .nth(1)
        .and_then(|rest| rest.split('"').nth(1))
        .unwrap()
        .to_string();
    ok(&one(&repo, &["uncommit", &patch]), "uncommit");
    switch(&repo, "heads/n");
    commit_on(&repo, "heads/n", "queued.txt", "queued\n");
    seal(&repo, "key-one", SEED_ONE, "heads/n");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn merge_refuses_on_either_side() {
    let (repo, root) = distrusted("v066c-merge");
    let before = refs(&repo);
    for (into, from) in [("heads/main", "heads/side"), ("heads/side", "heads/main")] {
        let out = one(
            &repo,
            &[
                "merge",
                "--allow-no-audit",
                "--baseline-block",
                &root,
                "--into",
                into,
                "--from",
                from,
            ],
        );
        assert_refused(&out, "merge", "heads/main");
    }
    assert_eq!(refs(&repo), before);
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn branch_create_refuses_from_the_ref_and_from_the_block_and_takes_the_trusted_one() {
    let (repo, root) = distrusted("v066c-branch");
    let newest = tip(&repo, "heads/main");
    let before = refs(&repo);
    let out = one(
        &repo,
        &["branch", "create", "heads/n", "--from", "heads/main"],
    );
    assert_refused(&out, "create heads/n", "heads/main");
    let out = one(&repo, &["branch", "create", "heads/n", "--from", &newest]);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!(
            "cannot create heads/n: the history of block {newest} holds"
        )),
        "{said}"
    );
    assert_eq!(refs(&repo), before);
    ok(
        &one(&repo, &["branch", "create", "heads/n", "--from", &root]),
        "from the newest trusted block",
    );
    // Closing stays allowed.
    ok(&one(&repo, &["branch", "close", "heads/main"]), "close");
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.67.0 T1: a branch name is judged by its states (`the history of heads/main`), a block id by the block (`the history of block …`).
#[test]
fn tag_create_refuses() {
    let (repo, _) = distrusted("v066c-tag");
    let newest = tip(&repo, "heads/main");
    let before = refs(&repo);
    let out = one(
        &repo,
        &["tag", "create", "tags/t", "--target", "heads/main"],
    );
    assert_refused(&out, "create tags/t", "heads/main");
    let out = one(&repo, &["tag", "create", "tags/t", "--target", &newest]);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!(
            "cannot create tags/t: the history of block {newest} holds"
        )),
        "{said}"
    );
    assert_eq!(refs(&repo), before);
    let _ = std::fs::remove_dir_all(&repo);
}

/// A sender whose `heads/clean` has every RefState signed by key one and a Block signed by key two, and a receiver that adopts key one only.
fn sender_and_receiver(tag: &str) -> (PathBuf, PathBuf) {
    let sender = seeded(&format!("{tag}-sender"));
    adopt(&sender, "key-two", SEED_TWO);
    ok(
        &one(
            &sender,
            &["branch", "create", "heads/side", "--from", "heads/main"],
        ),
        "branch create heads/side",
    );
    switch(&sender, "heads/side");
    commit_on(&sender, "heads/side", "side.txt", "side\n");
    seal(&sender, "key-two", SEED_TWO, "heads/side");
    switch(&sender, "heads/main");
    ok(
        &one(
            &sender,
            &["branch", "create", "heads/clean", "--from", "heads/side"],
        ),
        "branch create heads/clean",
    );
    let receiver = unique_repo(&format!("{tag}-receiver"));
    ok(&prikk(&receiver).arg("init").output().unwrap(), "init");
    adopt(&receiver, "key-one", SEED_ONE);
    (sender, receiver)
}

const NOT_ADOPTED: &str = "its history holds records this repository does not trust (";

fn assert_not_adopted(receiver: &Path, out: &Output) {
    ok(out, "import --adopt");
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(said.contains(NOT_ADOPTED), "{said}");
    assert!(said.contains("PRIKK-TRUST-PUBLICATION-UNTRUSTED"), "{said}");
    assert!(
        said.contains("Ways out: if you trust whoever signed it, adopt that key"),
        "{said}"
    );
    let listed = refs(receiver);
    assert!(
        !listed.lines().any(|line| line.starts_with("heads/clean")),
        "{listed}"
    );
    ok(&one(receiver, &["verify"]), "verify");
}

#[test]
fn bundle_import_adopt_keeps_the_branch_as_received() {
    let (sender, receiver) = sender_and_receiver("v066c-bundle");
    let bundle = sender.join("clean.bundle");
    let bundle = bundle.to_str().unwrap();
    ok(
        &one(
            &sender,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/clean",
                "--output",
                bundle,
            ],
        ),
        "bundle export",
    );
    let out = one(
        &receiver,
        &["bundle", "import", "--input", bundle, "--adopt"],
    );
    assert_not_adopted(&receiver, &out);
    // Without `--adopt` nothing is asked.
    let plain = one(&receiver, &["bundle", "import", "--input", bundle]);
    ok(&plain, "bundle import");
    assert!(!String::from_utf8_lossy(&plain.stdout).contains(NOT_ADOPTED));
    let _ = std::fs::remove_dir_all(&sender);
    let _ = std::fs::remove_dir_all(&receiver);
}

#[test]
fn archive_import_adopt_keeps_the_branch_as_received() {
    let (sender, receiver) = sender_and_receiver("v066c-archive");
    let archive = sender.join("all.archive");
    let archive = archive.to_str().unwrap();
    ok(
        &one(&sender, &["archive", "export", archive]),
        "archive export",
    );
    let out = one(&receiver, &["archive", "import", archive, "--adopt"]);
    assert_not_adopted(&receiver, &out);
    let _ = std::fs::remove_dir_all(&sender);
    let _ = std::fs::remove_dir_all(&receiver);
}

fn cache(repo: &Path) -> PathBuf {
    repo.join(".prikk/cache/trusted-history.v1")
}

/// The header: the magic, the version with its length, the trust tip and the header's check.
const HEADER_LEN: usize = 25 + 2 + env!("CARGO_PKG_VERSION").len() + 32 + 32;
const NOTICE: &str = "note: judging the whole history this write builds on (";

fn commit_and_seal(repo: &Path, content: &str) -> String {
    commit_on_main(repo, content);
    let out = one(repo, &["seal", "--allow-no-audit", "--ref", "heads/main"]);
    ok(&out, "seal");
    stderr(&out)
}

#[test]
fn a_warm_write_appends_and_a_change_of_trust_is_said_once() {
    let repo = seeded("v066c-warm");
    let first = std::fs::read(cache(&repo)).unwrap();
    let said = commit_and_seal(&repo, "two\n");
    assert!(!said.contains(NOTICE), "{said}");
    let second = std::fs::read(cache(&repo)).unwrap();
    assert_eq!(second[..first.len()], first[..]);
    // The new Block and RefState, 40 bytes each.
    assert_eq!(second.len(), first.len() + 80);
    adopt(&repo, "key-two", SEED_TWO);
    let said = commit_and_seal(&repo, "three\n");
    assert!(
        said.contains(&format!(
            "{NOTICE}the trusted keys changed since the last judgement)"
        )),
        "{said}"
    );
    let said = commit_and_seal(&repo, "four\n");
    assert!(!said.contains(NOTICE), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn entries_judged_under_another_key_grant_nothing() {
    let repo = seeded("v066c-foreign");
    let root = tip(&repo, "heads/main");
    adopt(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "two\n");
    seal_main(&repo, "key-two", SEED_TWO);
    // Judged clean while key two was adopted, and kept.
    let old = std::fs::read(cache(&repo)).unwrap();
    assert!(old.len() > HEADER_LEN);
    remove_key_two(&repo);
    ok(
        &one(&repo, &["branch", "create", "heads/n", "--from", &root]),
        "a write under the new key",
    );
    let mut forged = std::fs::read(cache(&repo)).unwrap();
    forged.extend_from_slice(&old[HEADER_LEN..]);
    std::fs::write(cache(&repo), &forged).unwrap();
    let out = one(
        &repo,
        &["branch", "create", "heads/m", "--from", "heads/main"],
    );
    assert_refused(&out, "create heads/m", "heads/main");
    let _ = std::fs::remove_dir_all(&repo);
}

const DAMAGED: &str = "PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED";

fn doctor(repo: &Path) -> String {
    let out = one(repo, &["doctor"]);
    ok(&out, "doctor");
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn a_damaged_cache_stops_nothing_and_doctor_notes_it() {
    let repo = seeded("v066c-damaged");
    assert!(!doctor(&repo).contains(DAMAGED));
    let whole = std::fs::read(cache(&repo)).unwrap();
    for (what, bytes, told) in [
        ("a header byte", flipped(&whole, 30), true),
        ("a record byte", flipped(&whole, whole.len() - 1), false),
        ("a torn tail", whole[..whole.len() - 7].to_vec(), false),
    ] {
        std::fs::write(cache(&repo), &bytes).unwrap();
        let said = doctor(&repo);
        assert!(said.contains(DAMAGED), "{what}: {said}");
        assert!(
            said.contains(
                "is damaged: it stops nothing and grants nothing, and verify does not read it"
            ),
            "{what}: {said}"
        );
        let verify = one(&repo, &["verify"]);
        ok(&verify, what);
        assert!(!String::from_utf8_lossy(&verify.stdout).contains("trusted-history"));
        let said = commit_and_seal(&repo, &format!("{what}\n"));
        assert_eq!(
            said.contains("the kept judgement is damaged: a miss, rebuilt on the next write"),
            told,
            "{what}: {said}"
        );
    }
    // A record that does not read stays until the file is replaced; the header and the torn tail were replaced.
    std::fs::write(cache(&repo), &whole[..whole.len() - 7]).unwrap();
    commit_and_seal(&repo, "again\n");
    assert!(!doctor(&repo).contains(DAMAGED));
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.66.0 candidate fix 3 (D2), and 0.67.0 C1: what the doctor row says. A record damaged inside keeps the note through later writes (a keep
/// appends to a file whose header reads); **`doctor --rebuild-caches` removes the file and says so**, `--plan-only` lists it and leaves it, and
/// the next write judges once and keeps again; the write after that judges nothing. The note's action names the command, typed as its repair.
/// Red control (the report): `--rebuild-caches` leaving the file.
#[test]
fn a_record_damaged_inside_keeps_the_note_until_rebuild_caches_removes_the_file() {
    let repo = seeded("v066c-damaged-record");
    let whole = std::fs::read(cache(&repo)).unwrap();
    std::fs::write(cache(&repo), flipped(&whole, whole.len() - 1)).unwrap();
    commit_and_seal(&repo, "one more\n");
    commit_and_seal(&repo, "and another\n");
    let said = doctor(&repo);
    assert!(
        said.contains(DAMAGED),
        "the note stays through writes: {said}"
    );
    assert!(
        said.contains("`prikk doctor --rebuild-caches` removes the file"),
        "the action names the command: {said}"
    );
    let json = one(&repo, &["doctor", "--format", "json"]);
    let json = prikk_test_support::json::parse(&String::from_utf8_lossy(&json.stdout));
    let issue = json
        .get("issues")
        .as_array()
        .iter()
        .find(|issue| issue.get("code").as_str() == DAMAGED)
        .expect("the issue");
    let argv: Vec<&str> = issue
        .get("repair")
        .get("argv")
        .as_array()
        .iter()
        .map(prikk_test_support::json::Value::as_str)
        .collect();
    assert_eq!(argv, ["doctor", "--rebuild-caches"], "the repair is typed");
    assert!(issue.get("repair").get("plan_first").as_bool());
    let planned = one(&repo, &["doctor", "--rebuild-caches", "--plan-only"]);
    ok(&planned, "doctor --rebuild-caches --plan-only");
    let planned = String::from_utf8_lossy(&planned.stdout).to_string();
    assert!(
        planned.contains("trusted-history cache: damaged; would be removed"),
        "{planned}"
    );
    assert!(cache(&repo).is_file(), "a plan writes nothing");
    let rebuilt = one(&repo, &["doctor", "--rebuild-caches"]);
    ok(&rebuilt, "doctor --rebuild-caches");
    let rebuilt = String::from_utf8_lossy(&rebuilt.stdout).to_string();
    assert!(
        rebuilt.contains("trusted-history cache: damaged; removed: the next write judges the history once and keeps it again"),
        "{rebuilt}"
    );
    assert!(!cache(&repo).exists(), "removed");
    assert!(!doctor(&repo).contains(DAMAGED), "the note is gone");
    let judged = commit_and_seal(&repo, "after the rebuild\n");
    assert!(
        judged.contains(NOTICE) && judged.contains("no earlier judgement is kept here"),
        "the next write judges once: {judged}"
    );
    assert!(cache(&repo).is_file(), "kept again");
    let next = commit_and_seal(&repo, "and the next\n");
    assert!(
        !next.contains(NOTICE),
        "and the one after judges nothing: {next}"
    );
    assert!(!doctor(&repo).contains(DAMAGED));
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.67.0 C1: **a directory at the cache's path is refused in words and never removed**: prikk does not remove what it did not write. `doctor`
/// says what is there and names no command; `--rebuild-caches` and its plan refuse, writing nothing; the directory and what is in it stay.
#[test]
fn a_directory_at_the_cache_path_is_refused_and_never_removed() {
    let repo = seeded("v066c-cache-directory");
    std::fs::remove_file(cache(&repo)).unwrap();
    std::fs::create_dir(cache(&repo)).unwrap();
    std::fs::write(cache(&repo).join("mine.txt"), "mine\n").unwrap();
    let said = doctor(&repo);
    assert!(
        said.contains("holds a directory, not the file prikk keeps there")
            && said.contains("prikk does not remove what it did not write")
            && !said.contains("--rebuild-caches"),
        "{said}"
    );
    for args in [
        &["doctor", "--rebuild-caches", "--plan-only"][..],
        &["doctor", "--rebuild-caches"][..],
    ] {
        let out = one(&repo, args);
        let err = stderr(&out);
        assert_eq!(out.status.code(), Some(1), "`{}`: {err}", args.join(" "));
        assert!(
            err.contains(".prikk/cache/trusted-history.v1 is a directory, not the file prikk keeps there, and prikk does not remove what it did not write")
                && err.contains("nothing was written"),
            "`{}`: {err}",
            args.join(" ")
        );
        assert_eq!(
            std::fs::read_to_string(cache(&repo).join("mine.txt")).unwrap(),
            "mine\n",
            "the directory stays"
        );
    }
    // While it is there no write keeps what it judged, so each write judges the whole history it builds on (the troubleshooting page says so).
    for content in [
        "with a directory there, one\n",
        "with a directory there, two\n",
    ] {
        let judged = commit_and_seal(&repo, content);
        assert!(judged.contains(NOTICE), "{judged}");
    }
    assert!(cache(&repo).join("mine.txt").is_file(), "still there");
    let _ = std::fs::remove_dir_all(&repo);
}

fn flipped(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] ^= 0xff;
    out
}

#[test]
fn a_refused_write_keeps_nothing() {
    let repo = seeded("v066c-refused");
    let root = tip(&repo, "heads/main");
    with_side(&repo);
    commit_on(&repo, "heads/main", "main.txt", "main\n");
    seal_main(&repo, "key-one", SEED_ONE);
    // Judged first, refused afterwards: the worktree of the branch merged into is not clean.
    std::fs::write(repo.join("main.txt"), "changed\n").unwrap();
    std::fs::remove_file(cache(&repo)).unwrap();
    let out = one(
        &repo,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &root,
            "--into",
            "heads/main",
            "--from",
            "heads/side",
        ],
    );
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains(NOTICE), "it judged: {said}");
    assert!(!cache(&repo).exists(), "and kept nothing: {said}");
    let _ = std::fs::remove_dir_all(&repo);
}
