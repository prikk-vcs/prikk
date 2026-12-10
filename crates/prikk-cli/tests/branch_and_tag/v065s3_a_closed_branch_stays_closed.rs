//! 0.65.0 Series 3, part 2 (A1): **every writer onto a closed branch refuses, before its first write, in one sentence that names `prikk branch reopen`.**
//!
//! `commit` and `rollback-draft --append-inverse` (at the queue, `--ref` and the current branch alike), `seal`, `merge --into` and `sync seal` (on the RefState
//! each reads for its compare-and-swap) and `branch create` over a closed name. Reading a closed branch's tip is not extending it (`branch create --from`,
//! `tag create --target`), and `uncommit` still takes a queued patch back. A refusal writes nothing: each test compares the whole `.prikk` tree (sizes), before and after.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::v065s3_branch_reopen::{
    SEED_ONE, adopt, closed_x, ok, one, pointer, prikk, seeded, state_of, stderr,
};
use crate::support;
use std::path::Path;
use std::process::Output;

use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectType, REF_STATE_CLOSED_SCHEMA, RefStatePayload,
    RefUpdatePayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, MaintainerSigner, RefPublication, RefStore,
    RepositoryLayout, maintainer_signature,
};

/// What every refusal of a writer onto the closed `heads/x` says.
const X_CLOSED: &str = "heads/x is closed; `prikk branch reopen heads/x` opens it again";

/// Every file under `.prikk` (but the derived caches and the lock files that come and go) with its size: a refusal must leave it as it was.
fn tree(repo: &Path) -> Vec<(String, u64)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, u64)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .to_string();
            if name.starts_with(".prikk/cache") || name.ends_with(".lock") {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                walk(&path, base, out);
            } else {
                out.push((name, entry.metadata().unwrap().len()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo.join(".prikk"), repo, &mut out);
    out.sort();
    out
}

fn author(repo: &Path, args: &[&str]) -> Output {
    prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "key-one")
        .env("PRIKK_MAINTAINER_SEED_FILE", support::seed_file(SEED_ONE))
        .env("PRIKK_AUTHOR_KEY_ID", "e2e-author")
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"),
        )
        .args(args)
        .output()
        .unwrap()
}

/// **One shape for the one sentence** (0.65.0 Series 3c, W2): every writer's refusal has a line that *begins* `error: precondition not met: ` and then the sentence,
/// the form every named refusal prints in text (`PrikkError::Refusal` displays it so). A writer that prints it bare, or after other words, goes red here.
fn expect_closed_refusal(output: &Output, said: &str, what: &str) {
    assert_eq!(output.status.code(), Some(1), "{what}: {}", stderr(output));
    let line = format!("error: precondition not met: {said}");
    assert!(
        stderr(output).lines().any(|l| l.starts_with(&line)),
        "{what}: no line begins {line:?}: {}",
        stderr(output)
    );
}

