//! The two no-seed refusals `docs/src/guide/tutorial.md` quotes, held on **every** platform (0.67.0 Series 2, fix 1, R2).
//!
//! `beginners_tutorial.rs` walks the page with the keys `prikk key generate --out` makes, so it is Unix only: on Windows
//! `key generate --out` refuses. Before that walk replaced the old test, the old test reached both refusals on Windows too, and
//! no other test asserts either sentence. This one reaches them as the old test did, without generating a key: a seed file
//! named through `PRIKK_AUTHOR_SEED_FILE` or `PRIKK_MAINTAINER_SEED_FILE` that does not exist gives the no-seed sentence,
//! naming that path.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::support;
use std::process::Output;

const AUTHOR_SEED_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn refused_with(output: &Output, what: &str, sentence: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "{what} unexpectedly succeeded\nstdout: {}\nstderr: {stderr}",
        String::from_utf8_lossy(&output.stdout),
    );
    assert!(
        stderr.contains(sentence),
        "{what}: the tutorial quotes this refusal\nexpected to contain: {sentence}\nstderr: {stderr}"
    );
}

#[test]
fn the_two_no_seed_refusals_the_tutorial_quotes_hold_on_every_platform() {
    let repo = support::unique_repo("beginners-tutorial-refusals");
    support::init(&repo);
    std::fs::write(repo.join("readme.txt"), b"hello prikk\n").unwrap();

    // A path inside the repository's own directory that nothing creates.
    let missing = repo.join("no-such-seed");
    let shown = missing.display().to_string();
    let key_id_shown = format!("{shown}.key-id");

    // The first refusal: `commit` with no AUTHOR seed.
    let out = support::prikk(&repo)
        .env("PRIKK_AUTHOR_SEED_FILE", &missing)
        .args(["commit", "-m", "genesis"])
        .output()
        .unwrap();
    refused_with(
        &out,
        "commit with no author seed",
        &format!(
            "error: author signing is required: no seed at {shown}. Create one with {}, run \
             `prikk setup` in a new project directory, or set PRIKK_AUTHOR_SEED_FILE to an existing seed file",
            prikk_store::new_key_command_at(&shown, &key_id_shown)
        ),
    );

    // An AUTHOR seed, so there is something to seal.
    let out = support::prikk(&repo)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(AUTHOR_SEED_HEX),
        )
        .args(["commit", "-m", "genesis"])
        .output()
        .unwrap();
    support::ok(&out, "commit with an author seed");

    // The second refusal: `seal` with no MAINTAINER seed.
    let out = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &missing)
        .args(["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    refused_with(
        &out,
        "seal with no maintainer seed",
        &format!(
            "error: maintainer signing is required: no seed at {shown}. Create one with {}, \
             run `prikk setup` in a new project directory, or set PRIKK_MAINTAINER_SEED_FILE to an existing seed file",
            prikk_store::new_key_command_at(&shown, &key_id_shown)
        ),
    );
}
