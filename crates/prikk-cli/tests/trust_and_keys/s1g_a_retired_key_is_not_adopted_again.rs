//! 0.68.0 release prep, candidate fix 1 (087 §2.2, C7): **a retired key is not adopted again, with no exception.** A repository that holds one public key under two ids
//! (made by 0.67.0 or earlier) can have that key retired as one id and removed as the other. The removed id holds the key itself, so re-adding it was no second binding
//! and was accepted: the retired key then sealed again. Every path that adopts is walked here: `add`, `rotate --to` the removed id, and each as a statement applied; then
//! the rotation that retires a key and hands it to the removed id in the same record. What stays allowed is walked too. And `remove` no longer offers the `add`.
//!
//! The pair is made by the test-support adopter (`adopt_unchecked_for_test_support`: what an earlier prikk's `add` did), in the root epoch; the published 0.67.0 makes the
//! same pair in the release smoke.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

const ID: &str = "maintainer-key-bound-to-another-id";
/// The second id of the pair. The first is the suite's fixed maintainer id (`F`).
const Y: &str = "f-second";
const F: &str = support::MAINTAINER_KEY_ID;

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

fn trust(repo: &Path, args: &[&str]) -> Output {
    let mut all = vec!["trust", "maintainer"];
    all.extend_from_slice(args);
    run(repo, &all)
}

fn ok(repo: &Path, args: &[&str]) -> String {
    let out = trust(repo, args);
    support::ok(&out, &args.join(" "));
    text(&out)
}

fn bytes_of(hex: &str) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap();
    }
    out
}

fn f_public() -> String {
    support::maintainer_public_key_hex()
}

/// A key made by the new-key route of this platform: its seed file, id and public key.
struct Generated {
    seed: PathBuf,
    id: String,
    public: String,
}

fn generate(tag: &str) -> Generated {
    let dir = support::unique_repo(tag);
    let seed = dir.join("maintainer.seed");
    let key_id_file = dir.join("maintainer.seed.key-id");
    let key = support::new_key_by_route(
        &|args| run(&dir, args),
        &seed,
        &key_id_file,
        Some("maintainer"),
    );
    Generated {
        id: key.id,
        public: key.public,
        seed: key.seed,
    }
}

/// `F` and `Y` under one public key, and `G`, a third key that stays adopted and signs the statements.
fn pair_repo(tag: &str) -> (PathBuf, Generated) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    let layout = prikk_store::RepositoryLayout::open(&repo).unwrap();
    let g = generate(&format!("{tag}-g"));
    for (id, public) in [
        (F, f_public()),
        (Y, f_public()),
        ("g-other", g.public.clone()),
    ] {
        prikk_store::adopt_unchecked_for_test_support(&layout, id, bytes_of(&public)).unwrap();
    }
    let g = Generated {
        id: "g-other".to_string(),
        ..g
    };
    (repo, g)
}

/// Seal one new file as the pair's key, signing under `key_id`.
fn seal_as(repo: &Path, key_id: &str, what: &str) -> Output {
    std::fs::write(repo.join(format!("{what}.txt")), format!("{what}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", what),
        &format!("commit {what}"),
    );
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", key_id)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap()
}

/// A statement signed by `signer`, for `action` (the words after `trust statement`).
fn statement(repo: &Path, signer: &Generated, action: &[&str], name: &str) -> PathBuf {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    support::ok(&listed, "list");
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let target = doc.get("for_a_statement");
    let (tip, block) = (
        target.get("trust_tip").as_str().to_string(),
        target.get("in_history").as_str().to_string(),
    );
    let dir = support::unique_repo(&format!("s1g-maker-{name}"));
    let file = dir.join(format!("{name}.statement"));
    let mut args = vec!["trust", "statement"];
    args.extend_from_slice(action);
    args.extend_from_slice(&[
        "--trust-tip",
        &tip,
        "--in-history",
        &block,
        "--out",
        file.to_str().unwrap(),
    ]);
    let made = support::prikk(&dir)
        .env("PRIKK_MAINTAINER_KEY_ID", &signer.id)
        .env("PRIKK_MAINTAINER_SEED_FILE", &signer.seed)
        .args(&args)
        .output()
        .unwrap();
    support::ok(&made, &format!("trust statement ({name})"));
    file
}

