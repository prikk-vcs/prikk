//! 0.69.0 Series 1c parts A and B (T1, RFC 171): **a retired key's point moves earlier only, by a record of its own, and only in format 11.**
//!
//! * The record is trust-chain action 5. A format-11 repository holds it; **in format 9 or 10 it is damage** (`PRIKK-TRUST-CHAIN-BROKEN`).
//! * `retire --key-id K --at …` of a retired key: a point that is within every point K has moves it (one record); an equal point is *nothing to do*, exit 0, writing nothing; a
//!   later point, or a ref the point does not name, is refused. At format 9 or 10 a move is refused **before any write**, naming `prikk format upgrade --to 11` and what an
//!   older prikk says then. **Every refusal below runs the command it names**, in the same state.
//! * A record kind or a format number this prikk does not know is *a newer prikk's*, never damage: it says so, names no sound-copy sequence, and exits 1.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::Write;
use std::path::{Path, PathBuf};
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

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// A command run as the `ops` maintainer (adopted, never retired) and the fixed author.
fn as_ops(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "ops")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x22; 32])),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(args)
        .output()
        .unwrap()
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

/// Three blocks signed by K, `ops` adopted, **K retired at the tip** (no `--at`: the point is the third block). Returns the repository and its blocks, newest first.
fn retired_at_the_tip(tag: &str) -> (PathBuf, Vec<String>) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::generation(&repo, "heads/main", "c.txt", b"c\n", "three");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ops",
                "--public-key",
                &key_hex(0x22),
            ],
        ),
        "adopt ops",
    );
    support::ok(
        &run(&repo, &["trust", "maintainer", "retire", "--key-id", K]),
        "retire K at the tip",
    );
    let log = blocks(&repo);
    assert_eq!(log.len(), 3);
    (repo, log)
}

fn retire_at(repo: &Path, block: &str, extra: &[&str]) -> Output {
    let at = format!("heads/main={block}");
    let mut args = vec!["trust", "maintainer", "retire", "--key-id", K, "--at", &at];
    args.extend_from_slice(extra);
    run(repo, &args)
}

fn marker(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".prikk").join("FORMAT")).unwrap()
}

fn chain_len(repo: &Path) -> usize {
    let list = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    parse(&String::from_utf8_lossy(&list.stdout))
        .get("chain")
        .as_array()
        .len()
}

// ---- the gate: a move at format 9 or 10 is refused before any write, and the command it names works ---------------------------------------------------------

