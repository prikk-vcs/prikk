//! 0.67.0 Series 1 F8 and W (the external architect's reply 082 §9.4 and §10): **the history refusal's first way out is one that works here.**
//!
//! - **F8.** On a repository with no trust chain (format 8), `prikk trust maintainer retire` refuses (it needs `prikk format upgrade`). The refusal over a
//!   removed key says so and gives the order that works: add the key back, `prikk format upgrade` (which refuses while `verify` does not pass), then
//!   `retire`. That sequence is then run, in that order, to the write it refused.
//! - **W.** Over a key that signed past its retirement point, the way out that works in place (a new branch from the newest trusted block) comes before the
//!   finding, whose words end in the sound-copy sequence; the block it names is then built on. `branch reopen` and an adopting import's reason share the
//!   shape (`HistoryTrustFinding::sentence`).
//!
//! **Red controls** (the report): F8's words removed (the format-9 words on format 8); W's order reverted (the finding first).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
use std::process::Output;

use crate::support;
use crate::support::json::parse;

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

fn blocks(repo: &Path) -> Vec<String> {
    let log = run(repo, &["log", "--ref", "heads/main", "--format", "json"]);
    parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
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
             back (`prikk trust maintainer add --key-id <id> --public-key <hex>`; the key of dc67-test-maintainer was removed here as dc67-test-maintainer and no other id holds it, so `add --key-id dc67-test-maintainer` works), run `prikk format upgrade` (it refuses while `prikk verify` does not pass, so the key comes \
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

#[test]
fn past_a_retirement_point_the_way_out_in_place_comes_before_the_sound_copy_sequence() {
    let repo = support::unique_repo("v067b-w");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    adopt_ops(&repo);
    let log = blocks(&repo);
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                K,
                "--at",
                &format!("heads/main={}", log[1]),
            ],
        ),
        "retire K at the first block",
    );
    let out = as_ops(
        &repo,
        &["branch", "create", "heads/n", "--from", "heads/main"],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let way_in_place = format!(
        "). Ways out: a retirement is not undone, so no change of keys makes that work count: leave heads/main as it is and start a new branch \
         from {first}, the newest block of heads/main whose whole history this repository trusts: `prikk branch create heads/<new> --from {first}`; \
         `prikk branch close heads/main` (a closed branch still reads), then `prikk diff --from {first} --to heads/main` shows what came after it, and you commit on the new branch only what you trust. \
         The first finding, PRIKK-TRUST-SIGNED-AFTER-RETIREMENT: ",
        first = log[1]
    );
    assert!(said.contains(&way_in_place), "{said}");
    let at = |needle: &str| {
        said.find(needle)
            .unwrap_or_else(|| panic!("{needle}: {said}"))
    };
    // The finding comes after the way on, and names the way on in place (no sound-copy sequence, and no copy of the old tip).
    assert!(
        at(&way_in_place) < at("and the way on is in place: (1) here, under an adopted key"),
        "{said}"
    );
    assert!(
        !said.contains("sound-copy") && !said.contains("`prikk extract --ref"),
        "{said}"
    );
    // The block it names is built on, here.
    support::ok(
        &as_ops(&repo, &["branch", "create", "heads/n", "--from", &log[1]]),
        "the way out in place",
    );
    // `branch reopen` says it in the same shape.
    support::ok(
        &as_ops(&repo, &["branch", "close", "heads/main"]),
        "close heads/main",
    );
    let out = as_ops(&repo, &["branch", "reopen", "heads/main"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "cannot reopen heads/main: its history holds records this repository does not trust (3 finding(s)). Ways out: a retirement is \
             not undone, so no change of keys makes that work count: leave heads/main closed and start a new branch"
        ) && said.contains(". The first finding, PRIKK-TRUST-SIGNED-AFTER-RETIREMENT: ")
            && said.contains("shows what came after it, and you commit on the new branch only what you trust"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}
