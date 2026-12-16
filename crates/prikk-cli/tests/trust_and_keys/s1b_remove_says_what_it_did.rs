//! 0.69.0 Series 1b T2 (external 089 §3, 0.68.0 as released): **`trust maintainer remove` says what it did, from the derivation it acted on.** Its words came from three
//! reads of the trust set made before it took its lock (the plan, the key still adopted as another id, the key retired as another id). A retirement that landed between those
//! reads and the lock made the result line offer an `add` that was then refused (12 of 330 read points), and an id that signed nothing was told *everything it signed stops
//! verifying* when no other id held the key.
//!
//! The rule for every series (T3): **a test that checks a sentence also runs the command the sentence names, in the same state.** Each test below runs the `add` the line offers.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

use crate::support;

const F: &str = support::MAINTAINER_KEY_ID;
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

fn trust(repo: &Path, args: &[&str]) -> String {
    let mut all = vec!["trust", "maintainer"];
    all.extend_from_slice(args);
    let out = run(repo, &all);
    support::ok(&out, &args.join(" "));
    text(&out)
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn bytes_of(hex: &str) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap();
    }
    out
}

/// One block sealed by the suite's maintainer `F`, and a second key adopted beside it (so `F` is not the last key).
fn one_key_signed(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    trust(
        &repo,
        &["add", "--key-id", "second", "--public-key", &key_hex(0x22)],
    );
    repo
}

/// `F` and `Y` under one public key (what an earlier prikk's `add` allowed), `F` having sealed one block and a third key adopted.
fn pair(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    // In the root epoch, before anything is sealed (the chain is not started): what an earlier prikk's `add` did (`s1g`'s fixture).
    let layout = prikk_store::RepositoryLayout::open(&repo).unwrap();
    for (id, public) in [
        (F, support::maintainer_public_key_hex()),
        (Y, support::maintainer_public_key_hex()),
        ("g-other", key_hex(0x33)),
    ] {
        prikk_store::adopt_unchecked_for_test_support(&layout, id, bytes_of(&public)).unwrap();
    }
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    repo
}

/// The command a result line names between backticks, as an argument list after `prikk`.
fn named(line: &str) -> Vec<String> {
    let start = line
        .find("`prikk trust maintainer add")
        .expect("the line names an add")
        + 1;
    let end = line[start..].find('`').unwrap() + start;
    line[start..end]
        .split_whitespace()
        .skip(1)
        .map(str::to_string)
        .collect()
}

/// Run what the line names, with `<hex>` replaced by the key's own public key.
fn run_named(repo: &Path, line: &str, public: &str) -> Output {
    let args: Vec<String> = named(line)
        .into_iter()
        .map(|arg| {
            if arg == "<hex>" {
                public.to_string()
            } else {
                arg
            }
        })
        .collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run(repo, &refs)
}

/// With no race: an id that signed nothing and whose key is held by no other adopted id says what the plan finds, *nothing stops verifying*, and the `add` it names works.
#[test]
fn an_id_that_signed_nothing_says_nothing_stops_and_the_add_it_names_works() {
    let repo = one_key_signed("s1b-nothing");
    let plan = trust(&repo, &["remove", "--key-id", "second", "--plan-only"]);
    assert!(plan.contains("stops nothing verifying"), "{plan}");
    let done = trust(&repo, &["remove", "--key-id", "second"]);
    assert!(
        done.contains("nothing stops verifying: no object a local ref reaches depends on second")
            && done.contains("adds the id back")
            && !done.contains("everything it signed"),
        "{done}"
    );
    let added = run_named(&repo, &done, &key_hex(0x22));
    support::ok(&added, "the add the line names");
    support::ok(&support::verify(&repo), "verify after the add");
    let _ = std::fs::remove_dir_all(&repo);
}