/// What `branch close` cannot do (it refuses a branch that owns queued work), done directly: `ref_name` published closed over its current RefState, as a
/// binary of 0.64.0 or earlier leaves a branch that a patch was queued for before it was closed.
fn force_close(repo: &Path, ref_name: &str) {
    let layout = RepositoryLayout::open(repo).unwrap();
    let store = RefStore::new(layout.clone());
    let previous = pointer(repo, ref_name);
    let current = state_of(repo, previous);
    let signer = Ed25519MaintainerSigner::from_seed(
        "key-one",
        &[
            0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0x44, 0x44, 0x55, 0x55, 0x66, 0x66, 0x77, 0x77,
            0x88, 0x88, 0x99, 0x99, 0xaa, 0xaa, 0xbb, 0xbb, 0xcc, 0xcc, 0xdd, 0xdd, 0xee, 0xee,
            0xff, 0xff, 0x00, 0x00,
        ],
    )
    .unwrap();
    let sign = |object_type: ObjectType, schema: u32, bytes: Vec<u8>| {
        let mut envelope = ObjectEnvelope::unsigned(object_type, schema, bytes);
        let id = envelope.object_id();
        envelope
            .add_signature(maintainer_signature(&signer, object_type, id).unwrap())
            .unwrap();
        envelope
    };
    let state = RefStatePayload {
        ref_name: ref_name.to_string(),
        kind: current.kind,
        target_object_id: current.target_object_id,
        update_seq: current.update_seq + 1,
        previous_ref_state_id: Some(previous),
        required_attestation_ids: current.required_attestation_ids.clone(),
        closed: true,
    };
    let state_envelope = sign(
        ObjectType::RefState,
        REF_STATE_CLOSED_SCHEMA,
        state.to_canonical_bytes().unwrap(),
    );
    let update = RefUpdatePayload {
        ref_name: ref_name.to_string(),
        old_ref_state_id: Some(previous),
        new_ref_state_id: state_envelope.object_id(),
        new_target_object_id: current.target_object_id,
        update_seq: current.update_seq + 1,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let update_envelope = sign(
        ObjectType::RefUpdate,
        1,
        update.to_canonical_bytes().unwrap(),
    );
    let mut objects = FileObjectStore::new(layout);
    store
        .publish_with_object_store(
            &mut objects,
            &RefPublication {
                ref_name: ref_name.to_string(),
                expected_previous_ref_state_id: Some(previous),
                ref_state: state_envelope,
                ref_update: update_envelope,
            },
        )
        .unwrap();
    assert!(state_of(repo, pointer(repo, ref_name)).closed);
}

fn write(repo: &Path, name: &str, text: &str) {
    std::fs::write(repo.join(name), text).unwrap();
}

/// `commit --ref` onto a closed branch whose tip is this worktree's baseline (the one shape the worktree guard lets through, Series 2): refuses, queues nothing.
#[test]
fn commit_ref_onto_a_closed_branch_refuses_and_queues_nothing() {
    let repo = seeded("a-commit-ref");
    closed_x(&repo);
    write(&repo, "q.md", "q\n");
    let before = tree(&repo);
    let out = author(&repo, &["commit", "-m", "q", "--ref", "heads/x"]);
    expect_closed_refusal(&out, X_CLOSED, "commit --ref heads/x");
    assert_eq!(tree(&repo), before, "a refusal writes nothing");
    let _ = std::fs::remove_dir_all(&repo);
}

/// The current branch closed: `commit`, `seal` and `rollback-draft` without `--ref` say it in **the one sentence**, then the way to work elsewhere; **and the
/// readers that refuse a closed current branch still do, in 0.64.0's words, which do not advise a reopen** (0.65.0 Series 3b, R1: a reader only wants to read).
/// **Perturb:** put `reopen_clause` back into the store's `current_branch()` (the reader's refusal): the reader assertion below goes red.
#[test]
fn the_closed_current_branch_refuses_the_writers_in_the_one_clause_and_readers_read_it() {
    let repo = seeded("a-current");
    ok(
        &one(&repo, &["branch", "close", "heads/main"]),
        "branch close heads/main",
    );
    let said = "heads/main is closed; `prikk branch reopen heads/main` opens it again; or, to work on another branch, ";
    write(&repo, "q.md", "q\n");
    let before = tree(&repo);
    for args in [
        vec!["commit", "-m", "q"],
        vec!["seal", "--allow-no-audit"],
        vec!["rollback-draft", "--append-inverse", "-m", "r"],
    ] {
        let out = author(&repo, &args);
        expect_closed_refusal(&out, said, &args.join(" "));
        // W1: the writers' route does not invite `--ref` (it would refuse on this branch in the same sentence); the readers' route below keeps it.
        assert!(
            !stderr(&out).contains("--ref"),
            "{}: {}",
            args.join(" "),
            stderr(&out)
        );
        assert!(
            stderr(&out).contains(
                "prikk branch create heads/<new> --from heads/<name>` makes one to switch to"
            ),
            "the route to another branch is kept: {}",
            stderr(&out)
        );
    }
    assert_eq!(tree(&repo), before, "a refusal writes nothing");
    // 0.67.0 A1: a reader reads a closed current branch, as with `--ref`, and is not told to reopen (`v067c` holds every reader).
    for reader in [vec!["log"], vec!["tree"], vec!["worktree-status"]] {
        let out = prikk(&repo).args(&reader).output().unwrap();
        // (`worktree-status` exits 1 here for `q.md`, with `--ref` too: the worktree has changes.)
        assert!(
            !stderr(&out).contains("which is closed"),
            "{} reads a closed current branch: {}",
            reader.join(" "),
            stderr(&out)
        );
        let mut with_ref = reader.clone();
        with_ref.extend(["--ref", "heads/main"]);
        let given = prikk(&repo).args(&with_ref).output().unwrap();
        assert_eq!(
            (out.status.code(), out.stdout, out.stderr),
            (given.status.code(), given.stdout, given.stderr),
            "{} answers as with --ref heads/main",
            reader.join(" ")
        );
    }
    // `status` reports the pointer and does not refuse, and it does not advise a reopen either (the handoff's `log` and `status`).
    let status = prikk(&repo).arg("status").output().unwrap();
    assert!(
        !stderr(&status).contains("reopen")
            && !String::from_utf8_lossy(&status.stdout).contains("reopen"),
        "status is not told to reopen: {} {}",
        stderr(&status),
        String::from_utf8_lossy(&status.stdout)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// `rollback-draft --append-inverse --ref` onto a closed branch.
#[test]
fn rollback_draft_ref_onto_a_closed_branch_refuses() {
    let repo = seeded("a-rollback");
    closed_x(&repo);
    let before = tree(&repo);
    let out = author(
        &repo,
        &[
            "rollback-draft",
            "--append-inverse",
            "-m",
            "r",
            "--ref",
            "heads/x",
        ],
    );
    expect_closed_refusal(&out, X_CLOSED, "rollback-draft --ref heads/x");
    assert_eq!(tree(&repo), before, "a refusal writes nothing");
    let _ = std::fs::remove_dir_all(&repo);
}

/// `seal --ref` of a patch queued for a branch that is closed afterwards (what an older binary leaves): refuses on the RefState its swap expects; the patch stays
/// queued, nothing is sealed, and `uncommit` still takes it back.
#[test]
fn seal_onto_a_closed_branch_refuses_and_uncommit_still_works() {
    let repo = seeded("a-seal");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "branch create",
    );
    write(&repo, "q.md", "q\n");
    let queued = author(&repo, &["commit", "-m", "q", "--ref", "heads/x"]);
    ok(&queued, "commit --ref heads/x while open");
    let patch_id = String::from_utf8_lossy(&queued.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("patch id: ").map(str::to_string))
        .unwrap();
    force_close(&repo, "heads/x");
    let closed_id = pointer(&repo, "heads/x");
    let before = tree(&repo);
    let out = one(&repo, &["seal", "--allow-no-audit", "--ref", "heads/x"]);
    expect_closed_refusal(&out, X_CLOSED, "seal --ref heads/x");
    assert_eq!(pointer(&repo, "heads/x"), closed_id);
    assert_eq!(tree(&repo), before, "a refusal writes nothing");
    let back = author(&repo, &["uncommit", &patch_id]);
    ok(&back, "uncommit still works on a closed branch's queue");
    let _ = std::fs::remove_dir_all(&repo);
}

/// `merge --into` a closed branch: refuses, writes nothing, and the closed branch keeps its RefState.
#[test]
fn merge_into_a_closed_branch_refuses() {
    let repo = seeded("a-merge");
    let baseline = state_of(&repo, pointer(&repo, "heads/main")).target_object_id;
    for name in ["heads/x", "heads/y"] {
        ok(
            &one(&repo, &["branch", "create", name, "--from", "heads/main"]),
            "branch create",
        );
    }
    write(&repo, "y.md", "y\n");
    ok(
        &author(&repo, &["commit", "-m", "y", "--ref", "heads/y"]),
        "commit heads/y",
    );
    ok(
        &one(&repo, &["seal", "--allow-no-audit", "--ref", "heads/y"]),
        "seal heads/y",
    );
    ok(
        &one(&repo, &["branch", "close", "heads/x"]),
        "branch close heads/x",
    );
    let closed_id = pointer(&repo, "heads/x");
    let before = tree(&repo);
    let out = one(
        &repo,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &baseline.to_string(),
            "--into",
            "heads/x",
            "--from",
            "heads/y",
        ],
    );
    expect_closed_refusal(&out, X_CLOSED, "merge --into heads/x");
    assert_eq!(pointer(&repo, "heads/x"), closed_id);
    assert_eq!(tree(&repo), before, "a refusal writes nothing");
    let _ = std::fs::remove_dir_all(&repo);
}

/// `sync seal` onto a closed branch (the claims came from a second repository holding new work on `heads/x`).
#[test]
fn sync_seal_onto_a_closed_branch_refuses() {
    let repo = seeded("a-sync-r");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "branch create",
    );
    let work = repo
        .parent()
        .unwrap()
        .join(format!("{}-s", repo.file_name().unwrap().to_string_lossy()));
    std::fs::create_dir_all(&work).unwrap();
    let archive = work.join("r.prepo");
    ok(
        &one(&repo, &["archive", "export", &archive.to_string_lossy()]),
        "archive export",
    );
    ok(&prikk(&work).arg("init").output().unwrap(), "init s");
    adopt(&work, "key-one", SEED_ONE);
    ok(
        &one(
            &work,
            &["archive", "import", &archive.to_string_lossy(), "--adopt"],
        ),
        "archive import",
    );
    ok(
        &one(&work, &["branch", "switch", "heads/x"]),
        "switch s to heads/x",
    );
    write(&work, "s.md", "s\n");
    ok(&author(&work, &["commit", "-m", "s"]), "commit in s");
    ok(&one(&work, &["seal", "--allow-no-audit"]), "seal in s");

    ok(
        &one(&repo, &["branch", "close", "heads/x"]),
        "branch close heads/x",
    );
    let have = work.join("have");
    let exchange = work.join("ex");
    let claims = work.join("claims");
    ok(
        &one(
            &repo,
            &[
                "sync",
                "have",
                "heads/x",
                "--output",
                &have.to_string_lossy(),
            ],
        ),
        "sync have",
    );
    ok(
        &one(
            &work,
            &[
                "sync",
                "build",
                "heads/x",
                "--have",
                &have.to_string_lossy(),
                "--output",
                &exchange.to_string_lossy(),
            ],
        ),
        "sync build",
    );
    ok(
        &one(
            &repo,
            &[
                "sync",
                "accept",
                &exchange.to_string_lossy(),
                "--claims-out",
                &claims.to_string_lossy(),
            ],
        ),
        "sync accept",
    );
    let closed_id = pointer(&repo, "heads/x");
    let before = tree(&repo);
    let out = one(
        &repo,
        &[
            "sync",
            "seal",
            "heads/x",
            "--claims",
            &claims.to_string_lossy(),
        ],
    );
    assert_ne!(out.status.code(), Some(0), "{}", stderr(&out));
    let all = format!("{}{}", stderr(&out), String::from_utf8_lossy(&out.stdout));
    assert!(all.contains(X_CLOSED), "{all}");
    // The last line of `sync seal` is the same refusal in the same form (the per-claim line above it is the batch's own report).
    assert!(
        all.lines()
            .any(|l| l.starts_with(&format!("error: precondition not met: {X_CLOSED}"))),
        "{all}"
    );
    assert_eq!(pointer(&repo, "heads/x"), closed_id);
    assert_eq!(tree(&repo), before, "a refusal writes nothing");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&work);
}

