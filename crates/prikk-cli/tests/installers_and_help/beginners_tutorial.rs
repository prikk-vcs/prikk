//! Anchors `docs/src/guide/tutorial.md` to the real compiled binary (beginner's on-ramp handoff v1
//! §3): a tutorial is prose that can drift from the CLI, and a broken first command is worse than no
//! tutorial at all. This test runs the tutorial's own command sequence, in order, with the same
//! commands, paths and messages the page shows, and asserts on the same output substrings the page
//! quotes -- the three refusals it confronts (author signing, maintainer signing, a key not adopted)
//! and the eventual successes.
//!
//! **The keys are the ones the page makes** (0.67.0 Series 2, part 2a): `prikk key generate --out` into
//! the key directory of a home of this test's own, and the `prikk trust maintainer add` line that
//! `key generate` prints, run as printed. Through `4a5aba7e` this test signed with fixed seeds passed in
//! environment variables, while the page told a reader to generate keys and then adopt a fixed public key
//! under `dev-maintainer`: followed as written, the page's `seal` refused, and this test still passed.
//!
//! **The commands are read from the page.** Every command this test runs must stand in a code block of
//! `docs/src/guide/tutorial.md` (`page_commands`, `shown`); a command the page does not show fails the test
//! and names it. Until then the test ran its own copy of the sequence and a change to a block of the page
//! could not fail it.
//!
//! Unix only: on Windows `key generate --out` refuses (first-run.md says so), and the page sends a
//! Windows reader to `prikk setup`.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fail(output: &Output, what: &str) {
    assert!(
        !output.status.success(),
        "{what} unexpectedly succeeded\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

/// `prikk` in `repo`, with `home` as `$HOME` and no `XDG_CONFIG_HOME`, so the key directory is
/// `~/.config/prikk`, the path the page names.
fn prikk(repo: &Path, home: &Path) -> Command {
    let mut cmd = support::prikk(repo);
    cmd.env("HOME", home).env_remove("XDG_CONFIG_HOME");
    cmd
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

/// The commands `docs/src/guide/tutorial.md` shows: the lines of its fenced code blocks that begin
/// `prikk `, with a key id and a public key written as placeholders. **Read from the page**, so a
/// command this test runs that the page does not show fails here, and a change to a block of the page
/// is seen.
fn page_commands() -> Vec<String> {
    let page = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/src/guide/tutorial.md"
    ))
    .expect("the tutorial page is readable");
    let mut fence = false;
    let mut out = Vec::new();
    for line in page.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        } else if fence && line.trim().starts_with("prikk ") {
            out.push(shape(line.trim()));
        }
    }
    out
}