/// The point a rotation statement fixes, as `retire --plan-only` prints it: the `--at …` words.
fn point_of(repo: &Path, key_id: &str) -> Vec<String> {
    let plan = ok(repo, &["retire", "--key-id", key_id, "--plan-only"]);
    plan.lines()
        .find_map(|line| line.strip_prefix("for a statement: "))
        .unwrap_or_else(|| panic!("no point in {plan}"))
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// The refusal document of a `--format json` refusal.
fn refusal(output: &Output) -> (String, String) {
    assert_eq!(output.status.code(), Some(1), "{}", text(output));
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1");
    (
        doc.get("refusal").as_str().to_string(),
        doc.get("message").as_str().to_string(),
    )
}

/// Stop the pair's key: `F` retired and `Y` removed, in either order.
fn stop_the_key(repo: &Path, retire_first: bool) {
    let retire = ["retire", "--key-id", F];
    let remove = ["remove", "--key-id", Y];
    let (one, two) = if retire_first {
        (retire, remove)
    } else {
        (remove, retire)
    };
    ok(repo, &one);
    ok(repo, &two);
}

/// A `refusal-v1` with the retired sentence, naming `F`.
fn assert_refused_as_retired(refused: &Output, asked: &str) {
    let (id, message) = refusal(refused);
    assert_eq!(id, ID, "{message}");
    assert!(
        message.contains(asked)
            && message.contains(&format!("this public key was retired as {F} by transition"))
            && message.contains("a retired key is not adopted again, under any id"),
        "{message}"
    );
}

/// **C7, by the verb and by a statement, in both orders:** `add` and `rotate --to` of the removed id are refused, nothing is written, the key does not seal and `verify` is clean.
#[test]
fn a_retired_key_is_not_adopted_again_by_the_removed_id_that_holds_it() {
    for retire_first in [true, false] {
        let (repo, g) = pair_repo(&format!("s1g-c7-{retire_first}"));
        support::ok(&seal_as(&repo, F, "one"), "F seals");
        stop_the_key(&repo, retire_first);
        let public = f_public();
        let before = support::store_bytes(&repo);

        let out = trust(
            &repo,
            &[
                "add",
                "--key-id",
                Y,
                "--public-key",
                &public,
                "--format",
                "json",
            ],
        );
        assert_refused_as_retired(&out, &format!("cannot adopt {Y}:"));
        assert_eq!(support::store_bytes(&repo), before, "add wrote");

        let out = trust(
            &repo,
            &[
                "rotate",
                "--from",
                &g.id,
                "--to",
                Y,
                "--public-key",
                &public,
            ],
        );
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(
            said.contains(&format!("cannot rotate g-other to {Y}:"))
                && said.contains(&format!("retired as {F} by transition")),
            "{said}"
        );
        assert_eq!(support::store_bytes(&repo), before, "rotate wrote");

        let adds = statement(
            &repo,
            &g,
            &["add", "--key-id", Y, "--public-key", &public],
            "add",
        );
        let out = run(
            &repo,
            &["trust", "apply", adds.to_str().unwrap(), "--format", "json"],
        );
        assert_refused_as_retired(&out, &format!("cannot adopt {Y}:"));
        assert!(
            text(&out).contains("a new statement is needed"),
            "{}",
            text(&out)
        );
        assert_eq!(support::store_bytes(&repo), before, "apply of add wrote");

        // `G` hands its own place over to `Y`, signed by `G`.
        let point = point_of(&repo, &g.id);
        let mut action = vec![
            "rotate",
            "--from",
            &g.id,
            "--to",
            Y,
            "--public-key",
            &public,
        ];
        action.extend(point.iter().map(String::as_str));
        let rotates = statement(&repo, &g, &action, "rotate");
        let out = run(
            &repo,
            &[
                "trust",
                "apply",
                rotates.to_str().unwrap(),
                "--format",
                "json",
            ],
        );
        assert_refused_as_retired(&out, &format!("cannot rotate g-other to {Y}:"));
        assert_eq!(support::store_bytes(&repo), before, "apply of rotate wrote");

        let sealed = seal_as(&repo, Y, "two");
        assert_eq!(sealed.status.code(), Some(1), "{}", text(&sealed));
        assert_eq!(support::verify(&repo).status.code(), Some(0));
    }
}

/// **C8 (0.69.0 Series 1c, owner-ruled), by the verb and by a statement:** `Y` was removed and `F` holds the key adopted, so `add` and `rotate --to` of `Y`, and `trust apply` of a
/// statement of either, are refused with the measured sentence (`refusal-v1` id `maintainer-key-bound-to-another-id` for `add --format json`), writing nothing. **The way the
/// sentence names works**: `remove` of `F`, then `add` of `Y`.
#[test]
fn a_removed_id_is_not_added_back_while_another_id_holds_its_key_adopted() {
    let (repo, g) = pair_repo("s1g-c8");
    support::ok(
        &seal_as(&repo, F, "one"),
        "F seals (a statement names a block)",
    );
    ok(&repo, &["remove", "--key-id", Y]);
    let public = f_public();
    let before = support::store_bytes(&repo);
    let held = format!(
        "this public key is adopted as {F}, and {Y} was removed earlier with this same key"
    );
    let way = format!("`prikk trust maintainer remove --key-id {F}`");

    let out = trust(
        &repo,
        &[
            "add",
            "--key-id",
            Y,
            "--public-key",
            &public,
            "--format",
            "json",
        ],
    );
    let (id, message) = refusal(&out);
    assert_eq!(id, ID, "{message}");
    assert!(
        message.contains(&held) && message.contains(&way),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "add wrote");

    let adds = statement(
        &repo,
        &g,
        &["add", "--key-id", Y, "--public-key", &public],
        "c8-add",
    );
    let out = run(
        &repo,
        &["trust", "apply", adds.to_str().unwrap(), "--format", "json"],
    );
    let (id, message) = refusal(&out);
    assert_eq!(id, ID, "{message}");
    assert!(
        message.contains(&held) && message.contains("a new statement is needed"),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "apply of add wrote");

    let point = point_of(&repo, &g.id);
    let mut action = vec![
        "rotate",
        "--from",
        &g.id,
        "--to",
        Y,
        "--public-key",
        &public,
    ];
    action.extend(point.iter().map(String::as_str));
    let rotates = statement(&repo, &g, &action, "c8-rotate");
    let out = run(
        &repo,
        &[
            "trust",
            "apply",
            rotates.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let (id, message) = refusal(&out);
    assert_eq!(id, ID, "{message}");
    assert!(message.contains(&held), "{message}");
    assert_eq!(support::store_bytes(&repo), before, "apply of rotate wrote");

    // The way the sentence names: the holder is removed, then the id is added.
    ok(&repo, &["remove", "--key-id", F]);
    ok(&repo, &["add", "--key-id", Y, "--public-key", &public]);
    // `Y` is adopted in `F`'s place; what `F` signed before it was removed stops verifying, as the sentence says (and `Y`'s seal refuses over it, as any seal does).
    let checked = trust(&repo, &["check", "--key-id", Y]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked));
    assert_eq!(support::verify(&repo).status.code(), Some(1));
}

/// **A rotation retires the key it rotates from**, so it cannot hand that key to the removed id that holds it either: refused, by the verb and by a statement.
#[test]
fn a_rotation_does_not_hand_its_own_key_to_the_removed_id_that_holds_it() {
    let (repo, g) = pair_repo("s1g-self");
    support::ok(&seal_as(&repo, F, "one"), "F seals");
    ok(&repo, &["remove", "--key-id", Y]);
    let public = f_public();
    let before = support::store_bytes(&repo);

    let out = trust(
        &repo,
        &["rotate", "--from", F, "--to", Y, "--public-key", &public],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!("with {F}'s own public key")),
        "{said}"
    );
    assert_eq!(support::store_bytes(&repo), before, "rotate wrote");

    let point = point_of(&repo, F);
    let mut action = vec!["rotate", "--from", F, "--to", Y, "--public-key", &public];
    action.extend(point.iter().map(String::as_str));
    let rotates = statement(&repo, &g, &action, "self");
    let out = run(
        &repo,
        &[
            "trust",
            "apply",
            rotates.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let (id, message) = refusal(&out);
    assert_eq!(id, ID, "{message}");
    assert!(
        message.contains(&format!("with {F}'s own public key")),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "apply wrote");
}

/// **What stays allowed** (unchanged): the removed id of a pair is added back while the other is adopted, or is only removed; it is rotated to from a third key while the
/// other is adopted; and an `add` of an id that is adopted already writes nothing, retired pair or not.
#[test]
fn what_adopts_no_retired_key_stays_allowed() {
    let public = f_public();
    // Both ids removed: the removed id is added back (no id holds the key adopted).
    {
        let (repo, _g) = pair_repo("s1g-back-true");
        ok(&repo, &["remove", "--key-id", Y]);
        ok(&repo, &["remove", "--key-id", F]);
        ok(&repo, &["add", "--key-id", Y, "--public-key", &public]);
        support::ok(&seal_as(&repo, Y, "one"), "Y seals");
        assert_eq!(support::verify(&repo).status.code(), Some(0));
    }
    // 0.69.0 Series 1c (C8, owner-ruled): **the other id still holds the key adopted, so the removed id is not added back** by `add`, or by `rotate --to` from a third key;
    // the refusal names the way (remove the holder, then add), and the way works.
    for via_rotate in [false, true] {
        let (repo, g) = pair_repo(&format!("s1g-back-{via_rotate}"));
        ok(&repo, &["remove", "--key-id", Y]);
        let before = support::store_bytes(&repo);
        let out = if via_rotate {
            trust(
                &repo,
                &[
                    "rotate",
                    "--from",
                    &g.id,
                    "--to",
                    Y,
                    "--public-key",
                    &public,
                ],
            )
        } else {
            trust(&repo, &["add", "--key-id", Y, "--public-key", &public])
        };
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(
            said.contains(&format!(
                "this public key is adopted as {F}, and {Y} was removed earlier with this same key"
            )) && said.contains(&format!("`prikk trust maintainer remove --key-id {F}`")),
            "{said}"
        );
        assert_eq!(support::store_bytes(&repo), before, "nothing was written");
        // The way it names.
        ok(&repo, &["remove", "--key-id", F]);
        ok(&repo, &["add", "--key-id", Y, "--public-key", &public]);
        support::ok(&seal_as(&repo, Y, "one"), "Y seals");
        assert_eq!(support::verify(&repo).status.code(), Some(0));
    }

    let (repo, _g) = pair_repo("s1g-adopted");
    ok(&repo, &["retire", "--key-id", F]);
    let before = support::store_bytes(&repo);
    let said = ok(&repo, &["add", "--key-id", Y, "--public-key", &public]);
    assert!(said.contains("already trusted"), "{said}");
    assert_eq!(support::store_bytes(&repo), before, "nothing written");
}

/// **`remove` does not offer the `add` that would be refused**: not its plan, not its result line, not the sentence after it, not the refusal of another key under the removed
/// id. The ways out `verify` and `seal` print name no id, so they say nothing of the exception: the `add` they lead to refuses and names it. With the key retired nowhere, the offers stay.
#[test]
fn remove_does_not_offer_to_add_back_a_retired_key() {
    let public = f_public();
    let retired_line = format!("its key was retired as {F}");

    // Y signed, so something stops; F retired first.
    let (repo, g) = pair_repo("s1g-words");
    support::ok(&seal_as(&repo, Y, "one"), "Y seals");
    ok(&repo, &["retire", "--key-id", F]);
    let plan = ok(&repo, &["remove", "--key-id", Y, "--plan-only"]);
    assert!(
        plan.contains(&format!("{Y} would not be added back: {retired_line}")),
        "{plan}"
    );
    let done = ok(&repo, &["remove", "--key-id", Y]);
    assert!(
        done.contains(&format!("and it is not added back: {retired_line}"))
            && done.contains("writers will now refuse to build on: heads/main")
            && !done.contains("trust maintainer add")
            && !done.contains("add it back"),
        "{done}"
    );
    let other = text(&trust(
        &repo,
        &["add", "--key-id", Y, "--public-key", &g.public],
    ));
    assert!(
        other.contains(&format!(
            "{Y} is not added back with its original public key either: that key was retired as {F}"
        )) && !other.contains("still works"),
        "{other}"
    );
    let verify = text(&support::verify(&repo));
    assert!(
        !verify.contains("retired under another id") && !verify.contains("not added back"),
        "{verify}"
    );
    let built = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", &g.id)
        .env("PRIKK_MAINTAINER_SEED_FILE", &g.seed)
        .args(["branch", "create", "--from", "heads/main", "heads/x"])
        .output()
        .unwrap();
    let built = text(&built);
    assert!(
        !built.contains("retired under another id") && !built.contains("not added back"),
        "{built}"
    );

    // Nothing stops: the same words. And the key adopted as a third id too: said, and the note about that id stays.
    for third in [false, true] {
        let (repo, _g) = pair_repo(&format!("s1g-words-{third}"));
        if third {
            let layout = prikk_store::RepositoryLayout::open(&repo).unwrap();
            prikk_store::adopt_unchecked_for_test_support(&layout, "f-third", bytes_of(&public))
                .unwrap();
        }
        ok(&repo, &["retire", "--key-id", F]);
        let done = ok(&repo, &["remove", "--key-id", Y]);
        assert!(
            done.contains(&format!("not added back: {retired_line}"))
                && !done.contains("trust maintainer add")
                && done.contains("is also adopted as f-third") == third,
            "{done}"
        );
    }

    // Retired nowhere: the offer stays.
    let (repo, _g) = pair_repo("s1g-words-offer");
    support::ok(&seal_as(&repo, Y, "one"), "Y seals");
    ok(&repo, &["remove", "--key-id", F]);
    let done = ok(&repo, &["remove", "--key-id", Y]);
    assert!(
        done.contains(&format!("`prikk trust maintainer add --key-id {Y} --public-key <hex>` with its original public key restores it"))
            && done.contains("add it back and `prikk trust maintainer retire` it"),
        "{done}"
    );
}