/// `branch create` over a closed name says it is closed and names the way, where it said only that the name exists; over an open one it still says *already
/// exists*.
#[test]
fn branch_create_over_a_closed_name_names_reopen() {
    let repo = seeded("a-create");
    closed_x(&repo);
    let before = tree(&repo);
    let out = one(
        &repo,
        &["branch", "create", "heads/x", "--from", "heads/main"],
    );
    expect_closed_refusal(&out, X_CLOSED, "branch create heads/x");
    assert!(!stderr(&out).contains("already exists"), "{}", stderr(&out));
    assert_eq!(tree(&repo), before);
    let open = one(
        &repo,
        &["branch", "create", "heads/main", "--from", "heads/main"],
    );
    assert_eq!(open.status.code(), Some(1));
    assert!(
        stderr(&open).contains("already exists"),
        "{}",
        stderr(&open)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// Reading a closed branch's tip is not extending it: `branch create --from` and `tag create --target` still work.
#[test]
fn reading_a_closed_tip_is_not_extending_it() {
    let repo = seeded("a-reads");
    closed_x(&repo);
    ok(
        &one(&repo, &["branch", "create", "heads/n", "--from", "heads/x"]),
        "branch create --from a closed branch",
    );
    ok(
        &one(&repo, &["tag", "create", "tags/t", "--target", "heads/x"]),
        "tag create --target a closed branch",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// Reopen is the way back: after it, the writer that refused goes through.
#[test]
fn after_reopen_the_writers_go_through() {
    let repo = seeded("a-after-reopen");
    closed_x(&repo);
    write(&repo, "q.md", "q\n");
    expect_closed_refusal(
        &author(&repo, &["commit", "-m", "q", "--ref", "heads/x"]),
        X_CLOSED,
        "commit before reopen",
    );
    ok(&one(&repo, &["branch", "reopen", "heads/x"]), "reopen");
    ok(
        &author(&repo, &["commit", "-m", "q", "--ref", "heads/x"]),
        "commit after reopen",
    );
    ok(
        &one(&repo, &["seal", "--allow-no-audit", "--ref", "heads/x"]),
        "seal after reopen",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.66.0 Series 1 fix round 2, W1 (**owner-ruled: `mv` stays**): `mv` on a closed current branch still works, because a shell rename would lose the rename (the next
/// commit would record `deleted` and `added`) and a refusal would prevent nothing. Its declaration is authored into the next commit **that names an open branch**:
/// a plain `commit` refuses with the closed-branch sentence, `branch switch` refuses while the rename is pending (naming it), and `commit --ref <open>` then
/// `seal --ref <open>` publish a diff that says `renamed`.
///
/// **Red control:** make `mv` refuse on a closed current branch (the precondition `commit` uses, taken at `mv.rs` under its lock) and this goes red at the first `mv`.
#[test]
fn mv_on_a_closed_current_branch_still_works_and_its_rename_lands_on_an_open_branch() {
    let repo = seeded("w1-mv");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "branch create heads/other",
    );
    ok(
        &one(&repo, &["branch", "close", "heads/main"]),
        "branch close heads/main",
    );
    ok(
        &author(&repo, &["mv", "s.txt", "t.txt"]),
        "mv on a closed current branch",
    );
    assert!(repo.join("t.txt").exists() && !repo.join("s.txt").exists());

    // A plain commit still refuses with the one sentence.
    let said = "heads/main is closed; `prikk branch reopen heads/main` opens it again; or, to work on another branch, ";
    expect_closed_refusal(
        &author(&repo, &["commit", "-m", "plain"]),
        said,
        "commit with the default branch closed",
    );
    // A switch refuses while the rename is pending, and names it.
    let switch = author(&repo, &["branch", "switch", "heads/other"]);
    assert_eq!(switch.status.code(), Some(1), "{}", stderr(&switch));
    assert!(
        stderr(&switch).contains("rename declaration s.txt -> t.txt"),
        "the switch names the pending rename: {}",
        stderr(&switch)
    );
    // The declaration lands, as a rename, on an open branch named with `--ref`.
    ok(
        &author(
            &repo,
            &["commit", "--ref", "heads/other", "-m", "the rename"],
        ),
        "commit --ref heads/other",
    );
    ok(
        &author(&repo, &["seal", "--allow-no-audit", "--ref", "heads/other"]),
        "seal --ref heads/other",
    );
    let diff = author(
        &repo,
        &["diff", "--from", "heads/main", "--to", "heads/other"],
    );
    ok(&diff, "diff heads/main heads/other");
    let said_diff = String::from_utf8_lossy(&diff.stdout).to_string();
    assert!(
        said_diff.contains("renamed s.txt -> t.txt"),
        "the diff says renamed, not deleted and added: {said_diff}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

/// The `current_branch` of the command's `--format json` document; `None` is `null`.
fn current_branch_of(repo: &Path, args: &[&str]) -> Option<String> {
    let mut json_args = args.to_vec();
    json_args.extend(["--format", "json"]);
    let out = author(repo, &json_args);
    ok(&out, &json_args.join(" "));
    let document = support::json::parse(&stdout_of(&out));
    let value = document.get("current_branch");
    (!value.is_null()).then(|| value.as_str().to_string())
}

/// `branch list --all`: each row of the JSON as (ref name, `current`, `closed`), and the text's lines.
fn listing_of(repo: &Path) -> (Vec<(String, bool, bool)>, Vec<String>) {
    let json = author(repo, &["branch", "list", "--all", "--format", "json"]);
    ok(&json, "branch list --all --format json");
    let rows = support::json::parse(&stdout_of(&json))
        .get("branches")
        .as_array()
        .iter()
        .map(|row| {
            (
                row.get("ref_name").as_str().to_string(),
                row.get("current").as_bool(),
                row.get("closed").as_bool(),
            )
        })
        .collect();
    let text = author(repo, &["branch", "list", "--all"]);
    ok(&text, "branch list --all");
    (rows, stdout_of(&text).lines().map(str::to_string).collect())
}

/// 0.66.0 Series 1 fix round 2, W5: **where `.prikk/current-branch` names a closed branch, `status`, `log` and `worktree-status` say so**
/// (*current branch: heads/main (closed)*), not *<unresolved; run `prikk doctor`>*, which led nowhere (`doctor` repeats the refusal). Exit 0 as before. **0.66.0 W5c:** the
/// JSON's `current_branch` names the same branch (it was `null`). **The control:** a pointer naming a ref that does not exist is still unresolved, and `null`.
///
/// **Red controls:** drop the *(closed)* arm of `current_branch_line` (`current_branch.rs`), or put the value `status`'s text line, `log` or `worktree-status` takes back on
/// `defaulted_current_branch`: this goes red.
#[test]
fn the_current_branch_line_names_a_closed_branch_and_every_other_unresolved_case_keeps_its_line() {
    let repo = seeded("w5-line");
    ok(
        &one(&repo, &["branch", "close", "heads/main"]),
        "branch close heads/main",
    );
    for args in [
        vec!["status"],
        vec!["log", "--ref", "heads/main"],
        vec!["worktree-status", "--ref", "heads/main"],
    ] {
        let out = author(&repo, &args);
        ok(&out, &args.join(" "));
        let text = stdout_of(&out);
        assert!(
            text.lines()
                .any(|l| l == "current branch: heads/main (closed)"),
            "{}: {text}",
            args.join(" ")
        );
        assert!(!text.contains("unresolved"), "{}: {text}", args.join(" "));
        // 0.66.0 W5c: the JSON names the same branch the line does (it was `null`).
        assert_eq!(
            current_branch_of(&repo, &args),
            Some("heads/main".to_string()),
            "{}",
            args.join(" ")
        );
    }

    // The control: a pointer naming a ref that does not exist is not a closed branch, and keeps today's line.
    std::fs::write(repo.join(".prikk/current-branch"), "heads/gone\n").unwrap();
    for args in [
        vec!["status"],
        vec!["log", "--ref", "heads/main"],
        vec!["worktree-status", "--ref", "heads/main"],
    ] {
        let out = author(&repo, &args);
        ok(&out, &args.join(" "));
        let text = stdout_of(&out);
        assert!(
            text.lines()
                .any(|l| l == "current branch: <unresolved; run `prikk doctor`>"),
            "{}: {text}",
            args.join(" ")
        );
        assert!(!text.contains("(closed)"), "{}: {text}", args.join(" "));
        // `null` keeps one meaning: the pointer names a branch that does not exist.
        assert_eq!(current_branch_of(&repo, &args), None, "{}", args.join(" "));
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.66.0 Series 3, W5b: **two messages that said the current branch *cannot be resolved* now say it is closed, where that is the reason** (`status` already says
/// *current branch: heads/main (closed)*). `branch switch heads/<missing>` and `doctor --restore-queue-target` with no witness. **Words only:** what refuses, the
/// flags and the way-out clause are unchanged (neither form has a `--format json`). **The control:** a pointer naming a ref that does not exist keeps *cannot be resolved*
/// (and *cannot resolve*) in both.
///
/// **Red control:** delete the `closed_current_branch` arm in `branch_switch.rs`'s `missing_target_sentence`, or in `restore_queue_target.rs`'s `(Err(_), false)` arm: this goes red
/// at that one message, the other still green.
#[test]
fn the_closed_current_branch_is_named_where_two_messages_said_it_cannot_be_resolved() {
    let repo = seeded("w5b-words");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "branch create heads/other",
    );
    write(&repo, "q.md", "q\n");
    ok(
        &author(&repo, &["commit", "--ref", "heads/other", "-m", "q"]),
        "commit --ref heads/other",
    );
    ok(
        &one(&repo, &["branch", "close", "heads/main"]),
        "branch close heads/main",
    );
    // What `--restore-queue-target` is for: a queued commit whose owner and witness are gone.
    let session = repo.join(".prikk/active/default");
    std::fs::remove_file(session.join("witness")).unwrap();
    std::fs::remove_file(session.join("ref-name")).unwrap();

    let switch = author(&repo, &["branch", "switch", "heads/nope"]);
    assert_eq!(switch.status.code(), Some(1), "{}", stderr(&switch));
    assert!(
        stderr(&switch)
            .contains("heads/nope does not exist, and the current branch heads/main is closed: run `prikk branch switch heads/<name>` to a branch that exists and is open"),
        "{}",
        stderr(&switch)
    );
    assert!(
        !stderr(&switch).contains("cannot be resolved"),
        "{}",
        stderr(&switch)
    );

    let restore = author(
        &repo,
        &["doctor", "--restore-queue-target", "--ref", "heads/other"],
    );
    assert_eq!(restore.status.code(), Some(1), "{}", stderr(&restore));
    assert!(
        stderr(&restore).contains("your current branch heads/main is closed, so it cannot be compared against heads/other; pass --not-current-branch to restore to heads/other anyway"),
        "{}",
        stderr(&restore)
    );
    assert!(
        !stderr(&restore).contains("cannot resolve"),
        "{}",
        stderr(&restore)
    );

    // The control: a pointer naming a ref that does not exist keeps today's words in both.
    std::fs::write(repo.join(".prikk/current-branch"), "heads/gone\n").unwrap();
    let switch = author(&repo, &["branch", "switch", "heads/nope"]);
    assert!(
        stderr(&switch)
            .contains("heads/nope does not exist, and the current branch cannot be resolved: "),
        "{}",
        stderr(&switch)
    );
    let restore = author(
        &repo,
        &["doctor", "--restore-queue-target", "--ref", "heads/other"],
    );
    assert!(
        stderr(&restore).contains(
            "prikk cannot resolve your current branch, so it cannot be compared against heads/other"
        ),
        "{}",
        stderr(&restore)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.66.0 Series 3b, W5c: **every report names the branch `.prikk/current-branch` names, open or closed** -- `status`'s JSON with an empty queue and with a queued
/// commit (two places build it), and `branch list`, where the row says `"current": true` beside `"closed": true` and the text stars it. **The control:** a
/// pointer naming a ref that does not exist marks no row.
///
/// **Red controls:** put either `status --format json` value, or `branch list`'s, back on `defaulted_current_branch`: this goes red at that report.
#[test]
fn every_report_names_the_branch_you_are_on_closed_or_not() {
    let repo = seeded("w5c-reports");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "branch create heads/other",
    );
    ok(
        &one(&repo, &["branch", "close", "heads/main"]),
        "branch close heads/main",
    );
    let main = Some("heads/main".to_string());
    assert_eq!(current_branch_of(&repo, &["status"]), main, "empty queue");
    write(&repo, "q.md", "q\n");
    ok(
        &author(&repo, &["commit", "--ref", "heads/other", "-m", "q"]),
        "commit --ref heads/other",
    );
    assert_eq!(
        current_branch_of(&repo, &["status"]),
        main,
        "a queued commit"
    );

    let (rows, lines) = listing_of(&repo);
    assert_eq!(
        rows,
        vec![
            ("heads/main".to_string(), true, true),
            ("heads/other".to_string(), false, false),
        ]
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("* heads/main ") && l.ends_with(" (closed)")),
        "{lines:?}"
    );

    std::fs::write(repo.join(".prikk/current-branch"), "heads/gone\n").unwrap();
    assert_eq!(current_branch_of(&repo, &["status"]), None);
    let (rows, lines) = listing_of(&repo);
    assert!(rows.iter().all(|(_, current, _)| !current), "{rows:?}");
    assert!(lines.iter().all(|l| !l.starts_with("* ")), "{lines:?}");
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.66.0 Series 3b, W5c: **a decision still takes the branch a command defaults to, which is none where the branch is closed.** The one place the two
/// answers differ in what a command says: a stopped materialization whose marker names no target. `status` names no branch to check out or switch to --
/// naming `heads/main` would advise a switch that refuses -- while the same `status` says *current branch: heads/main (closed)*. This holds the separation.
///
/// **Red control:** give `interrupted_routes` `branch_you_are_on`'s value (either `status` path) and this goes red.
#[test]
fn a_closed_current_branch_is_reported_but_is_no_commands_default() {
    let repo = seeded("w5c-decision");
    ok(
        &one(&repo, &["branch", "close", "heads/main"]),
        "branch close heads/main",
    );
    std::fs::write(repo.join(".prikk/worktree.marker"), b"1").unwrap();
    let text = author(&repo, &["status"]);
    ok(&text, "status");
    let text = stdout_of(&text);
    assert!(
        text.lines()
            .any(|l| l == "current branch: heads/main (closed)"),
        "{text}"
    );
    assert!(
        text.contains("run prikk checkout --patch-materialize --ref <the current branch> or prikk branch switch <the current branch>"),
        "{text}"
    );
    let json = author(&repo, &["status", "--format", "json"]);
    ok(&json, "status --format json");
    let json = stdout_of(&json);
    assert!(
        json.contains("prikk branch switch <the current branch>"),
        "{json}"
    );
    assert!(!json.contains("prikk branch switch heads/main"), "{json}");
    let _ = std::fs::remove_dir_all(&repo);
}
