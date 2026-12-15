//! 0.68.0 Series 1f: **every message that tells a person to make a new key names a route that works on the platform where it is printed, and that route is walked.**
//!
//! `prikk key generate --out <path>` refuses on Windows by design (a seed file there would be written at inherited permissions). So on Windows the messages name
//! `prikk key generate` and `key generate`'s own next steps say how to save what it prints (the key directory, or elsewhere with `PRIKK_MAINTAINER_SEED_FILE`). The words come
//! from one function (`prikk_store::new_key_command` and its siblings); these tests hold what a person reads and types.
//!
//! * **Two tests, one per platform, hold the words:** on Windows no message names `--out` and each names `prikk key generate`; on Unix each names the `--out` route.
//! * **The walks run on every platform.** `support::new_key_by_hand` is the Windows route (`key generate`, then the seed and its key id written by hand at a path, then
//!   `PRIKK_MAINTAINER_SEED_FILE`), and it is typed here on Unix too, so Linux CI walks the very steps a Windows person types. `support::new_key_by_route` is the route of
//!   the platform the test runs on.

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

/// A repository whose one adopted maintainer key is the suite's fixed one, `F`.
fn repo_with_f(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

/// How the Unix words name a file mode (`key generate --out` and its by-hand route: "mode 0600"). An absence check on the bare digits `0600` reads the temporary path too.
const MODE_WORDS: &str = "mode 0600";

fn route() -> String {
    prikk_store::new_key_command(prikk_store::NewKeyRole::Maintainer)
}

/// Seal one new file as the key whose seed file is `seed` (its id from the key-id file beside it), on `heads/main`.
fn seal_as(repo: &Path, seed: &Path, what: &str) -> Output {
    std::fs::write(repo.join(format!("{what}.txt")), format!("{what}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", what),
        &format!("commit {what}"),
    );
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", seed)
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap()
}

/// Seal as `F`, the suite's fixed key.
fn seal_as_f(repo: &Path, what: &str) -> Output {
    std::fs::write(repo.join(format!("{what}.txt")), format!("{what}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", what),
        &format!("commit {what}"),
    );
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap()
}

/// **Every message of the class, as a person reads it:** what each of them is made to say, with the id of the case.
fn the_messages() -> Vec<(&'static str, String)> {
    let mut said = Vec::new();
    // `retire`'s last-key refusal.
    let repo = repo_with_f("s1f-last");
    said.push((
        "retire of the last key",
        text(&run(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                support::MAINTAINER_KEY_ID,
            ],
        )),
    ));
    // A rotation to `--from`'s own key.
    said.push((
        "rotate to the key's own public key",
        text(&run(
            &repo,
            &[
                "trust",
                "maintainer",
                "rotate",
                "--from",
                support::MAINTAINER_KEY_ID,
                "--to",
                "second",
                "--public-key",
                &support::maintainer_public_key_hex(),
            ],
        )),
    ));
    // A retired key, adopted again: a second key is adopted (by this platform's route), `F` retired, and `F`'s key offered as a new id.
    let keys = support::unique_repo("s1f-messages-keys");
    let second = support::new_key_by_route(
        &|args| run(&keys, args),
        &keys.join("maintainer.seed"),
        &keys.join("maintainer.seed.key-id"),
        Some("maintainer"),
    );
    for args in [
        vec![
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &second.id,
            "--public-key",
            &second.public,
        ],
        vec![
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            support::MAINTAINER_KEY_ID,
        ],
    ] {
        support::ok(&run(&repo, &args), "set up the retired key");
    }
    said.push((
        "add of a retired key",
        text(&run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "again",
                "--public-key",
                &support::maintainer_public_key_hex(),
            ],
        )),
    ));
    // The missing-seed refusal.
    let missing = repo.join("no-such-seed");
    said.push((
        "a missing seed",
        text(
            &support::prikk(&repo)
                .env("PRIKK_MAINTAINER_SEED_FILE", &missing)
                .args(["seal", "--allow-no-audit"])
                .output()
                .unwrap(),
        ),
    ));
    // `key generate`'s own next steps.
    said.push(("key generate", text(&run(&repo, &["key", "generate"]))));
    said
}

/// **The check on the mode words holds when the path itself carries `0600`**, on every platform (the Windows runner's temporary path has carried it by chance): a
/// missing seed prints its path, the path holds the digits, and the message does not hold the words that name a mode.
#[test]
fn a_path_that_holds_0600_is_not_the_mode_words() {
    let repo = support::unique_repo("s1f-0600-in-the-path");
    let missing = repo.join("0600").join("no-such-seed");
    let said = text(
        &support::prikk(&repo)
            .env("PRIKK_MAINTAINER_SEED_FILE", &missing)
            .args(["seal", "--allow-no-audit"])
            .output()
            .unwrap(),
    );
    assert!(said.contains("0600"), "the path is printed: {said}");
    assert!(!said.contains(MODE_WORDS), "{said}");
}

/// **Windows:** no message names `--out` as the way to make a key (it refuses there), and each names `prikk key generate`, which works.
#[cfg(windows)]
#[test]
fn on_windows_no_message_names_out_and_each_names_key_generate() {
    for (case, said) in the_messages() {
        assert!(!said.contains("--out"), "{case}: {said}");
        // The words that name a file mode, not the digits: a message prints the seed's path, and the runner's temporary path carries a random number that can hold `0600`.
        assert!(!said.contains(MODE_WORDS), "{case}: {said}");
        if case != "key generate" {
            assert!(said.contains("prikk key generate"), "{case}: {said}");
        }
    }
}

