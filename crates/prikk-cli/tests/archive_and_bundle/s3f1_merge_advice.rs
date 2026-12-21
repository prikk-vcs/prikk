//! 0.67.0 Series 3 fix 1 (S3-3): **the merge a refusal names is the whole command.** A received-ref refusal and the *not adopted* reason of an
//! adopting import both name `prikk merge`. Run as first printed (`merge --into … --from …`) it exited 2 twice, for the two options
//! `merge` requires (`--allow-no-audit`, `--baseline-block`). Now the sentence is the whole command. Since 0.68.0 `--baseline-block` is optional,
//! so the command has no placeholder. Each test copies the command out of the output and runs it as printed.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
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

fn ok(dir: &Path, args: &[&str]) -> String {
    let output = run(dir, args);
    support::ok(&output, &args.join(" "));
    text(&output)
}

/// A source with `n` sealed blocks, each exported as `b<k>.bundle` (`k` = 1..=n) after its seal, and the archive after the last.
fn source(tag: &str, n: usize) -> PathBuf {
    let src = support::unique_repo(&format!("s3f1-merge-{tag}-src"));
    ok(&src, &["setup", "."]);
    for k in 1..=n {
        std::fs::write(src.join(format!("f{k}.txt")), format!("{k}\n")).unwrap();
        ok(&src, &["commit", "-m", &format!("c{k}")]);
        ok(&src, &["seal", "--allow-no-audit"]);
        let bundle = src.join(format!("b{k}.bundle"));
        ok(
            &src,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        );
    }
    ok(
        &src,
        &["archive", "export", src.join("s.prepo").to_str().unwrap()],
    );
    src
}

fn bundle(src: &Path, k: usize) -> String {
    src.join(format!("b{k}.bundle"))
        .to_str()
        .unwrap()
        .to_string()
}

/// The command the sentence names, copied out and run as printed: since 0.68.0 `merge` finds its baseline, so there is nothing to fill in.
fn follow(repo: &Path, said: &str, into: &str, from: &str) -> String {
    let command = format!("prikk merge --allow-no-audit --into {into} --from {from}");
    assert!(
        said.contains(&format!(
            "`{command}` (it finds the baseline itself: the newest block that both {into} and {from} reach)"
        )),
        "the sentence names the whole command and says where the baseline comes from:\n{said}"
    );
    let start = said.find(&format!("`{command}`")).unwrap() + 1;
    let copied = &said[start..start + command.len()];
    let words: Vec<&str> = copied.split_whitespace().skip(1).collect();
    ok(repo, &words)
}

/// A receiver that trusts `src`'s maintainer key, as an operator who takes a branch in from a sender they know does.
fn receiver(tag: &str, src: &Path) -> PathBuf {
    let dst = support::unique_repo(&format!("s3f1-merge-{tag}-dst"));
    ok(&dst, &["setup", "."]);
    let keys = support::json::parse(&ok(
        src,
        &["trust", "maintainer", "list", "--format", "json"],
    ));
    let key = &keys.get("keys").as_array()[0];
    ok(
        &dst,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            key.get("key_id").as_str(),
            "--public-key",
            key.get("public_key").as_str(),
        ],
    );
    dst
}

/// The received-ref refusal, for a first merge and then for a second one (`heads/main` already holds a merge of the branch).
#[test]
fn the_received_ref_refusal_names_a_merge_that_runs_for_a_first_and_a_second_merge() {
    let src = source("refusal", 3);
    let dst = receiver("refusal", &src);
    ok(
        &dst,
        &["bundle", "import", "--input", &bundle(&src, 1), "--adopt"],
    );
    ok(&dst, &["bundle", "import", "--input", &bundle(&src, 2)]);
    for round in ["first", "second"] {
        let refusal = run(
            &dst,
            &["checkout", "--patch-plan", "--ref", "remotes/heads/main"],
        );
        assert_eq!(
            refusal.status.code(),
            Some(1),
            "{round}: {}",
            text(&refusal)
        );
        let said = text(&refusal);
        let merged = follow(&dst, &said, "heads/main", "remotes/heads/main");
        assert!(
            merged.contains("merged remotes/heads/main into heads/main"),
            "{round}: {merged}"
        );
        ok(&dst, &["verify"]);
        if round == "first" {
            ok(&dst, &["bundle", "import", "--input", &bundle(&src, 3)]);
        }
    }
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_dir_all(dst);
}

/// The *not adopted* reason of an adopting import over a local branch that has moved on, for a bundle and for an archive.
#[test]
fn the_not_adopted_reason_names_a_merge_that_runs_for_a_bundle_and_an_archive() {
    for route in ["bundle", "archive"] {
        let src = source(route, 2);
        let dst = receiver(route, &src);
        ok(
            &dst,
            &["bundle", "import", "--input", &bundle(&src, 1), "--adopt"],
        );
        std::fs::write(dst.join("mine.txt"), "mine\n").unwrap();
        ok(&dst, &["commit", "-m", "mine"]);
        ok(&dst, &["seal", "--allow-no-audit"]);
        let said = if route == "bundle" {
            ok(
                &dst,
                &["bundle", "import", "--input", &bundle(&src, 2), "--adopt"],
            )
        } else {
            ok(
                &dst,
                &[
                    "archive",
                    "import",
                    src.join("s.prepo").to_str().unwrap(),
                    "--adopt",
                ],
            )
        };
        // The bundle prints `not adopted: <reason>`, the archive `(not adopted -- <reason>)`; the reason is the one function's.
        // The bundle (0.70.0, RFC 154 A5) says both tips and the state they both advanced from; the archive keeps its sentence.
        let sentence = if route == "bundle" {
            "both advanced from RefState"
        } else {
            "a local branch heads/main already exists"
        };
        assert!(
            said.contains("not adopted") && said.contains(sentence),
            "{route}: {said}"
        );
        let merged = follow(&dst, &said, "heads/main", "remotes/heads/main");
        assert!(
            merged.contains("merged remotes/heads/main into heads/main"),
            "{route}: {merged}"
        );
        ok(&dst, &["verify"]);
        let _ = std::fs::remove_dir_all(src);
        let _ = std::fs::remove_dir_all(dst);
    }
}