/// **At format 10 the move is refused before any write, naming the upgrade and what older prikk says; the upgrade it names works; the same move then works.**
#[test]
fn a_move_at_format_10_names_the_upgrade_and_the_upgrade_makes_it_work() {
    let (repo, log) = retired_at_the_tip("s1c-gate-10");
    assert_eq!(marker(&repo), b"10\n");
    let before = support::store_bytes(&repo);
    for extra in [&[][..], &["--plan-only"][..]] {
        let refused = retire_at(&repo, &log[1], extra);
        let said = text(&refused);
        if extra.is_empty() {
            assert_eq!(refused.status.code(), Some(1), "{said}");
            for part in [
                "moving a retired key's point earlier needs repository format 11",
                "prikk format upgrade --to 11",
                "unsupported format version: 11",
                "Nothing was written",
            ] {
                assert!(said.contains(part), "`{part}`: {said}");
            }
            assert_eq!(support::store_bytes(&repo), before, "nothing was written");
        } else {
            // A plan writes nothing; at format 10 it says what the move would do **and** that it needs format 11.
            assert_eq!(refused.status.code(), Some(0), "{said}");
            assert!(said.contains("nothing was written"), "{said}");
        }
    }
    // The command it names.
    let upgraded = run(&repo, &["format", "upgrade", "--to", "11"]);
    assert_eq!(upgraded.status.code(), Some(0), "{}", text(&upgraded));
    for part in [
        "upgraded from 10 to 11",
        "prikk older than 0.69.0 cannot open this repository any more",
        "unsupported format version: 11",
    ] {
        assert!(
            text(&upgraded).contains(part),
            "`{part}`: {}",
            text(&upgraded)
        );
    }
    assert_eq!(marker(&repo), b"11\n");
    let before_records = chain_len(&repo);
    let moved = retire_at(&repo, &log[1], &[]);
    assert_eq!(moved.status.code(), Some(0), "{}", text(&moved));
    assert!(
        text(&moved).contains("moved the point of retired key"),
        "{}",
        text(&moved)
    );
    assert_eq!(chain_len(&repo), before_records + 1, "one record");
    let list = run(&repo, &["trust", "maintainer", "list"]);
    assert!(
        text(&list).contains("(moves its point earlier)"),
        "{}",
        text(&list)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// **`format upgrade --to 11` works from 8, 9 and 10; a plain `format upgrade` stops at 10; `init` keeps a format-11 repository's own format.**
#[test]
fn upgrade_to_11_from_each_format_and_a_plain_upgrade_stops_at_10() {
    for from in ["8", "9", "10"] {
        let repo = support::unique_repo("s1c-to-11");
        support::ok(
            &run(&repo, &["init", "--repository-format", from]),
            "init at the asked format",
        );
        // A plain upgrade stops at 10.
        let plain = run(&repo, &["format", "upgrade"]);
        support::ok(&plain, "plain upgrade");
        assert_eq!(marker(&repo), b"10\n", "from {from}: {}", text(&plain));
        let again = run(&repo, &["format", "upgrade", "--to", "11"]);
        assert_eq!(again.status.code(), Some(0), "{}", text(&again));
        assert_eq!(marker(&repo), b"11\n", "from {from}");
        // Nothing is done twice.
        let twice = run(&repo, &["format", "upgrade", "--to", "11"]);
        assert_eq!(twice.status.code(), Some(0), "{}", text(&twice));
        assert!(text(&twice).contains("already 11"), "{}", text(&twice));
        // A plain upgrade of a format-11 repository changes nothing.
        let plain = run(&repo, &["format", "upgrade"]);
        assert!(text(&plain).contains("already 11"), "{}", text(&plain));
        assert_eq!(marker(&repo), b"11\n");
        // `init` over it keeps its format.
        support::ok(&run(&repo, &["init"]), "init over a format-11 repository");
        assert_eq!(marker(&repo), b"11\n");
        let _ = std::fs::remove_dir_all(&repo);
    }
    // `--to` takes 11 and 12 (0.72.0) and nothing else.
    let repo = support::unique_repo("s1c-to-13");
    support::init(&repo);
    let refused = run(&repo, &["format", "upgrade", "--to", "13"]);
    assert_eq!(refused.status.code(), Some(2), "{}", text(&refused));
    assert_eq!(marker(&repo), b"10\n");
    let _ = std::fs::remove_dir_all(&repo);
}

/// **The three outcomes of a point named at a retired key:** equal (nothing to do, exit 0, nothing written), later (refused), and a ref the point does not name (refused);
/// the refusals run the command they name.
#[test]
fn an_equal_later_or_foreign_point_is_not_a_move() {
    let (repo, log) = retired_at_the_tip("s1c-outcomes");
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade --to 11",
    );
    support::ok(
        &as_ops(
            &repo,
            &["branch", "create", "heads/other", "--from", &log[0]],
        ),
        "a second ref",
    );
    let before = support::store_bytes(&repo);
    // A ref the present point does not name.
    let other = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            K,
            "--at",
            &format!("heads/other={}", log[1]),
        ],
    );
    assert_eq!(other.status.code(), Some(1), "{}", text(&other));
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    // The move the refusal's words lead to: a block on a ref the point names.
    let moved = retire_at(&repo, &log[1], &[]);
    assert_eq!(moved.status.code(), Some(0), "{}", text(&moved));
    // Later than the point K has now: refused, and nothing was written.
    let before = support::store_bytes(&repo);
    let later = retire_at(&repo, &log[0], &[]);
    assert_eq!(later.status.code(), Some(1), "{}", text(&later));
    for part in ["a point only moves earlier, never later", "--at"] {
        assert!(text(&later).contains(part), "`{part}`: {}", text(&later));
    }
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    // Equal to the tightest point now: nothing to do.
    let equal = retire_at(&repo, &log[1], &[]);
    assert_eq!(equal.status.code(), Some(0), "{}", text(&equal));
    assert!(text(&equal).contains("nothing to do"), "{}", text(&equal));
    // Without `--at` the verb names `--at`, and the form it names works (a second, earlier move).
    let bare = run(&repo, &["trust", "maintainer", "retire", "--key-id", K]);
    assert_eq!(bare.status.code(), Some(1), "{}", text(&bare));
    assert!(
        text(&bare).contains("--at <ref>=<block>"),
        "{}",
        text(&bare)
    );
    let earlier = retire_at(&repo, &log[2], &[]);
    assert_eq!(earlier.status.code(), Some(0), "{}", text(&earlier));
    let _ = std::fs::remove_dir_all(&repo);
}

