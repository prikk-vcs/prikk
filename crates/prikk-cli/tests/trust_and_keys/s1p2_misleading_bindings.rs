//! 0.61.0 Series 1 part 2: `trust maintainer add` refuses the two cases that mislead, and only those.
//!
//! * **A key id in the derived shape** (`ed25519-` and 16 lowercase hex digits) **that is not the key's own prefix** is refused, with the id to type. **Every other
//!   label stays accepted** (`legacy-maintainer`, `author`, `maintainer`, and any name that is not of that shape). **Red control**
//!   (`.git-exclude/logs/0.61.0-series-1/red-control-part2-shape-check-off.log`): the shape check off.
//! * **A public key that cannot verify anything** (not a point, or a small-order key) is refused. **Red control** (`…part2-key-check-off.log`): the key check off.
//! * Each refusal has an id of its own in `refusal-v1`, writes nothing, and the two existing key-id conflict ids keep their spelling.
//! * **`setup` goes through the same check**, before anything is created.
//! * **Reading is unchanged:** a repository that already binds such a pair keeps verifying exactly as before, and `trust maintainer list` marks the binding (text, and
//!   `keys[].defect` in `trust-list-v1`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use crate::support::json::parse;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn public_hex(seed: &[u8; 32]) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(seed).public_key_bytes())
}

