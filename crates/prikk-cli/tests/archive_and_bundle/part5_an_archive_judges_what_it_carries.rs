// SPDX-License-Identifier: Apache-2.0
//! 0.73.0 step 1, part 5: **an archive judges the size of what it carries.** `archive export` judged every record of every container against the per-object bound, also the ones it leaves out, so a file over
//! 256 MiB that was committed and then taken back (`uncommit`) made the export refuse for good. Now the judge is given the plan the export already made: exactly the bytes it is about to write are
//! judged, before the first byte. **Where the plan cannot say what nothing reaches, everything is written, so everything is judged**, and the refusal says why nothing could be left out. The bound does not
//! change. The refusal that stays names the object by its **id** and says that a copy of `.prikk/` is the backup for such a repository.
//!
//! The bound is lowered for the binary under test (`PRIKK_TEST_OBJECT_BOUND`, `test-support` builds), so that no object of 256 MiB is needed: a file of 6,000 bytes is *over the bound* where the bound is
//! 4,096 and every other object here is under it. The round's report has the same cases with real objects of 270,000,000 bytes, with the peak memory of each run and of `verify`.
//!
//! **Controls:** taken back: exported, verified, imported, `verify` there passes; in use, alone and beside one taken back: refused, no file, the id of the one in use; a damaged patch record (the plan is
//! in doubt): refused, no file, the reason. **Perturb:** the judge given the whole container (the code of 0.72.0) fails the first; the plan used in doubt (the judge never asked of everything) fails the last.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

use prikk_object::{BlobKind, BlobPayload, CanonicalEncode, ObjectEnvelope, ObjectType};

const BOUND: &str = "4096";
const TAKEN_BACK: &str = "TAKEN-BACK-MARK-5c1e";
const IN_USE: &str = "IN-USE-MARK-77d0";

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A `prikk` command with the bound lowered.
fn bounded(repo: &Path) -> std::process::Command {
    let mut command = support::prikk(repo);
    command.env("PRIKK_TEST_OBJECT_BOUND", BOUND);
    command
}

fn run(repo: &Path, args: &[&str]) -> Output {
    bounded(repo).args(args).output().unwrap()
}

fn fresh(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

/// A file of 6,000 bytes that starts with `mark`: over the lowered bound.
fn big(mark: &str) -> Vec<u8> {
    let mut bytes = format!("{mark}\n").into_bytes();
    while bytes.len() < 6000 {
        bytes.extend_from_slice(b"padding padding padding padding padding padding\n");
    }
    bytes
}

/// The id of the blob a file of `bytes` is stored as.
fn blob_id(bytes: &[u8]) -> String {
    let payload = BlobPayload::new(BlobKind::Text, bytes.to_vec())
        .to_canonical_bytes()
        .unwrap();
    ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload)
        .object_id()
        .to_string()
}

fn queued_patch_id(repo: &Path) -> String {
    let status = run(repo, &["status", "--format", "json"]);
    let json = support::json::parse(&String::from_utf8_lossy(&status.stdout));
    json.get("queue").get("patches").as_array()[0]
        .get("patch_id")
        .as_str()
        .to_string()
}

/// A file committed, and taken back with `uncommit`: its content stays in the store, and nothing reaches it.
fn commit_and_take_back(repo: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(repo.join(name), bytes).unwrap();
    support::ok(&support::commit(repo, "heads/main", "oops"), "commit");
    let id = queued_patch_id(repo);
    support::ok(&run(repo, &["uncommit", &id]), "uncommit");
    std::fs::remove_file(repo.join(name)).unwrap();
}

fn export(repo: &Path, name: &str) -> (PathBuf, Output) {
    let archive = repo.join(format!("{name}.prepo"));
    let output = run(repo, &["archive", "export", archive.to_str().unwrap()]);
    (archive, output)
}

fn files_holding(path: &Path, marker: &str) -> usize {
    if path.is_file() {
        return usize::from(
            std::fs::read(path)
                .unwrap()
                .windows(marker.len())
                .any(|window| window == marker.as_bytes()),
        );
    }
    std::fs::read_dir(path)
        .unwrap()
        .map(|entry| files_holding(&entry.unwrap().path(), marker))
        .sum()
}

fn two_small(repo: &Path) {
    support::generation(repo, "heads/main", "a.txt", b"one\n", "one");
    support::generation(repo, "heads/main", "b.txt", b"two\n", "two");
}

