// SPDX-License-Identifier: Apache-2.0
//! 0.73.0 step 1, part 1: **an advance never leaves out work.** `bundle import --adopt` moves a branch only to a tip whose Block holds, through any parent, the branch's own Block and every Block
//! the delivered chain had on the way. `bundle preview --adopt` says the same; `archive import --adopt` only creates branches.
//!
//! **The state** (`drop.sh`): two machines worked from one Block, `a`. The server's branch holds `j` (one machine's work). The other machine, which has not merged `j`, sends a RefState whose
//! previous state is the server's and whose Block, `m`, has `a` behind it and not `j`. No command makes such a step (the round's report says how that was asked of every command that moves a branch);
//! it is made here by hand, with the repository's own key, through the store's publication primitive, in a repository that holds both `j`'s state and `m`.
//!
//! What is held: the delivery is **kept beside** (it lands as `remotes/heads/main`), with a sentence that says the delivery leaves out work, names the first Block it lacks and gives the
//! command; the branch, the worktree and the refs under `heads/` are byte for byte what they were; a repository with no key is told who can act; a receiver that was behind is refused the
//! same; the kept history merges; **a history repaired by a merge is taken**, also where the branch's own Block is the merge's second parent; the same chain cut into parts at each state
//! never lands a tip that leaves work out; `bundle preview --adopt` says it; `archive import --adopt` moves no branch.
//!
//! **Perturb (see the round's report):** the rule removed at its one call site makes every refusal test here fail; the rule asked of each step and not of the tip makes the repaired-history
//! test fail; the walk that stops at the first parent makes the second-parent test fail.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;

use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
    RefUpdatePayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, ObjectReader, RefPublication, RefStore,
    RepositoryLayout, maintainer_signature,
};

/// A `prikk` command with the fixed maintainer and author keys at hand.
fn prikk(repo: &Path) -> Command {
    let mut cmd = support::prikk(repo);
    cmd.env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        );
    cmd
}

/// A repository **with no key**: it holds the maintainer's public key, never the seed.
fn without_a_key(repo: &Path) -> Command {
    support::prikk(repo)
}

fn run(repo: &Path, args: &[&str]) -> Output {
    prikk(repo).args(args).output().unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn path_str(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// The state of `heads/main` and the block it names.
fn main_state(repo: &Path) -> ObjectId {
    let layout = RepositoryLayout::open(repo).unwrap();
    RefStore::new(layout)
        .read_current_ref_state_id("heads/main")
        .unwrap()
        .expect("heads/main has a state")
}

fn state_payload(repo: &Path, state: ObjectId) -> RefStatePayload {
    let reader = FileObjectStore::new(RepositoryLayout::open(repo).unwrap());
    let envelope = reader
        .read_typed(state, ObjectType::RefState)
        .unwrap()
        .expect("the state is held");
    RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version).unwrap()
}

fn tip_block(repo: &Path) -> ObjectId {
    state_payload(repo, main_state(repo)).target_object_id
}

/// Publish, in `repo`, a state of `heads/main` that follows its current one and names `target`: signed by the repository's maintainer key, as a command would. **Made by hand: no command
/// makes a state whose Block does not hold the previous state's.**
fn publish_state(repo: &Path, target: ObjectId) -> ObjectId {
    let previous = main_state(repo);
    let base = state_payload(repo, previous);
    let layout = RepositoryLayout::open(repo).unwrap();
    let signer =
        Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &support::MAINTAINER_SEED)
            .unwrap();
    let sign = |object_type, payload: Vec<u8>| -> ObjectEnvelope {
        let mut envelope = ObjectEnvelope::unsigned(object_type, 1, payload);
        let id = envelope.object_id();
        envelope
            .add_signature(maintainer_signature(&signer, object_type, id).unwrap())
            .unwrap();
        envelope
    };
    let state = sign(
        ObjectType::RefState,
        RefStatePayload {
            ref_name: "heads/main".to_string(),
            kind: RefKind::Branch,
            target_object_id: target,
            update_seq: base.update_seq + 1,
            previous_ref_state_id: Some(previous),
            required_attestation_ids: Vec::new(),
            closed: false,
        }
        .to_canonical_bytes()
        .unwrap(),
    );
    let record = sign(
        ObjectType::RefUpdate,
        RefUpdatePayload {
            ref_name: "heads/main".to_string(),
            old_ref_state_id: Some(previous),
            new_ref_state_id: state.object_id(),
            new_target_object_id: target,
            update_seq: base.update_seq + 1,
            created_at: 0,
            author_key_id: support::MAINTAINER_KEY_ID.to_string(),
        }
        .to_canonical_bytes()
        .unwrap(),
    );
    let id = state.object_id();
    RefStore::new(layout)
        .publish(&RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: Some(previous),
            ref_state: state,
            ref_update: record,
        })
        .expect("publish the state");
    id
}