fn derived_id(seed: &[u8; 32]) -> String {
    prikk_crypto::derived_key_id(&prikk_crypto::Ed25519KeyPair::from_seed(seed).public_key_bytes())
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn add(repo: &Path, key_id: &str, public_key: &str, json: bool) -> Output {
    let mut args = vec![
        "trust",
        "maintainer",
        "add",
        "--key-id",
        key_id,
        "--public-key",
        public_key,
    ];
    if json {
        args.extend(["--format", "json"]);
    }
    run(repo, &args)
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn list(repo: &Path) -> String {
    let out = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    support::ok(&out, "trust maintainer list");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn repo(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    repo
}

#[test]
fn a_derived_shaped_id_that_is_not_the_keys_own_is_refused_with_the_id_to_type() {
    let repo = repo("s1p2-shape");
    let seed = [7_u8; 32];
    let own = derived_id(&seed);
    let wrong = "ed25519-0000000000000000";
    assert_ne!(own, wrong);
    let before = list(&repo);
    let out = add(&repo, wrong, &public_hex(&seed), false);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let message = text(&out);
    assert!(message.contains(&own), "names the id to type: {message}");
    assert!(message.contains("prikk key public"), "{message}");
    assert!(message.contains(wrong), "{message}");
    // Under --format json: a refusal-v1 with an id of its own, and nothing written.
    let json = add(&repo, wrong, &public_hex(&seed), true);
    assert_eq!(json.status.code(), Some(1));
    let doc = parse(&String::from_utf8_lossy(&json.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1");
    assert_eq!(
        doc.get("refusal").as_str(),
        "maintainer-key-id-not-the-keys"
    );
    assert_eq!(list(&repo), before, "a refusal writes nothing");
}

#[test]
fn the_keys_own_id_and_every_other_label_are_accepted() {
    let repo = repo("s1p2-labels");
    let seeds: Vec<[u8; 32]> = (10_u8..20).map(|n| [n; 32]).collect();
    let own = derived_id(&seeds[0]);
    let labels = [
        own.as_str(),
        "legacy-maintainer-2",
        "author",
        "maintainer",
        "bob",
        "ed25519-short",
        "ed25519-0123456789abcdef0",
        "ed25519-0123456789ABCDEF",
        "ed25519-0123456789abcdeg",
    ];
    for (index, label) in labels.iter().enumerate() {
        let out = add(&repo, label, &public_hex(&seeds[index]), false);
        support::ok(&out, &format!("adopt under {label:?}"));
    }
    let listed = list(&repo);
    for label in labels {
        assert!(
            listed.contains(&format!("\"key_id\": \"{label}\"")),
            "{label}"
        );
    }
}

#[test]
fn a_public_key_that_cannot_verify_anything_is_refused() {
    let repo = repo("s1p2-key");
    let before = list(&repo);
    let identity = format!("01{}", "00".repeat(31));
    // One y with no point on the curve, found by asking the library.
    let not_a_point = (2_u8..=250)
        .map(|y| {
            let mut bytes = [0_u8; 32];
            bytes[0] = y;
            bytes
        })
        .find(|bytes| {
            prikk_crypto::public_key_defect(bytes) == Some(prikk_crypto::PublicKeyDefect::NotAPoint)
        })
        .expect("some y has no point");
    for key in ["00".repeat(32), identity, support::hex(&not_a_point)] {
        let out = add(&repo, "some-label", &key, false);
        assert_eq!(out.status.code(), Some(1), "{key}: {}", text(&out));
        let message = text(&out);
        assert!(message.contains("cannot verify any signature"), "{message}");
        assert!(message.contains("prikk key public"), "{message}");
        let json = add(&repo, "some-label", &key, true);
        let doc = parse(&String::from_utf8_lossy(&json.stdout));
        assert_eq!(
            doc.get("refusal").as_str(),
            "maintainer-public-key-unusable",
            "{key}"
        );
    }
    assert_eq!(list(&repo), before, "a refusal writes nothing");
}

/// The two existing key-id conflict ids keep their spelling (stikk reads them): a re-add under a bound id with a different key is still
/// `maintainer-key-id-adopted-with-different-key`, not one of the new ids.
#[test]
fn the_existing_conflict_ids_are_unchanged() {
    let repo = repo("s1p2-conflict");
    assert!(
        add(&repo, "bob", &public_hex(&[31; 32]), false)
            .status
            .success()
    );
    let json = add(&repo, "bob", &public_hex(&[32; 32]), true);
    let doc = parse(&String::from_utf8_lossy(&json.stdout));
    assert_eq!(
        doc.get("refusal").as_str(),
        "maintainer-key-id-adopted-with-different-key"
    );
}

fn isolated(home: &Path, dir: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_prikk"));
    command
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", home)
        .env("HOME", home)
        .env("APPDATA", home);
    for var in [
        "PRIKK_AUTHOR_SEED",
        "PRIKK_MAINTAINER_SEED",
        "PRIKK_AUTHOR_SEED_FILE",
        "PRIKK_MAINTAINER_SEED_FILE",
        "PRIKK_AUTHOR_KEY_ID",
        "PRIKK_MAINTAINER_KEY_ID",
    ] {
        command.env_remove(var);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    command.args(args).output().unwrap()
}

fn tree_listing(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                out.push(path.strip_prefix(root).unwrap().display().to_string());
                if path.is_dir() {
                    walk(&path, root, out);
                }
            }
        }
    }
    walk(root, root, &mut out);
    out.sort();
    out
}

/// `setup` with `PRIKK_MAINTAINER_KEY_ID` a fingerprint-shaped id that is not the key's own: refused before anything is created (no repository, no seed, no key
/// directory); and, over a key it reuses, compared with that key's own derived id.
#[test]
fn setup_refuses_a_fingerprint_shaped_id_that_is_not_the_keys_own_before_writing_anything() {
    let home = support::unique_repo("s1p2-setup-home");
    let work = support::unique_repo("s1p2-setup-work");
    let target = work.join("new-repo");
    let before_home = tree_listing(&home);
    let out = isolated(
        &home,
        &work,
        &[("PRIKK_MAINTAINER_KEY_ID", "ed25519-0000000000000000")],
        &["setup", target.to_str().unwrap()],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        text(&out).contains("is not this key's own id"),
        "{}",
        text(&out)
    );
    assert!(!target.exists(), "no repository was created");
    assert_eq!(tree_listing(&home), before_home, "no key was written");
    // A label is accepted, and so is no variable at all.
    let ok = isolated(
        &home,
        &work,
        &[("PRIKK_MAINTAINER_KEY_ID", "legacy-maintainer")],
        &["setup", work.join("labelled").to_str().unwrap()],
    );
    support::ok(&ok, "setup under a label");
    // Reusing the key it just made: the key's own derived id is accepted; another derived-shaped id is refused, again before writing.
    let derived = {
        let out = isolated(
            &home,
            &work,
            &[],
            &["key", "public", "--role", "maintainer"],
        );
        support::ok(&out, "key public");
        let public = text(&out)
            .lines()
            .find_map(|l| l.strip_prefix("public key: ").map(str::to_string))
            .unwrap();
        let bytes: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&public[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        prikk_crypto::derived_key_id(&bytes.try_into().unwrap())
    };
    let own = isolated(
        &home,
        &work,
        &[("PRIKK_MAINTAINER_KEY_ID", derived.as_str())],
        &["setup", work.join("own-id").to_str().unwrap()],
    );
    // Whatever else `setup` says, the id is not what refuses it.
    assert!(
        !text(&own).contains("is not this key's own id"),
        "{}",
        text(&own)
    );
    let wrong = isolated(
        &home,
        &work,
        &[("PRIKK_MAINTAINER_KEY_ID", "ed25519-ffffffffffffffff")],
        &["setup", work.join("wrong-id").to_str().unwrap()],
    );
    assert_eq!(wrong.status.code(), Some(1), "{}", text(&wrong));
    assert!(text(&wrong).contains(&derived), "{}", text(&wrong));
    assert!(!work.join("wrong-id").exists());
}

/// **Reading is unchanged:** a repository that already binds a fingerprint-shaped id that is not its key's own, and one that binds a key that verifies nothing (adopted by
/// a 0.60.0 `trust maintainer add`, made here by the fixture that skips the check), keeps verifying a block signed under the first exactly as before, and
/// `trust maintainer list` marks both, in text and in `trust-list-v1`'s `keys[].defect`, in words that do not call the repository damaged.
#[test]
fn an_existing_binding_keeps_verifying_and_is_marked() {
    let repo = repo("s1p2-legacy");
    let layout = prikk_store::RepositoryLayout::open(&repo).unwrap();
    let seed = [41_u8; 32];
    let public = prikk_crypto::Ed25519KeyPair::from_seed(&seed).public_key_bytes();
    let misleading = "ed25519-0000000000000000";
    prikk_store::adopt_unchecked_for_test_support(&layout, misleading, public).unwrap();
    prikk_store::adopt_unchecked_for_test_support(&layout, "zero-key", [0_u8; 32]).unwrap();

    // A block sealed under the misleading binding verifies.
    std::fs::write(repo.join("legacy.txt"), b"signed under a chosen id\n").unwrap();
    support::ok(&support::commit(&repo, "heads/main", "legacy"), "commit");
    let seed_file = support::seed_file(&support::hex(&seed));
    let sealed = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &seed_file)
        .env("PRIKK_MAINTAINER_KEY_ID", misleading)
        .args(["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    support::ok(&sealed, "seal under the chosen id");
    let verified = run(&repo, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));

    // The marks.
    support::ok(
        &add(&repo, "plain-label", &public_hex(&[42; 32]), false),
        "a label",
    );
    let doc = parse(&list(&repo));
    let keys = doc.get("keys").as_array();
    let by_id = |id: &str| {
        keys.iter()
            .find(|k| k.get("key_id").as_str() == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert_eq!(
        by_id(misleading).get("defect").as_str(),
        "id-looks-derived-but-is-not-the-keys"
    );
    assert_eq!(
        by_id("zero-key").get("defect").as_str(),
        "public-key-cannot-verify"
    );
    assert!(
        by_id("plain-label").get("defect").is_null(),
        "a label is not marked"
    );
    assert!(
        by_id(misleading)
            .get("defect_message")
            .as_str()
            .contains(&derived_id(&seed))
    );
    let words = text(&run(&repo, &["trust", "maintainer", "list"]));
    assert!(
        words.contains("note: ed25519-0000000000000000 has the shape of a fingerprint"),
        "{words}"
    );
    assert!(words.contains("cannot verify any signature"), "{words}");
    assert!(!words.to_lowercase().contains("damaged"), "{words}");
}