/// An id that signed something says so, and the `add` it names restores it.
#[test]
fn an_id_that_signed_says_everything_it_signed_and_the_add_it_names_restores_it() {
    let repo = one_key_signed("s1b-signed");
    let done = trust(&repo, &["remove", "--key-id", F]);
    assert!(
        done.contains("everything it signed stops verifying (`prikk verify` lists it); `prikk trust maintainer add --key-id")
            && done.contains("restores it"),
        "{done}"
    );
    assert_eq!(support::verify(&repo).status.code(), Some(1));
    let added = run_named(&repo, &done, &support::maintainer_public_key_hex());
    support::ok(&added, "the add the line names");
    support::ok(&support::verify(&repo), "verify after the add");
    let _ = std::fs::remove_dir_all(&repo);
}

/// A pair, `Y` signed nothing: said, with the note that the key still seals as `F`. **Series 1c (C8, owner-ruled):** `Y` is *not added back* while `F` holds the key adopted, and the
/// sentence names the way it measured: `remove` of `F`, then the `add` of `Y`. **The test runs that way out** and ends with `Y` adopted and `verify` 0.
#[test]
fn the_other_id_of_a_pair_that_signed_nothing_says_so_and_the_way_it_names_works() {
    let repo = pair("s1b-pair");
    let done = trust(&repo, &["remove", "--key-id", Y]);
    assert!(
        done.contains("nothing stops verifying: no object a local ref reaches depends on f-second")
            && done.contains(&format!(
                "{Y} is not added back while its key is adopted as {F}"
            ))
            && !done.contains("adds the id back")
            && done.contains(&format!("the key of {Y} is also adopted as {F}")),
        "{done}"
    );
    run_the_way_out(&repo, &done);
    let _ = std::fs::remove_dir_all(&repo);
}

/// What the sentence names, run in order: the `remove` of the holder, then the `add` of the id with its own public key.
fn run_the_way_out(repo: &Path, line: &str) {
    // Before it, the plain add is refused (the sentence is true).
    let refused = run_named(repo, line, &support::maintainer_public_key_hex());
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let start = line
        .find(&format!("`prikk trust maintainer remove --key-id {F}`"))
        .expect("the line names the remove of the holder");
    let end = line[start + 1..].find('`').unwrap() + start + 1;
    let remove: Vec<&str> = line[start + 1..end].split_whitespace().skip(1).collect();
    support::ok(&run(repo, &remove), "the remove the line names");
    support::ok(
        &run_named(repo, line, &support::maintainer_public_key_hex()),
        "the add the line names",
    );
    // `Y` is adopted in `F`'s place (what `F` signed stops verifying, as the sentence says).
    let check = run(repo, &["trust", "maintainer", "check", "--key-id", Y]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check));
}

/// The window itself: `remove` is held right after its one derivation of the trust set, and `retire` of the other id of the pair is run beside it. The derivation is under the
/// removal's lock, so the retirement **cannot land inside the window** (it is refused for the lock) and the line the removal prints is true afterwards: the `add` it offers works.
/// On 0.68.0 the first derivation was before the lock, the retirement landed, and the line offered an `add` that was then refused.
#[test]
fn a_retirement_cannot_land_between_what_remove_read_and_what_it_says() {
    let repo = pair("s1b-race");
    let go = std::env::temp_dir().join(format!("s1b-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let child: Child = support::prikk(&repo)
        .env("PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED", &go)
        .args(["trust", "maintainer", "remove", "--key-id", Y])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "remove never reached its pause"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let beside = support::prikk(&repo)
        .env("PRIKK_LOCK_WAIT_SECONDS", "0")
        .args(["trust", "maintainer", "retire", "--key-id", F])
        .output()
        .unwrap();
    std::fs::write(&go, b"go").unwrap();
    let removed = child.wait_with_output().unwrap();
    let _ = std::fs::remove_file(&go);
    let _ = std::fs::remove_file(&waiting);
    assert_ne!(
        beside.status.code(),
        Some(0),
        "the retirement landed inside the removal's window: {}",
        text(&beside)
    );
    support::ok(&removed, "the removal beside the retirement");
    let line = text(&removed);
    assert!(
        line.contains(&format!(
            "{Y} is not added back while its key is adopted as {F}"
        )),
        "{line}"
    );
    run_the_way_out(&repo, &line);
    let _ = std::fs::remove_dir_all(&repo);
}