/// Every file of the worktree (not `.prikk`), by name.
fn worktree(repo: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|name| name == ".prikk") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, into);
            } else {
                into.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(repo, repo, &mut files);
    files
}

fn copy_of(from: &Path, tag: &str) -> PathBuf {
    let to = support::unique_repo(tag);
    let _ = std::fs::remove_dir_all(&to);
    support::copy_dir_recursive(from, &to);
    to
}

/// The repositories of the state, and the files that carry it.
struct Drop {
    root: PathBuf,
    /// At `a` only.
    behind: PathBuf,
    /// At `j` (the server's state): holds `heads/main` at `j`.
    ahead: PathBuf,
    /// The block of `a`, of `j`, of `m` (the sender's own work) and of the merge that holds `j` and `m`.
    a: ObjectId,
    j: ObjectId,
    m: ObjectId,
    merge: ObjectId,
    /// The deliveries (each from the sender's repository at a state of its chain).
    /// The state that leaves `j` out: `a`, `j`, then `m`.
    leaves_out: PathBuf,
    leaves_out_with_records: PathBuf,
    /// The chain before it: `a`, `j`.
    up_to_j: PathBuf,
    /// The chain after it: `a`, `j`, `m`, then the merge, a state whose Block holds `j` and `m`.
    repaired: PathBuf,
    repaired_with_records: PathBuf,
    /// The archive of the sender at the state that leaves `j` out.
    archive: PathBuf,
    /// The Block of `j2`, on `j`, and the two deliveries whose chain **differs** from the receiver's (the branch takes the tip by a state of its own): the sender's own merge of `j` and `m`
    /// (taken), and the same chain with a last state whose Block is `j2`, which holds `j` and leaves `m` and the merge out (refused).
    j2: ObjectId,
    meets: PathBuf,
    meets_and_leaves_out: PathBuf,
}

impl Drop {
    fn new(tag: &str) -> Self {
        let root = support::unique_repo(tag);
        std::fs::create_dir_all(&root).unwrap();
        let start = root.join("start");
        std::fs::create_dir_all(&start).unwrap();
        support::init(&start);
        support::trust_maintainer(&start);
        support::generation(&start, "heads/main", "a.txt", b"a\n", "a");
        let a = tip_block(&start);

        // The server's machine: `j`.
        let ahead = root.join("ahead");
        support::copy_dir_recursive(&start, &ahead);
        support::generation(&ahead, "heads/main", "j.txt", b"j\n", "j");
        let j = tip_block(&ahead);

        // The sender's own work: `m`, on `a`, not having merged `j`.
        let machine = root.join("machine");
        support::copy_dir_recursive(&start, &machine);
        support::generation(&machine, "heads/main", "m.txt", b"m\n", "m");
        let m = tip_block(&machine);
        assert_ne!(j, m);

        // The merge of the two, made where both are held, by `merge`: its Block holds `j` and `m` (the one the sender's chain gets back).
        let merged = root.join("merged");
        support::copy_dir_recursive(&machine, &merged);
        let carried = root.join("carried-j");
        support::ok(
            &run(
                &ahead,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    "heads/main",
                    "--output",
                    path_str(&carried),
                ],
            ),
            "export j",
        );
        support::ok(
            &run(
                &merged,
                &["bundle", "import", "--input", path_str(&carried)],
            ),
            "import j as received",
        );
        support::ok(
            &run(
                &merged,
                &[
                    "merge",
                    "--allow-no-audit",
                    "--into",
                    "heads/main",
                    "--from",
                    "remotes/heads/main",
                ],
            ),
            "merge j into the sender's branch",
        );
        let merge = tip_block(&merged);
        assert!(![a, j, m].contains(&merge));