/// **A record that moves a point earlier is damage in format 9 or 10:** the marker set back over a format-11 chain is `PRIKK-TRUST-CHAIN-BROKEN`.
#[test]
fn the_record_in_a_format_10_chain_is_damage() {
    let (repo, log) = retired_at_the_tip("s1c-damage");
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade --to 11",
    );
    support::ok(&retire_at(&repo, &log[1], &[]), "move");
    assert_eq!(
        run(&repo, &["verify"]).status.code(),
        Some(1),
        "the move shows"
    );
    std::fs::write(repo.join(".prikk").join("FORMAT"), b"10\n").unwrap();
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{}",
        text(&verify)
    );
    assert!(
        !text(&verify).contains("PRIKK-TRUST-CHAIN-NEWER"),
        "damage is not a newer prikk: {}",
        text(&verify)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

// ---- a newer prikk's repository ----------------------------------------------------------------------------------------------------------------------------

fn string16(text: &str) -> Vec<u8> {
    let mut out = (text.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(text.as_bytes());
    out
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A hand-made record of an action kind no prikk knows (6), appended to the chain by the encoding of `trust_chain.rs`'s module doc (written here independently).
fn plant_an_unknown_kind(repo: &Path) {
    let list = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    let derived = parse(&String::from_utf8_lossy(&list.stdout));
    let previous = unhex(derived.get("trust_tip").as_str());
    let seq = derived.get("chain").as_array().len() as u64 + 1;
    let mut body = seq.to_be_bytes().to_vec();
    body.extend_from_slice(&previous);
    body.push(7); // the action kind: the first one no prikk reads (6 is `RetireAuthor`, 0.72.0)
    body.extend(string16("some-key"));
    body.push(0); // unsigned
    let mut head = b"PTRUTRN1".to_vec();
    head.extend_from_slice(&1u16.to_be_bytes());
    head.extend_from_slice(&(body.len() as u64).to_be_bytes());
    let mut preimage = head.clone();
    preimage.extend_from_slice(&body);
    let mut frame = head;
    frame.extend_from_slice(&prikk_hash::sha256(&preimage));
    frame.extend_from_slice(&body);
    std::fs::OpenOptions::new()
        .append(true)
        .open(repo.join(".prikk/trust/transitions.container"))
        .unwrap()
        .write_all(&frame)
        .unwrap();
}

/// **A chain record of an unknown kind says a newer prikk wrote it** (exit 1), and does not say damage or name the sound-copy sequence, for `verify`, `doctor` and a writer.
#[test]
fn an_unknown_record_kind_is_a_newer_prikk_not_damage() {
    let (repo, _) = retired_at_the_tip("s1c-newer-kind");
    plant_an_unknown_kind(&repo);
    let before = support::store_bytes(&repo);
    let late = key_hex(0x33);
    for args in [
        vec!["verify"],
        vec!["doctor"],
        vec![
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "late",
            "--public-key",
            &late,
        ],
    ] {
        let out = run(&repo, &args);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
        assert!(
            said.contains("newer prikk")
                && said.contains("upgrade prikk before restoring or changing anything"),
            "{args:?}: {said}"
        );
        for banned in ["sound-copy", "is damaged", "PRIKK-TRUST-CHAIN-BROKEN"] {
            assert!(
                !said.contains(banned),
                "{args:?} must not say `{banned}`: {said}"
            );
        }
    }
    let verify = text(&run(&repo, &["verify"]));
    assert!(verify.contains("PRIKK-TRUST-CHAIN-NEWER"), "{verify}");
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    let _ = std::fs::remove_dir_all(&repo);
}

/// **A marker above the newest known format is said to be a newer prikk's**, by every reader and by `format upgrade`; nothing is written.
#[test]
fn a_format_marker_above_the_newest_known_is_a_newer_prikk() {
    let (repo, _) = retired_at_the_tip("s1c-newer-format");
    std::fs::write(repo.join(".prikk").join("FORMAT"), b"13\n").unwrap();
    let before = support::store_bytes(&repo);
    for args in [
        vec!["status"],
        vec!["verify"],
        vec!["format", "upgrade"],
        vec!["format", "upgrade", "--to", "11"],
    ] {
        let out = run(&repo, &args);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
        for part in [
            "unsupported format version: 13",
            "newer prikk",
            "upgrade prikk before restoring or changing anything",
        ] {
            assert!(said.contains(part), "{args:?} `{part}`: {said}");
        }
        for banned in ["sound-copy", "damaged"] {
            assert!(!said.contains(banned), "{args:?} `{banned}`: {said}");
        }
    }
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    let _ = std::fs::remove_dir_all(&repo);
}

// ---- a statement of the move, and `trust import` of a record that holds one ------------------------------------------------------------------------------------

/// The `--at` words of `retire --plan-only` (`for a statement:`), for a move of K's point to `block`.
fn statement_point(repo: &Path, block: &str) -> Vec<String> {
    let at = format!("heads/main={block}");
    let plan = run(
        repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            K,
            "--at",
            &at,
            "--plan-only",
        ],
    );
    support::ok(&plan, "plan");
    text(&plan)
        .lines()
        .find_map(|line| line.strip_prefix("for a statement: "))
        .expect("the plan names the point")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// A statement of `action` (the words after `trust statement`) signed by the `ops` key.
fn ops_statement(repo: &Path, action: &[&str], name: &str) -> PathBuf {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let target = doc.get("for_a_statement");
    let (tip, block) = (
        target.get("trust_tip").as_str().to_string(),
        target.get("in_history").as_str().to_string(),
    );
    let dir = support::unique_repo(&format!("s1c-maker-{name}"));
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
        .env("PRIKK_MAINTAINER_KEY_ID", "ops")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x22; 32])),
        )
        .args(&args)
        .output()
        .unwrap();
    support::ok(&made, &format!("trust statement ({name})"));
    file
}

