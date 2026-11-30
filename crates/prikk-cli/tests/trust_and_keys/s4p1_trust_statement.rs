//! 0.61.0 Series 4 part 1, through the compiled binary: **`trust statement`** signs one trust change for one repository **with no repository open** (RFC 172 §3B, §7 item 4).
//!
//! * Each action (`add`, `remove`, `retire`, `rotate`) writes a statement file that decodes and whose signature verifies against the signer's public key.
//! * **`--in-history` is required** (exit 2 without it), and so are `--trust-tip`, `--out`, and, for a retire or rotate, the point (`--at`): a statement cannot read the refs.
//! * **It opens no repository**: with the working directory in a repository whose `.prikk` cannot be read, and in a directory with none, it succeeds identically.
//! * It prints **the coverage sentence**, and refuses to write over a file.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-4/red-control-part1-*.log`): `--in-history` not required; a statement that opens the repository.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::{StatementFile, TransitionAction};

use crate::support;

const TIP: &str = "36f24258c3d95bb516995c85bd37395d59c5b384c1b4e780b185054251c90793";

fn block() -> String {
    "ab".repeat(32)
}

fn state() -> String {
    "cd".repeat(32)
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `trust statement …` in `dir`, signing as the fixed maintainer.
fn statement(dir: &Path, args: &[&str]) -> Output {
    support::prikk(dir)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["trust", "statement"])
        .args(args)
        .output()
        .unwrap()
}

fn empty_dir(tag: &str) -> PathBuf {
    support::unique_repo(tag)
}

fn out_path(dir: &Path, name: &str) -> String {
    dir.join(name).to_str().unwrap().to_string()
}

fn signer_public() -> [u8; 32] {
    prikk_crypto::Ed25519KeyPair::from_seed(&support::MAINTAINER_SEED).public_key_bytes()
}

fn at() -> String {
    format!("heads/main={}:{}", block(), state())
}