        // The sender's repository for the deliveries: it holds `j`'s state as its branch's (a copy of the server's), and `m` and the merge as received objects.
        let sender = root.join("sender");
        support::copy_dir_recursive(&ahead, &sender);
        for (from, name) in [(&machine, "carried-m"), (&merged, "carried-merge")] {
            let file = root.join(name);
            support::ok(
                &run(
                    from,
                    &[
                        "bundle",
                        "export",
                        "--ref",
                        "heads/main",
                        "--output",
                        path_str(&file),
                    ],
                ),
                "export for the sender",
            );
            support::ok(
                &run(&sender, &["bundle", "import", "--input", path_str(&file)]),
                "import for the sender",
            );
        }
        let export = |name: &str, with_records: bool| -> PathBuf {
            let file = root.join(name);
            let mut args = vec![
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                path_str(&file),
            ];
            if with_records {
                args.push("--with-ref-log");
            }
            support::ok(&run(&sender, &args), name);
            file
        };
        let up_to_j = export("up-to-j.bundle", true);
        publish_state(&sender, m);
        assert_eq!(tip_block(&sender), m);
        let leaves_out = export("leaves-out.bundle", false);
        let leaves_out_with_records = export("leaves-out-records.bundle", true);
        let archive = root.join("leaves-out.archive");
        support::ok(
            &run(&sender, &["archive", "export", path_str(&archive)]),
            "archive export of the sender",
        );
        publish_state(&sender, merge);
        assert_eq!(tip_block(&sender), merge);
        let repaired = export("repaired.bundle", false);
        let repaired_with_records = export("repaired-records.bundle", true);

        // The deliveries to a receiver whose chain differs: the sender's own chain is `a`, `m`, the merge.
        let meets = root.join("meets.bundle");
        support::ok(
            &run(
                &merged,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    "heads/main",
                    "--output",
                    path_str(&meets),
                ],
            ),
            "export the sender's own merge",
        );
        let ahead2 = root.join("ahead2");
        support::copy_dir_recursive(&ahead, &ahead2);
        support::generation(&ahead2, "heads/main", "j2.txt", b"j2\n", "j2");
        let j2 = tip_block(&ahead2);
        let carried_j2 = root.join("carried-j2");
        support::ok(
            &run(
                &ahead2,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    "heads/main",
                    "--output",
                    path_str(&carried_j2),
                ],
            ),
            "export j2",
        );
        let sender2 = root.join("sender2");
        support::copy_dir_recursive(&merged, &sender2);
        support::ok(
            &run(
                &sender2,
                &["bundle", "import", "--input", path_str(&carried_j2)],
            ),
            "import j2 for the second sender",
        );
        publish_state(&sender2, j2);
        let meets_and_leaves_out = root.join("meets-and-leaves-out.bundle");
        support::ok(
            &run(
                &sender2,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    "heads/main",
                    "--output",
                    path_str(&meets_and_leaves_out),
                ],
            ),
            "export the chain that ends at j2",
        );

        let behind = root.join("behind");
        support::copy_dir_recursive(&start, &behind);
        Self {
            root,
            behind,
            ahead,
            a,
            j,
            m,
            merge,
            leaves_out,
            leaves_out_with_records,
            up_to_j,
            repaired,
            repaired_with_records,
            archive,
            j2,
            meets,
            meets_and_leaves_out,
        }
    }

    fn copy(&self, from: &Path, name: &str) -> PathBuf {
        copy_of(from, &format!("part1-{name}"))
    }
}

fn import_adopt(repo: &Path, bundle: &Path, with_key: bool) -> Output {
    let args = ["bundle", "import", "--input", path_str(bundle), "--adopt"];
    if with_key {
        prikk(repo).args(args).output().unwrap()
    } else {
        without_a_key(repo).args(args).output().unwrap()
    }
}

