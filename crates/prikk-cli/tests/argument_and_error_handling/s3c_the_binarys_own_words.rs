//! 0.67.0 Series 3 C: sentences the binary printed that were wrong, each held by what it says now, and where a refusal names a way, the way
//! followed.
//!
//! - C1 (F-2a-1): `init` of a directory that is not there said only *No such file or directory*; it names the path and the ways in.
//! - C3 (F-2b-7): `doctor`'s held-lock line said *"a active lock"*; the article fits every kind.
//! - C8 (F-2d-6): a key id that is not one was called an *"invalid signature"*; the refusal names the argument, the variable or the file.
//! - C9: `trust maintainer add` of a malformed key id or public key printed the fallback id `refused`; each has its own id; so has a file in the way of
//!   `bundle import --adopt`.
//! - C6 (F-2d-3): `worktree-status` behind a branch that deleted files counts and names them as deletions.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::Path;
use std::process::Output;

use crate::support;

fn run(dir: &Path, args: &[&str]) -> Output {
    support::prikk(dir).args(args).output().unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn init_of_a_directory_that_is_not_there_names_it_and_the_way_in_works() {
    let parent = support::unique_repo("s3c-c1");
    std::fs::create_dir_all(&parent).unwrap();
    let missing = parent.join("not-yet");
    let path = missing.to_str().unwrap();
    let refused = run(&parent, &["init", path]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!(
            "{path} does not exist (nothing was written); create it and run `prikk init` again, or run `prikk setup {path}`, which \
             creates it and sets up your keys"
        )),
        "{said}"
    );
    assert!(!said.contains("No such file or directory"), "{said}");
    // Windows says "The system cannot find the file specified. (os error 2)": the Unix sentence above can never fail there, this can.
    assert!(!said.contains("os error"), "{said}");
    assert!(!missing.exists(), "nothing was written");
    // The first way in: create it, and `init` again.
    std::fs::create_dir(&missing).unwrap();
    support::ok(&run(&parent, &["init", path]), "init after mkdir");
    support::ok(&run(&missing, &["verify"]), "verify");
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn doctor_names_a_held_lock_with_an_article_that_fits_its_kind() {
    let repo = support::unique_repo("s3c-c3");
    support::init(&repo);
    std::fs::write(
        repo.join(".prikk/active/default/active.lock"),
        format!(
            "pid={}\nkind=active\nnote=PR-007 lock has no stale-lock stealing yet\n",
            std::process::id()
        ),
    )
    .unwrap();
    let said = text(&run(&repo, &["doctor"]));
    assert!(said.contains("a lock of kind active is held: "), "{said}");
    assert!(!said.contains("a active"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_key_id_that_is_not_one_is_named_where_it_came_from_with_its_own_id() {
    let repo = support::unique_repo("s3c-c8");
    support::init(&repo);
    let pasted = "ed25519-0011223344556677 (key-file x)";
    let why = "is not a key id: a key id must contain only ASCII letters, digits, '-' or '_'";

    // A real public key, so only the key id is wrong.
    let public_key = support::maintainer_public_key_hex();
    let add = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            pasted,
            "--public-key",
            &public_key,
            "--format",
            "json",
        ],
    );
    let said = text(&add);
    assert_eq!(add.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!("--key-id `{pasted}` {why}")),
        "{said}"
    );
    assert!(!said.contains("invalid signature"), "{said}");
    let document = support::json::parse(&String::from_utf8_lossy(&add.stdout));
    assert_eq!(
        document.get("refusal").as_str(),
        "maintainer-key-id-malformed",
        "{said}"
    );

    let check = run(&repo, &["trust", "maintainer", "check", "--key-id", pasted]);
    let said = text(&check);
    assert_eq!(check.status.code(), Some(2), "{said}");
    assert!(
        said.contains(&format!("--key-id `{pasted}` {why}")),
        "{said}"
    );

    let seal = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "BAD!")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    let said = text(&seal);
    assert_ne!(seal.status.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!(
            "PRIKK_MAINTAINER_KEY_ID holds `BAD!`, which {why}"
        )),
        "{said}"
    );
    assert!(!said.contains("invalid signature"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_public_key_that_is_not_one_is_named_with_its_own_id() {
    let repo = support::unique_repo("s3c-c9-key");
    support::init(&repo);
    let add = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "ed25519-zzz",
            "--public-key",
            "nothex",
            "--format",
            "json",
        ],
    );
    let said = text(&add);
    assert_eq!(add.status.code(), Some(1), "{said}");
    assert!(
        said.contains("--public-key `nothex` is not a public key: a public key must be 64 lowercase hex characters"),
        "{said}"
    );
    assert!(!said.contains("persisted data"), "{said}");
    let document = support::json::parse(&String::from_utf8_lossy(&add.stdout));
    assert_eq!(
        document.get("refusal").as_str(),
        "maintainer-public-key-malformed",
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// C6 (F-2d-3): after a sealed rollback the branch has deleted a file this worktree still holds. `worktree-status` said *"0 file(s) it
/// added … not a deletion"*; it counts and names the deletion as one, and the switch it names catches the worktree up.
#[test]
fn behind_a_branch_that_deleted_a_file_the_status_names_the_deletion_and_its_way_works() {
    let repo = support::unique_repo("s3c-c6");
    support::init(&repo);
    support::generation(&repo, "heads/main", "keep.txt", b"k\n", "base");
    let drafted = support::prikk(&repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(["rollback-draft", "--append-inverse", "-m", "back"])
        .output()
        .unwrap();
    support::ok(&drafted, "rollback-draft");
    support::ok(&support::seal(&repo, "heads/main"), "seal the rollback");
    let status = run(&repo, &["worktree-status"]);
    let said = text(&status);
    assert!(
        said.contains(
            "worktree: behind heads/main (since this worktree was last written from it, heads/main deleted 1 file(s) that are still \
             here: keep.txt); run `prikk branch switch <the current branch>`"
        ),
        "{said}"
    );
    assert!(!said.contains("0 file(s)"), "{said}");
    support::ok(
        &run(&repo, &["branch", "switch", "heads/main"]),
        "the named switch",
    );
    assert!(
        !repo.join("keep.txt").exists(),
        "the switch removed the deleted file"
    );
    support::ok(&run(&repo, &["verify"]), "verify");
    let _ = std::fs::remove_dir_all(&repo);
}

/// C9: `bundle import --adopt` over a file in the way printed the fallback id `refused`; it has its own, and the way the message names
/// (move the file aside) lets the same import through.
#[test]
fn a_file_in_the_way_of_an_adoption_has_its_own_id_and_moving_it_aside_works() {
    let src = support::unique_repo("s3c-c9-adopt-src");
    support::init(&src);
    support::generation(&src, "heads/main", "keep.txt", b"k\n", "keep");
    let bundle = src.with_extension("bundle");
    support::ok(
        &run(
            &src,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    let dst = support::unique_repo("s3c-c9-adopt-dst");
    support::init(&dst);
    support::trust_maintainer(&dst);
    std::fs::write(dst.join("keep.txt"), b"mine\n").unwrap();
    let adopt = |json: bool| {
        let mut args = vec![
            "bundle",
            "import",
            "--input",
            bundle.to_str().unwrap(),
            "--adopt",
        ];
        if json {
            args.extend(["--format", "json"]);
        }
        support::prikk(&dst)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(&args)
            .output()
            .unwrap()
    };
    let refused = adopt(true);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("1 file(s) are in the way of heads/main's files: keep.txt")
            && said.contains("(nothing was written)"),
        "{said}"
    );
    let document = support::json::parse(&String::from_utf8_lossy(&refused.stdout));
    assert_eq!(
        document.get("refusal").as_str(),
        "worktree-files-in-the-way",
        "{said}"
    );
    assert_eq!(std::fs::read(dst.join("keep.txt")).unwrap(), b"mine\n");

    std::fs::rename(dst.join("keep.txt"), dst.with_extension("aside")).unwrap();
    support::ok(&adopt(false), "the same import, the file moved aside");
    assert_eq!(std::fs::read(dst.join("keep.txt")).unwrap(), b"k\n");
    support::ok(&run(&dst, &["verify"]), "verify");
    for path in [&src, &dst] {
        let _ = std::fs::remove_dir_all(path);
    }
    let _ = std::fs::remove_file(&bundle);
    let _ = std::fs::remove_file(dst.with_extension("aside"));
}