/// **Each action**, in a directory that is no repository: the file decodes, names the action and the signer, binds the tip and the block, and verifies.
#[test]
fn each_action_makes_a_file_that_decodes_and_verifies() {
    let dir = empty_dir("s4p1-each");
    let new_key = key_hex(0x55);
    let cases: Vec<(&str, Vec<String>)> = vec![
        (
            "add",
            vec![
                "--key-id".into(),
                "new".into(),
                "--public-key".into(),
                new_key.clone(),
            ],
        ),
        ("remove", vec!["--key-id".into(), "old".into()]),
        (
            "retire",
            vec![
                "--key-id".into(),
                "lost".into(),
                "--reason".into(),
                "lost".into(),
                "--at".into(),
                at(),
            ],
        ),
        (
            "rotate",
            vec![
                "--from".into(),
                "k1".into(),
                "--to".into(),
                "k2".into(),
                "--public-key".into(),
                new_key,
                "--at".into(),
                at(),
            ],
        ),
    ];
    for (action, mut args) in cases {
        let file = out_path(&dir, &format!("{action}.statement"));
        args.splice(0..0, [action.to_string()]);
        args.extend([
            "--trust-tip".into(),
            TIP.into(),
            "--in-history".into(),
            block(),
            "--out".into(),
            file.clone(),
        ]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = statement(&dir, &refs);
        support::ok(&output, action);
        let said = text(&output);
        assert!(
            said.contains(&format!("statement written: {file}")),
            "{said}"
        );
        assert!(
            said.contains(&format!(
                "applies where the trust record is this one and a local branch or tag holds block {}: this repository and its copies",
                block()
            )),
            "the coverage sentence: {said}"
        );
        let decoded = StatementFile::decode(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(decoded.action.id(), action);
        assert_eq!(decoded.signing.signed_by, support::MAINTAINER_KEY_ID);
        assert_eq!(
            prikk_hash::to_hex(&decoded.signing.statement.trust_tip),
            TIP
        );
        assert_eq!(decoded.signing.statement.in_history.to_hex(), block());
        assert!(decoded.verifies_against(&signer_public()), "{action}");
        if let TransitionAction::Retire { reason, point, .. } = &decoded.action {
            assert_eq!(reason.as_deref(), Some("lost"));
            assert_eq!(point.refs[0].tip_ref_state.unwrap().to_hex(), state());
        }
    }
}

/// **`--in-history` is required**: exit 2 without it, and nothing is written. So are the trust tip, the output file and a retire's or rotate's point.
#[test]
fn the_binding_and_the_point_are_required() {
    let dir = empty_dir("s4p1-required");
    let file = out_path(&dir, "x.statement");
    let remove = |extra: &[&str]| {
        let mut args = vec!["remove", "--key-id", "old"];
        args.extend_from_slice(extra);
        statement(&dir, &args)
    };
    for (what, args) in [
        ("--in-history", vec!["--trust-tip", TIP, "--out", &file]),
        (
            "--trust-tip",
            vec!["--in-history", &block(), "--out", &file],
        ),
        ("--out", vec!["--trust-tip", TIP, "--in-history", &block()]),
    ] {
        let output = remove(&args);
        assert_eq!(output.status.code(), Some(2), "{what}: {}", text(&output));
        assert!(text(&output).contains(what), "{what}: {}", text(&output));
    }
    let retire = statement(
        &dir,
        &[
            "retire",
            "--key-id",
            "k",
            "--trust-tip",
            TIP,
            "--in-history",
            &block(),
            "--out",
            &file,
        ],
    );
    assert_eq!(retire.status.code(), Some(2), "{}", text(&retire));
    assert!(text(&retire).contains("--at"), "{}", text(&retire));
    // A malformed value is a usage error too.
    let held_block = block();
    for bad in [("--trust-tip", "zz"), ("--in-history", "abc")] {
        let mut args = vec![
            "remove",
            "--key-id",
            "old",
            "--trust-tip",
            TIP,
            "--in-history",
            &held_block,
            "--out",
            &file,
        ];
        let at = args.iter().position(|a| *a == bad.0).unwrap();
        args[at + 1] = bad.1;
        let output = statement(&dir, &args);
        assert_eq!(output.status.code(), Some(2), "{bad:?}: {}", text(&output));
    }
    assert!(!Path::new(&file).exists(), "nothing was written");
}

/// **It opens no repository**: in a repository whose `.prikk` cannot be read, and in a directory with none, it succeeds, and says the same thing.
#[test]
fn no_repository_is_opened() {
    let none = empty_dir("s4p1-none");
    let args = |file: &str| {
        vec![
            "add".to_string(),
            "--key-id".into(),
            "new".into(),
            "--public-key".into(),
            key_hex(0x55),
            "--trust-tip".into(),
            TIP.into(),
            "--in-history".into(),
            block(),
            "--out".into(),
            file.to_string(),
        ]
    };
    let run = |dir: &Path, file: &str| {
        let owned = args(file);
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        statement(dir, &refs)
    };
    let first = run(&none, "a.statement");
    support::ok(&first, "no repository");
    // A repository whose `.prikk` is damaged beyond opening: the marker says a format this version cannot read.
    let broken = empty_dir("s4p1-broken");
    support::init(&broken);
    std::fs::write(broken.join(".prikk").join("FORMAT"), b"99\n").unwrap();
    let second = run(&broken, "a.statement");
    support::ok(&second, "a repository that cannot be opened");
    assert_eq!(
        text(&first),
        text(&second),
        "the same words, wherever it runs"
    );
    assert_eq!(
        std::fs::read(none.join("a.statement")).unwrap(),
        std::fs::read(broken.join("a.statement")).unwrap(),
        "the same bytes (ed25519 signatures are deterministic)"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = empty_dir("s4p1-locked");
        support::init(&locked);
        let prikk = locked.join(".prikk");
        std::fs::set_permissions(&prikk, std::fs::Permissions::from_mode(0o000)).unwrap();
        let third = run(&locked, "b.statement");
        std::fs::set_permissions(&prikk, std::fs::Permissions::from_mode(0o755)).unwrap();
        support::ok(&third, "a `.prikk` that cannot be read");
        assert_eq!(
            std::fs::read(none.join("a.statement")).unwrap(),
            std::fs::read(locked.join("b.statement")).unwrap()
        );
    }
}

/// A statement is never written over a file.
#[test]
fn an_existing_file_is_never_overwritten() {
    let dir = empty_dir("s4p1-exists");
    let file = out_path(&dir, "x.statement");
    std::fs::write(&file, b"mine").unwrap();
    let output = statement(
        &dir,
        &[
            "remove",
            "--key-id",
            "old",
            "--trust-tip",
            TIP,
            "--in-history",
            &block(),
            "--out",
            &file,
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert_eq!(std::fs::read(&file).unwrap(), b"mine");
}