/// The refusal: the delivery is kept beside, the branch, the worktree and the refs under `heads/` are what they were, and the sentence is the one this part says.
fn assert_kept_beside(output: &Output, label: &str) -> String {
    let text = said(output);
    assert_eq!(code(output), 0, "{label}: {text}");
    assert!(
        text.contains("leaves out"),
        "{label}: the sentence does not say the delivery leaves out work: {text}"
    );
    assert!(
        !text.contains("missing Block"),
        "{label}: a missing Block is not what a delivery that leaves work out says: {text}"
    );
    assert!(
        text.contains("remotes/heads/main"),
        "{label}: the delivery is not said to be kept beside: {text}"
    );
    text
}

struct Before {
    state: ObjectId,
    files: BTreeMap<String, Vec<u8>>,
}

impl Before {
    fn of(repo: &Path) -> Self {
        Self {
            state: main_state(repo),
            files: worktree(repo),
        }
    }

    fn holds(&self, repo: &Path, label: &str) {
        assert_eq!(main_state(repo), self.state, "{label}: the branch moved");
        assert_eq!(worktree(repo), self.files, "{label}: the worktree changed");
        let list = said(&run(repo, &["branch", "list"]));
        assert!(
            list.contains("remotes/heads/main") || list.contains("heads/main"),
            "{label}: {list}"
        );
        assert_eq!(
            support::verify(repo).status.code(),
            Some(0),
            "{label}: verify"
        );
    }
}