/// **Unix:** each message names the `--out` route (`key generate`'s own output recommends it).
#[cfg(not(windows))]
#[test]
fn on_unix_each_message_names_the_out_route() {
    for (case, said) in the_messages() {
        if case == "key generate" {
            assert!(said.contains("re-run with --out <path>"), "{case}: {said}");
        } else if case == "a missing seed" {
            assert!(said.contains("prikk key generate --out "), "{case}: {said}");
        } else {
            assert!(said.contains(&route()), "{case}: {said}");
            assert!(
                said.contains("--out <path> --role maintainer"),
                "{case}: {said}"
            );
        }
    }
}

/// **`key generate` without `--out`, on this platform:** Unix recommends `--out` and names mode 0600 (unchanged); Windows does neither, and says where the seed and its key-id
/// file go: the key directory, or elsewhere with `PRIKK_MAINTAINER_SEED_FILE` pointed at the seed, and a second maintainer key goes elsewhere so the current seed is not
/// overwritten.
#[test]
fn key_generate_without_out_says_what_this_platform_can_do() {
    let repo = support::unique_repo("s1f-generate");
    let made = run(&repo, &["key", "generate"]);
    support::ok(&made, "key generate");
    let said = text(&made);
    if cfg!(windows) {
        assert!(
            !said.contains("--out") && !said.contains(MODE_WORDS) && !said.contains("recommended"),
            "{said}"
        );
        assert!(
            said.contains("PRIKK_MAINTAINER_SEED_FILE")
                && said.contains("is not overwritten")
                && said.contains(".key-id"),
            "{said}"
        );
    } else {
        assert!(
            said.contains("recommended: re-run with --out <path>") && said.contains(MODE_WORDS),
            "{said}"
        );
    }
}

/// **The Windows route, typed as printed, on every platform:** `retire` of the last key refuses and names `key generate`; `key generate` (no `--out`) prints the seed, the id
/// and the public key; the two files are written by hand; `rotate` hands the place over; the new key seals; `verify` exits 0.
#[test]
fn the_windows_route_is_walked_from_the_last_key_refusal_to_a_verified_seal() {
    let repo = repo_with_f("s1f-walk-hand");
    support::ok(&seal_as_f(&repo, "one"), "F seals");
    let refused = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            support::MAINTAINER_KEY_ID,
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(text(&refused).contains(&route()), "{}", text(&refused));

    let keys = support::unique_repo("s1f-walk-hand-keys");
    let seed = keys.join("maintainer.seed");
    let key = support::new_key_by_hand(
        &|args| run(&keys, args),
        &seed,
        &keys.join("maintainer.seed.key-id"),
    );
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "rotate",
                "--from",
                support::MAINTAINER_KEY_ID,
                "--to",
                &key.id,
                "--public-key",
                &key.public,
            ],
        ),
        "rotate to the new key",
    );
    support::ok(&seal_as(&repo, &seed, "two"), "the new key seals");
    assert_eq!(support::verify(&repo).status.code(), Some(0));
    // F no longer seals.
    assert_ne!(seal_as_f(&repo, "three").status.code(), Some(0));
}

/// **The route of this platform, from the refusal of a rotation to the key's own public key:** the refusal names the route; the route makes a new key (on Unix `--out`, on
/// Windows by hand); `rotate` with it hands the place over; it seals; `verify` exits 0.
#[test]
fn the_route_of_this_platform_is_walked_from_the_rotation_refusal() {
    let repo = repo_with_f("s1f-walk-platform");
    let refused = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "rotate",
            "--from",
            support::MAINTAINER_KEY_ID,
            "--to",
            "second",
            "--public-key",
            &support::maintainer_public_key_hex(),
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(text(&refused).contains(&route()), "{}", text(&refused));
    let keys = support::unique_repo("s1f-walk-platform-keys");
    let seed = keys.join("maintainer.seed");
    let key = support::new_key_by_route(
        &|args| run(&keys, args),
        &seed,
        &keys.join("maintainer.seed.key-id"),
        Some("maintainer"),
    );
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "rotate",
                "--from",
                support::MAINTAINER_KEY_ID,
                "--to",
                &key.id,
                "--public-key",
                &key.public,
            ],
        ),
        "rotate to the new key",
    );
    support::ok(&seal_as(&repo, &seed, "one"), "the new key seals");
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}

/// **A second maintainer key beside the one in the key directory** (what `key generate`'s Windows words say): the new seed is saved elsewhere and
/// `PRIKK_MAINTAINER_SEED_FILE` points at it, and the seed in the key directory is exactly what it was.
#[test]
fn a_second_maintainer_key_saved_elsewhere_leaves_the_key_directory_seed_as_it_was() {
    let repo = support::unique_repo("s1f-second");
    support::ok(&run(&repo, &["setup"]), "setup makes the first keys");
    let key_dir = support::isolated_key_dir(&repo);
    let first_seed = key_dir.join("maintainer.seed");
    let before = std::fs::read(&first_seed).unwrap();

    let elsewhere = support::unique_repo("s1f-second-elsewhere");
    let seed = elsewhere.join("second.seed");
    let key = support::new_key_by_hand(
        &|args| run(&repo, args),
        &seed,
        &elsewhere.join("second.seed.key-id"),
    );
    assert_eq!(
        std::fs::read(&first_seed).unwrap(),
        before,
        "the seed in the key directory is untouched"
    );
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &key.id,
                "--public-key",
                &key.public,
            ],
        ),
        "adopt the second key",
    );
    std::fs::write(repo.join("two.txt"), "two\n").unwrap();
    support::ok(&run(&repo, &["commit", "-m", "two"]), "commit");
    let sealed = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &seed)
        .args(["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    support::ok(&sealed, "the second key seals");
    let status = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &seed)
        .args(["key", "status", "--role", "maintainer", "--format", "json"])
        .output()
        .unwrap();
    assert!(text(&status).contains(&key.id), "{}", text(&status));
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}