/// A command with each key id and public key (a word that starts `ed25519-`, or 64 hex digits) as a
/// placeholder, so that the page's sample and a run of this test compare equal.
fn shape(line: &str) -> String {
    line.split_whitespace()
        .map(|w| {
            if w.starts_with("ed25519-") {
                "<id>"
            } else if w.len() == 64 && w.chars().all(|c| c.is_ascii_hexdigit()) {
                "<hex>"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `prikk <args>` in `repo`, **after checking that the page shows this command**: the line as the page
/// writes it (a message with a space in quotes, the home directory as `~`).
fn shown(page: &[String], repo: &Path, home: &Path, args: &[&str]) -> Command {
    let home_dir = format!("{}/", home.display());
    let line = std::iter::once("prikk".to_string())
        .chain(args.iter().enumerate().map(|(i, a)| {
            let a = a.replacen(&home_dir, "~/", 1);
            if a.contains(' ') || (i > 0 && args[i - 1] == "-m") {
                format!("\"{a}\"")
            } else {
                a
            }
        }))
        .collect::<Vec<_>>()
        .join(" ");
    let line = shape(&line);
    assert!(
        page.contains(&line),
        "this test runs `{line}` and docs/src/guide/tutorial.md does not show it; the page shows: {page:#?}"
    );
    let mut cmd = prikk(repo, home);
    cmd.args(args);
    cmd
}

#[test]
fn tutorial_sequence_runs_exactly_as_the_page_shows_it() {
    let base = support::unique_repo("beginners-tutorial");
    let home: PathBuf = base.join("home");
    let repo: PathBuf = base.join("sample-repo");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    let key_dir = home.join(".config/prikk");
    let author_seed = key_dir.join("author.seed");
    let maintainer_seed = key_dir.join("maintainer.seed");
    let page = page_commands();

    // `prikk init`
    let out = shown(&page, &repo, &home, &["init"]).output().unwrap();
    support::ok(&out, "init");
    assert!(
        stdout(&out).contains("initialized Prikk repository at "),
        "{}",
        stdout(&out)
    );

    // `echo "hello prikk" > readme.txt`, then the first refusal: no author key.
    std::fs::write(repo.join("readme.txt"), b"hello prikk\n").unwrap();
    let out = shown(&page, &repo, &home, &["commit", "-m", "genesis"])
        .output()
        .unwrap();
    fail(&out, "commit with no author key");
    // The refusal names the path it looked for, which is machine-specific: the page quotes it with a
    // placeholder path, and this pins the parts that do not vary.
    assert!(
        stderr(&out).contains("error: author signing is required: no seed at ")
            && stderr(&out).contains(&format!(
                "prikk key generate --out {}",
                author_seed.display()
            ))
            && stderr(&out).contains("PRIKK_AUTHOR_SEED_FILE"),
        "tutorial quotes this refusal: {}",
        stderr(&out)
    );

    // `prikk key generate --out ~/.config/prikk/author.seed`, then the same commit succeeds.
    let out = shown(
        &page,
        &repo,
        &home,
        &["key", "generate", "--out", author_seed.to_str().unwrap()],
    )
    .output()
    .unwrap();
    support::ok(&out, "key generate --out author.seed");
    let out = shown(&page, &repo, &home, &["commit", "-m", "genesis"])
        .output()
        .unwrap();
    support::ok(&out, "commit with the generated author key");
    for line in [
        "recorded worktree patch in active WAL",
        "baseline ref: heads/main",
        "text edits: 0",
        "  create-file readme.txt",
    ] {
        assert!(
            stdout(&out).contains(line),
            "tutorial quotes {line:?}: {}",
            stdout(&out)
        );
    }

    // The second refusal: no maintainer key.
    let out = shown(&page, &repo, &home, &["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    fail(&out, "seal with no maintainer key");
    assert!(
        stderr(&out).contains("error: maintainer signing is required: no seed at ")
            && stderr(&out).contains(
                "or set PRIKK_MAINTAINER_SEED_FILE to an existing seed file; this machine holds an author key and no maintainer \
                 key: to make one for this repository, run `prikk key generate --role maintainer --out <path>`, then the \
                 `prikk trust maintainer add` line it prints, then set PRIKK_MAINTAINER_SEED_FILE to <path>"
            ),
        "tutorial quotes this refusal: {}",
        stderr(&out)
    );

    // `prikk key generate --out ~/.config/prikk/maintainer.seed`: its `next steps:` line is the
    // command the page tells the reader to run.
    let out = shown(
        &page,
        &repo,
        &home,
        &[
            "key",
            "generate",
            "--out",
            maintainer_seed.to_str().unwrap(),
        ],
    )
    .output()
    .unwrap();
    support::ok(&out, "key generate --out maintainer.seed");
    let generated = stdout(&out);
    assert!(generated.contains("next steps:"), "{generated}");
    let adopt: Vec<String> = generated
        .lines()
        .find_map(|line| line.trim().strip_prefix("prikk trust maintainer add "))
        .unwrap_or_else(|| {
            panic!("key generate prints the adopt line the page tells you to run: {generated}")
        })
        .split_whitespace()
        .map(str::to_string)
        .collect();
    assert_eq!(
        adopt.len(),
        4,
        "--key-id <id> --public-key <hex>: {adopt:?}"
    );
    assert_eq!(
        (adopt[0].as_str(), adopt[2].as_str()),
        ("--key-id", "--public-key")
    );
    let key_id = adopt[1].clone();
    assert!(
        generated.contains(&format!("key id: {key_id} (in ")),
        "{generated}"
    );

    // The third refusal: the key is not adopted here.
    let out = shown(&page, &repo, &home, &["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    fail(&out, "seal with a key not adopted");
    assert!(
        stderr(&out).contains(
            "error: precondition not met: no maintainer key is adopted in this repository yet; run `prikk trust maintainer add --key-id <id> --public-key <hex>` (a trust policy container that replays empty reads the same way -- run `prikk doctor` if a key was adopted here before)"
        ),
        "tutorial quotes this exact refusal: {}",
        stderr(&out)
    );

    // The adopt line, as printed.
    let mut add = vec!["trust", "maintainer", "add"];
    add.extend(adopt.iter().map(String::as_str));
    let out = shown(&page, &repo, &home, &add).output().unwrap();
    support::ok(&out, "trust maintainer add, as key generate printed it");
    assert_eq!(
        stdout(&out),
        format!("trusted maintainer key: {key_id}\nadopted maintainer keys: 1\n")
    );

    // `prikk seal --allow-no-audit` now succeeds.
    let out = shown(&page, &repo, &home, &["seal", "--allow-no-audit"])
        .output()
        .unwrap();
    support::ok(&out, "seal");
    for line in [
        "sealed active WAL into block\n",
        "patches: 1\n",
        "block id: ",
        "heads/main RefState: ",
    ] {
        assert!(
            stdout(&out).contains(line),
            "tutorial quotes {line:?}: {}",
            stdout(&out)
        );
    }

    // `prikk log`
    let out = shown(&page, &repo, &home, &["log"]).output().unwrap();
    support::ok(&out, "log");
    for line in [
        "history repository: ",
        "ref: heads/main\n",
        "current branch: heads/main\n",
        "  update-seq: 1\n",
        "  kind: Root\n",
        "  parents: 0\n",
        "  patches: 1\n",
    ] {
        assert!(
            stdout(&out).contains(line),
            "tutorial quotes {line:?}: {}",
            stdout(&out)
        );
    }

    // `prikk verify`: exit 0, and the lines the page quotes.
    let out = shown(&page, &repo, &home, &["verify"]).output().unwrap();
    support::ok(&out, "verify");
    assert!(
        stdout(&out).starts_with("verified repository: "),
        "{}",
        stdout(&out)
    );
    assert!(
        stdout(&out).contains("\nchecked blocks: 1\n"),
        "{}",
        stdout(&out)
    );

    // `prikk doctor`
    let out = shown(&page, &repo, &home, &["doctor"]).output().unwrap();
    support::ok(&out, "doctor");
    assert!(
        stdout(&out).starts_with("doctor repository: "),
        "{}",
        stdout(&out)
    );
    assert!(
        stdout(&out).contains("issue summary: errors=0, warnings=0, info=1"),
        "tutorial quotes this doctor summary line: {}",
        stdout(&out)
    );

    let _ = std::fs::remove_dir_all(&base);
}