#[test]
fn a_file_over_the_bound_that_was_taken_back_is_not_judged_and_the_archive_restores() {
    let repo = fresh("part5-taken-back");
    two_small(&repo);
    commit_and_take_back(&repo, "gone.txt", &big(TAKEN_BACK));
    support::generation(&repo, "heads/main", "c.txt", b"three\n", "three");
    assert!(
        files_holding(&repo.join(".prikk"), TAKEN_BACK) >= 1,
        "the fixture: the content stays in the store"
    );

    let (archive, said) = export(&repo, "a");
    support::ok(
        &said,
        "archive export of a repository that holds a taken-back file over the bound",
    );
    assert_eq!(
        files_holding(&archive, TAKEN_BACK),
        0,
        "the archive leaves it out"
    );
    support::ok(
        &run(&repo, &["archive", "verify", archive.to_str().unwrap()]),
        "archive verify",
    );

    let restored = fresh("part5-taken-back-restored");
    support::ok(
        &run(
            &restored,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
        ),
        "archive import --adopt",
    );
    assert_eq!(
        support::verify(&restored).status.code(),
        Some(0),
        "verify in the restored repository: {}",
        text(&support::verify(&restored))
    );
    assert_eq!(files_holding(&restored.join(".prikk"), TAKEN_BACK), 0);

    // Control, in the same repository: where the export writes everything (the hook is the export of 0.70.0), the object is judged, and refused by id.
    let everything = repo.join("everything.prepo");
    let refused = bounded(&repo)
        .env("PRIKK_TEST_FORGE", "export-everything")
        .args(["archive", "export", everything.to_str().unwrap()])
        .output()
        .unwrap();
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!("the object {}", blob_id(&big(TAKEN_BACK)))),
        "the refusal names the object by its id: {said}"
    );
    assert!(
        said.contains("Nothing could be left out of this archive"),
        "and says why nothing could be left out: {said}"
    );
    assert!(!everything.exists(), "nothing was written");
}

#[test]
fn a_file_over_the_bound_that_is_in_use_refuses_with_its_id_and_writes_nothing() {
    let repo = fresh("part5-in-use");
    two_small(&repo);
    support::generation(&repo, "heads/main", "big.txt", &big(IN_USE), "big");
    let (archive, output) = export(&repo, "a");
    let said = text(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(!archive.exists(), "no file");
    assert!(
        said.contains(&format!("the object {}", blob_id(&big(IN_USE)))),
        "the refusal names the object by its id: {said}"
    );
    assert!(
        said.contains("a copy of `.prikk/` is its backup") && said.contains("Nothing was written"),
        "{said}"
    );
    assert!(
        !said.contains("position"),
        "no position of a record: {said}"
    );
    let siblings: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".prepo") || name.contains("tmp"))
        .collect();
    assert!(siblings.is_empty(), "nothing left beside: {siblings:?}");
}

#[test]
fn one_in_use_beside_one_taken_back_names_the_one_in_use() {
    let repo = fresh("part5-both");
    two_small(&repo);
    commit_and_take_back(&repo, "gone.txt", &big(TAKEN_BACK));
    support::generation(&repo, "heads/main", "big.txt", &big(IN_USE), "big");
    let (archive, output) = export(&repo, "a");
    let said = text(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(!archive.exists());
    assert!(
        said.contains(&format!("the object {}", blob_id(&big(IN_USE)))),
        "the one in use: {said}"
    );
    assert!(
        !said.contains(&blob_id(&big(TAKEN_BACK))),
        "not the one taken back: {said}"
    );
    assert!(!said.contains("Nothing could be left out"), "{said}");
}

#[test]
fn where_the_plan_is_in_doubt_everything_is_judged_and_the_refusal_says_why() {
    // A taken-back file over the bound, and a damaged record of a patch: the walk cannot be trusted, so the export would write every object, and that one is judged.
    let build = |tag: &str, taken_back: bool| {
        let repo = fresh(tag);
        two_small(&repo);
        if taken_back {
            commit_and_take_back(&repo, "gone.txt", &big(TAKEN_BACK));
        } else {
            commit_and_take_back(&repo, "gone.txt", b"small\n");
        }
        let patches = repo.join(".prikk/containers/patch/a.container");
        let mut bytes = std::fs::read(&patches).unwrap();
        bytes[60] ^= 1;
        std::fs::write(&patches, bytes).unwrap();
        repo
    };
    let repo = build("part5-doubt", true);
    let (archive, output) = export(&repo, "a");
    let said = text(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(!archive.exists(), "no file");
    assert!(
        said.contains(&format!("the object {}", blob_id(&big(TAKEN_BACK)))),
        "{said}"
    );
    assert!(
        said.contains("Nothing could be left out of this archive, so every object here is judged"),
        "the refusal says why nothing could be left out: {said}"
    );

    // The control, the same damage and nothing over the bound: the archive is written (everything is carried, as 0.70.0 did).
    let small = build("part5-doubt-small", false);
    let (archive, output) = export(&small, "a");
    support::ok(&output, "the same damage with nothing over the bound");
    assert!(archive.exists());
    assert!(text(&output).contains("not filtered"), "{}", text(&output));
}