/// **The state of `drop.sh`, by a bundle, with a key and without, and to a receiver that is behind:** refused, kept beside, nothing of the branch moves.
#[test]
fn a_delivery_that_leaves_out_work_is_kept_beside_with_a_key_and_without() {
    let drop = Drop::new("part1-refused");
    for (label, with_key, bundle) in [
        (
            "with a key, a bundle with no records",
            true,
            &drop.leaves_out,
        ),
        (
            "with a key, a bundle with its records",
            true,
            &drop.leaves_out_with_records,
        ),
        (
            "with no key, a bundle with its records",
            false,
            &drop.leaves_out_with_records,
        ),
    ] {
        if !with_key && bundle == &drop.leaves_out {
            continue;
        }
        let repo = drop.copy(&drop.ahead, "ahead");
        let before = Before::of(&repo);
        let output = import_adopt(&repo, bundle, with_key);
        let text = assert_kept_beside(&output, label);
        // The branch's own block is the one left out, and the sentence names it and gives the way.
        assert!(
            text.contains(&drop.j.to_string()),
            "{label}: the first Block the delivery lacks is not named: {text}"
        );
        if with_key {
            assert!(
                text.contains("prikk merge"),
                "{label}: no merge command: {text}"
            );
        } else {
            assert!(
                text.contains("no maintainer key"),
                "{label}: a repository with no key is not told who can act: {text}"
            );
        }
        before.holds(&repo, label);
        let _ = std::fs::remove_dir_all(&repo);
    }

    // A receiver that is behind (at `a`): the delivery's chain is `a`, `j`, `m`. The tip lacks `j`, which the sender's branch held on the way: the sender merges it back.
    for (label, with_key) in [("behind, with a key", true), ("behind, with no key", false)] {
        let repo = drop.copy(&drop.behind, "behind");
        let before = Before::of(&repo);
        let output = import_adopt(&repo, &drop.leaves_out_with_records, with_key);
        let text = assert_kept_beside(&output, label);
        assert!(
            text.contains(&drop.j.to_string())
                && text.contains("held on the sender's side before")
                && text.contains("The sender merges that block back"),
            "{label}: {text}"
        );
        before.holds(&repo, label);
        let _ = std::fs::remove_dir_all(&repo);
    }
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// **The kept history merges** (the sentence's own command), and what the merge makes is taken by a receiver that was behind: with all files.
#[test]
fn the_kept_history_merges_and_the_merge_is_taken() {
    let drop = Drop::new("part1-merges");
    let server = drop.copy(&drop.ahead, "server");
    let output = import_adopt(&server, &drop.leaves_out_with_records, true);
    assert_kept_beside(&output, "the server");
    support::ok(
        &run(
            &server,
            &[
                "merge",
                "--allow-no-audit",
                "--into",
                "heads/main",
                "--from",
                "remotes/heads/main",
            ],
        ),
        "the sentence's merge",
    );
    assert_eq!(support::verify(&server).status.code(), Some(0));
    let files = worktree(&server);
    for name in ["a.txt", "j.txt", "m.txt"] {
        assert!(
            files.contains_key(name),
            "{name} is in the merge: {files:?}"
        );
    }
    // The merge, sent to a receiver that was behind and to one that was at `j`: both take it.
    let file = drop.root.join("server-merge.bundle");
    support::ok(
        &run(
            &server,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                path_str(&file),
            ],
        ),
        "export the merge",
    );
    for (label, from) in [("behind", &drop.behind), ("at j", &drop.ahead)] {
        let repo = drop.copy(from, "takes-the-merge");
        let output = import_adopt(&repo, &file, true);
        assert_eq!(code(&output), 0, "{label}: {}", said(&output));
        assert_eq!(
            tip_block(&repo),
            tip_block(&server),
            "{label}: the merge is not taken: {}",
            said(&output)
        );
        assert_eq!(worktree(&repo), files, "{label}: the files of the merge");
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{label}");
        let _ = std::fs::remove_dir_all(&repo);
    }
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// **A history that left work out once and got it back by a merge is sound, and is taken** (not *each step holds the step before*): the chain `a`, `j`, `m`, then a state whose Block holds `j`
/// and `m`. It is taken by a receiver at `j`, where the branch's own Block is the merge's **second** parent, and by one that was behind, with a key and without.
#[test]
fn a_history_repaired_by_a_merge_is_taken() {
    let drop = Drop::new("part1-repaired");
    let expected = {
        // The files of the merge: made by the sender's merge, where both were held.
        let mut files = BTreeMap::new();
        for (name, bytes) in [("a.txt", "a\n"), ("j.txt", "j\n"), ("m.txt", "m\n")] {
            files.insert(name.to_string(), bytes.as_bytes().to_vec());
        }
        files
    };
    for (label, from, with_key, bundle) in [
        ("at j, with a key", &drop.ahead, true, &drop.repaired),
        (
            "at j, with its records",
            &drop.ahead,
            true,
            &drop.repaired_with_records,
        ),
        (
            "at j, with no key",
            &drop.ahead,
            false,
            &drop.repaired_with_records,
        ),
        ("behind, with a key", &drop.behind, true, &drop.repaired),
        (
            "behind, with no key",
            &drop.behind,
            false,
            &drop.repaired_with_records,
        ),
    ] {
        let repo = drop.copy(from, "repaired");
        let output = import_adopt(&repo, bundle, with_key);
        assert_eq!(code(&output), 0, "{label}: {}", said(&output));
        assert_eq!(
            tip_block(&repo),
            drop.merge,
            "{label}: the repaired history is not taken: {}",
            said(&output)
        );
        assert_eq!(worktree(&repo), expected, "{label}: the files");
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{label}");
        let _ = std::fs::remove_dir_all(&repo);
    }
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// **The same chain cut into parts at each state never lands a tip that leaves work out.** The parts are the chain up to `j`, up to `m` and up to the merge; a receiver at `a` takes them in every
/// order and every subset; after each import its branch's Block is `a`, `j` or the merge, and **never `m`**, which holds `a` and not `j`.
#[test]
fn the_same_chain_cut_into_parts_never_lands_a_tip_that_leaves_work_out() {
    let drop = Drop::new("part1-parts");
    let parts: [(&str, &Path); 3] = [
        ("up to j", &drop.up_to_j),
        ("up to m", &drop.leaves_out_with_records),
        ("up to the merge", &drop.repaired_with_records),
    ];
    let mut orders: Vec<Vec<usize>> = Vec::new();
    for mask in 1_u32..8 {
        let chosen: Vec<usize> = (0..3).filter(|bit| mask & (1 << bit) != 0).collect();
        // Every order of the chosen parts.
        fn permute(rest: &mut Vec<usize>, from: usize, out: &mut Vec<Vec<usize>>) {
            if from == rest.len() {
                out.push(rest.clone());
                return;
            }
            for at in from..rest.len() {
                rest.swap(from, at);
                permute(rest, from + 1, out);
                rest.swap(from, at);
            }
        }
        permute(&mut chosen.clone(), 0, &mut orders);
    }
    let mut landed_merge = 0;
    for order in &orders {
        let repo = drop.copy(&drop.behind, "parts");
        let mut label = String::new();
        for &index in order {
            let (name, file) = parts[index];
            label = format!("{label} > {name}");
            let output = import_adopt(&repo, file, true);
            assert_eq!(code(&output), 0, "{label}: {}", said(&output));
            let block = tip_block(&repo);
            assert!(
                [drop.a, drop.j, drop.merge].contains(&block),
                "{label}: the branch's Block is {block}, a tip that leaves work out (a {}, j {}, m {}, merge {})",
                drop.a,
                drop.j,
                drop.m,
                drop.merge
            );
            assert_eq!(
                support::verify(&repo).status.code(),
                Some(0),
                "{label}: verify"
            );
        }
        landed_merge += usize::from(tip_block(&repo) == drop.merge);
        let _ = std::fs::remove_dir_all(&repo);
    }
    assert!(
        landed_merge > 0,
        "no order of the parts reaches the merge: the test measures nothing"
    );
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// `bundle preview --adopt` says the same, and writes nothing.
#[test]
fn bundle_preview_adopt_says_that_the_delivery_leaves_out_work() {
    let drop = Drop::new("part1-preview");
    let repo = drop.copy(&drop.ahead, "preview");
    let before = support::store_bytes_but_the_caches(&repo);
    let output = run(
        &repo,
        &[
            "bundle",
            "preview",
            "--input",
            path_str(&drop.leaves_out_with_records),
            "--adopt",
        ],
    );
    let text = said(&output);
    assert!(
        text.contains("leaves out") && text.contains(&drop.j.to_string()),
        "preview: {text}"
    );
    assert_eq!(support::store_bytes_but_the_caches(&repo), before);
    // And the repaired history is said to be adopted.
    let output = run(
        &repo,
        &[
            "bundle",
            "preview",
            "--input",
            path_str(&drop.repaired),
            "--adopt",
        ],
    );
    assert!(
        !said(&output).contains("leaves out"),
        "preview of the repaired history: {}",
        said(&output)
    );
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// `archive import --adopt` only creates branches: over a branch the receiver has, it moves nothing, whatever the archive holds.
#[test]
fn archive_import_adopt_only_creates_branches() {
    let drop = Drop::new("part1-archive");
    let repo = drop.copy(&drop.ahead, "archive");
    let before = Before::of(&repo);
    let output = prikk(&repo)
        .args(["archive", "import", path_str(&drop.archive), "--adopt"])
        .output()
        .unwrap();
    let text = said(&output);
    assert_eq!(main_state(&repo), before.state, "the branch moved: {text}");
    assert_eq!(
        worktree(&repo),
        before.files,
        "the worktree changed: {text}"
    );
    // An archive of a repository that has the branch under another name creates it: the branch is new there, so there is nothing to leave out.
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// **Where the branch takes the delivered tip by a state of its own** (the sender's chain differs from the receiver's, and its tip holds the branch's Block): the sender's own merge of `j` and `m`
/// is taken, with its second parent holding the branch's Block; a chain that ends at a Block holding `j` and leaving `m` and the merge out is kept beside, as the advance is, and the branch,
/// the worktree and the refs are what they were.
#[test]
fn where_the_branch_takes_the_tip_by_a_state_of_its_own_it_never_leaves_out_work() {
    let drop = Drop::new("part1-meets");
    let repo = drop.copy(&drop.ahead, "meets");
    let output = import_adopt(&repo, &drop.meets, true);
    assert_eq!(code(&output), 0, "{}", said(&output));
    assert_eq!(
        tip_block(&repo),
        drop.merge,
        "the sender's merge, whose second parent is the branch's Block, is not taken: {}",
        said(&output)
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&repo);

    let repo = drop.copy(&drop.ahead, "meets-leaves-out");
    let before = Before::of(&repo);
    let output = import_adopt(&repo, &drop.meets_and_leaves_out, true);
    let text = assert_kept_beside(&output, "a chain whose last Block leaves work out");
    assert!(
        text.contains("held on the sender's side before") && !text.contains(&drop.j2.to_string()),
        "the sentence names a Block the sender's branch had, not the tip: {text}"
    );
    before.holds(&repo, "a chain whose last Block leaves work out");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&drop.root);
}

/// **A `close` and a `reopen` keep their Block and must pass; a branch created by the import has nothing to leave out.** A branch `heads/feat` is made, closed and reopened on the sender; a
/// receiver that holds it at its creation takes the close, then the reopen, each by an adopting import; a receiver that does not hold it takes it whole.
#[test]
fn a_close_and_a_reopen_pass_and_a_branch_created_by_the_import_has_nothing_to_leave_out() {
    let root = support::unique_repo("part1-close");
    std::fs::create_dir_all(&root).unwrap();
    let sender = root.join("sender");
    std::fs::create_dir_all(&sender).unwrap();
    support::init(&sender);
    support::trust_maintainer(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"a\n", "a");
    support::ok(
        &support::branch_create(&sender, "heads/feat", "heads/main"),
        "branch create",
    );
    let holder = root.join("holder");
    support::copy_dir_recursive(&sender, &holder);
    // A closed branch is not built on (an existing rule), so the reopen is taken by a repository that holds the branch open: the one import brings the close and the reopen.
    let holder_open = root.join("holder-open");
    support::copy_dir_recursive(&sender, &holder_open);
    // A repository that does not hold `heads/feat` at all.
    let before_branch = root.join("before-branch");
    std::fs::create_dir_all(&before_branch).unwrap();
    support::init(&before_branch);
    support::trust_maintainer(&before_branch);
    support::generation(&before_branch, "heads/main", "a.txt", b"a\n", "a");

    let export = |name: &str| -> PathBuf {
        let file = root.join(name);
        support::ok(
            &run(
                &sender,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    "heads/feat",
                    "--with-ref-log",
                    "--output",
                    path_str(&file),
                ],
            ),
            name,
        );
        file
    };
    let feat_state = |repo: &Path| -> ObjectId {
        let layout = RepositoryLayout::open(repo).unwrap();
        RefStore::new(layout)
            .read_current_ref_state_id("heads/feat")
            .unwrap()
            .expect("heads/feat has a state")
    };
    support::ok(
        &support::branch_close(&sender, "heads/feat"),
        "branch close",
    );
    let closed = export("closed.bundle");
    let output = import_adopt(&holder, &closed, true);
    assert_eq!(code(&output), 0, "{}", said(&output));
    assert!(
        !said(&output).contains("leaves out"),
        "a close: {}",
        said(&output)
    );
    assert_eq!(
        feat_state(&holder),
        feat_state(&sender),
        "the close is taken: {}",
        said(&output)
    );

    support::ok(
        &run(&sender, &["branch", "reopen", "heads/feat"]),
        "branch reopen",
    );
    let reopened = export("reopened.bundle");
    let output = import_adopt(&holder_open, &reopened, true);
    assert_eq!(code(&output), 0, "{}", said(&output));
    assert!(
        !said(&output).contains("leaves out"),
        "a close and a reopen: {}",
        said(&output)
    );
    assert_eq!(
        feat_state(&holder_open),
        feat_state(&sender),
        "the close and the reopen are taken: {}",
        said(&output)
    );
    assert_eq!(support::verify(&holder_open).status.code(), Some(0));

    let output = import_adopt(&before_branch, &reopened, true);
    assert_eq!(code(&output), 0, "{}", said(&output));
    assert!(
        !said(&output).contains("leaves out"),
        "a new branch: {}",
        said(&output)
    );
    assert_eq!(
        feat_state(&before_branch),
        feat_state(&sender),
        "{}",
        said(&output)
    );
    let _ = std::fs::remove_dir_all(&root);
}
