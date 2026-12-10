//! 0.67.0 Series 1 F8 (the external architect's reply 082 §9.4): **the history refusal's first way out is one that works here.**
//!
//! - **F8.** On a repository with no trust chain (format 8), `prikk trust maintainer retire` refuses (it needs `prikk format upgrade`). The refusal over a
//!   removed key says so and gives the order that works: add the key back, `prikk format upgrade` (which refuses while `verify` does not pass), then
//!   `retire`. That sequence is then run, in that order, to the write it refused.
//!
//! **Red control** (the report): F8's words removed (the format-9 words on format 8).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
use std::process::Output;

use crate::support;

const K: &str = support::MAINTAINER_KEY_ID;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn ops_hex() -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[0x22; 32]).public_key_bytes())
}

/// A command run as the `ops` maintainer.
fn as_ops(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "ops")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x22; 32])),
        )
        .args(args)
        .output()
        .unwrap()
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn adopt_ops(repo: &Path) {
    support::ok(
        &run(
            repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ops",
                "--public-key",
                &ops_hex(),
            ],
        ),
        "adopt ops",
    );
}

#[test]
fn on_format_8_the_refusal_says_retire_needs_format_upgrade_and_its_sequence_reaches_the_write() {
    let repo = support::unique_repo("v067b-f8");
    support::init_at_format(&repo, 8);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    adopt_ops(&repo);
    support::ok(
        &run(&repo, &["trust", "maintainer", "remove", "--key-id", K]),
        "remove K",
    );
    let create = ["branch", "create", "heads/n", "--from", "heads/main"];
    let out = as_ops(&repo, &create);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "Ways out: this repository has no trust chain (its format is older than 9), and `prikk trust maintainer retire` records a \
             transition in one, so it needs `prikk format upgrade` first: if the key was removed by mistake, or its holder simply left, add it \
             back (`prikk trust maintainer add`), run `prikk format upgrade` (it refuses while `prikk verify` does not pass, so the key comes \
             back first), then `prikk trust maintainer retire` it"
        ),
        "{said}"
    );
    // What 0.66.0 named first refuses here, as the refusal now says.
    let retire = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            K,
            "--reason",
            "left",
        ],
    );
    assert_eq!(retire.status.code(), Some(1), "{}", text(&retire));
    // Before the key is back, the upgrade refuses too (verify does not pass): the refusal's order is the one that works.
    let upgrade = run(&repo, &["format", "upgrade"]);
    assert_eq!(upgrade.status.code(), Some(1), "{}", text(&upgrade));
    // The sequence the refusal names, in its order, to the write it refused.
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                K,
                "--public-key",
                &support::maintainer_public_key_hex(),
            ],
        ),
        "add K back",
    );
    support::ok(&run(&repo, &["format", "upgrade"]), "format upgrade");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                K,
                "--reason",
                "left",
            ],
        ),
        "retire K",
    );
    support::ok(&as_ops(&repo, &create), "the write it refused");
    support::ok(&run(&repo, &["verify"]), "verify");
    let _ = std::fs::remove_dir_all(&repo);
}