/// **A statement of the move is judged as the verb is:** at format 10 `trust apply` refuses before any write, naming the upgrade; at 11 it moves the point; a statement made
/// before another move, applied after it, is refused as *later*; and `trust statement retire` of a retired key is refused by `apply`, naming the statement word that works.
#[test]
fn a_statement_of_the_move_is_judged_as_the_verb_is() {
    let (repo, log) = retired_at_the_tip("s1c-statement");
    // Every statement is made against the same trust tip, before any is applied.
    let to_middle = statement_point(&repo, &log[1]);
    let to_oldest = statement_point(&repo, &log[2]);
    let make = |name: &str, word: &str, point: &[String]| {
        let mut action = vec![word, "--key-id", K];
        action.extend(point.iter().map(String::as_str));
        ops_statement(&repo, &action, name)
    };
    let middle = make("middle", "move-earlier", &to_middle);
    let oldest = make("oldest", "move-earlier", &to_oldest);
    let retires = make("retire-again", "retire", &to_oldest);
    // At format 10: refused before any write, naming the upgrade; the command it names works.
    let before = support::store_bytes(&repo);
    let refused = run(&repo, &["trust", "apply", middle.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("prikk format upgrade --to 11"),
        "{}",
        text(&refused)
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade --to 11",
    );
    // The statement of a retirement of the already-retired key is refused, and says what works.
    let before = support::store_bytes(&repo);
    let refused = run(&repo, &["trust", "apply", retires.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("trust statement move-earlier"),
        "the refusal names the statement word that works: {}",
        text(&refused)
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    // The statement of the move to the oldest point applies.
    let applied = run(&repo, &["trust", "apply", oldest.to_str().unwrap()]);
    assert_eq!(applied.status.code(), Some(0), "{}", text(&applied));
    assert_eq!(chain_len(&repo), 4, "three records and the move");
    // A statement of the middle point, made now against the new trust tip, is *later* than the point K has: refused, and nothing is written.
    let later = make("later", "move-earlier", &to_middle);
    let before = support::store_bytes(&repo);
    let refused = run(&repo, &["trust", "apply", later.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("a point only moves earlier, never later"),
        "{}",
        text(&refused)
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    let _ = std::fs::remove_dir_all(&repo);
}

/// **`trust import` of a record that holds the move into a format-9 or 10 repository is refused before any write, naming the upgrade;** the command it names, then the import, works.
#[test]
fn an_import_of_the_move_into_format_10_names_the_upgrade() {
    let (source, log) = retired_at_the_tip("s1c-import-source");
    support::ok(
        &run(&source, &["format", "upgrade", "--to", "11"]),
        "upgrade --to 11",
    );
    support::ok(&retire_at(&source, &log[1], &[]), "move");
    let file = support::unique_repo("s1c-import-file").join("trust.record");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    support::ok(
        &run(&source, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    for formats in [vec!["init"], vec!["init", "--repository-format", "9"]] {
        let stage = support::unique_repo("s1c-import-stage");
        support::ok(&run(&stage, &formats), "init the stage");
        let before = support::store_bytes(&stage);
        let refused = run(&stage, &["trust", "import", file.to_str().unwrap()]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        for part in [
            "moves a retired key's point earlier",
            "prikk format upgrade --to 11",
            "Nothing was written",
        ] {
            assert!(
                text(&refused).contains(part),
                "`{part}`: {}",
                text(&refused)
            );
        }
        assert_eq!(support::store_bytes(&stage), before, "nothing was written");
        // The command it names, then the import.
        support::ok(
            &run(&stage, &["format", "upgrade", "--to", "11"]),
            "upgrade the stage",
        );
        support::ok(
            &run(&stage, &["trust", "import", file.to_str().unwrap()]),
            "import",
        );
        assert_eq!(chain_len(&stage), chain_len(&source));
        let _ = std::fs::remove_dir_all(&stage);
    }
    let _ = std::fs::remove_dir_all(&source);
}
