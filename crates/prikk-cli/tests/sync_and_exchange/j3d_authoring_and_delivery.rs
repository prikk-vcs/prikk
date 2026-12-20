//! 0.60.0 J-3d (RFC 172 §2): authoring and delivery.
//!
//! * `setup` reusing a maintainer key says so (`reusing the maintainer key <id> from <dir>`) and does not refuse.
//! * **The refusals on a machine that holds an author key and no maintainer key** name the first step. **An author-only machine and a maintainer who deleted both
//!   files read the same**, and no sentence names a receiving maintainer; with no author key, or with a named seed that is missing, the clause is not shown (it
//!   would not be true there). **The not-trusted refusal lists the adopted ids,** and `key status` says the same in that state.
//! * `key generate --role author|maintainer`: the next steps per role; with no `--role` the output is what it always was.
//! * **The author key per patch** in `show`, `status --format json` and `sync pending`, text and JSON: the key id the signature names, with `sound` or `unverifiable`.
//! * **`ref complete --plan-only` needs no seed:** a seed path that is a directory (portable) does not stop it; the real run still refuses.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use super::j3a_sync_accept_json::{build, out, receiver, run, sender};
use crate::support;
use crate::support::json::parse;

/// A command in `repo` with its key directory set to `<home>/prikk`.
fn with_home(repo: &Path, home: &Path, args: &[&str]) -> std::process::Output {
    let mut command: Command = support::prikk(repo);
    command
        .env("XDG_CONFIG_HOME", home)
        .env("HOME", home)
        .env("APPDATA", home)
        .args(args);
    command.output().unwrap()
}

fn text(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn home(tag: &str) -> PathBuf {
    let dir = support::unique_repo(tag);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key_id_of(repo: &Path, home: &Path, role: &str) -> String {
    let status = with_home(
        repo,
        home,
        &["key", "status", "--role", role, "--format", "json"],
    );
    parse(&out(&status)).get("roles").as_array()[0]
        .get("key_id")
        .as_str()
        .to_string()
}

#[test]
fn setup_reusing_a_maintainer_key_says_so() {
    let key_home = home("j3d-reuse-keys");
    let first = support::unique_repo("j3d-reuse-one");
    let second = support::unique_repo("j3d-reuse-two");
    let made = with_home(&first, &key_home, &["setup", "."]);
    support::ok(&made, "the first setup");
    assert!(
        !text(&made).contains("reusing the maintainer key"),
        "{}",
        text(&made)
    );
    let reused = with_home(&second, &key_home, &["setup", "."]);
    support::ok(
        &reused,
        "the second setup reuses the keys and does not refuse",
    );
    let id = key_id_of(&second, &key_home, "maintainer");
    let dir = key_home.join("prikk");
    assert!(
        out(&reused).contains(&format!(
            "reusing the maintainer key {id} from {}",
            dir.display()
        )),
        "{}",
        text(&reused)
    );
}

/// A queued commit in a repository whose keys live in `key_home`, to run `seal` against.
fn repository_with_a_queue(key_home: &Path, tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::ok(&with_home(&repo, key_home, &["setup", "."]), "setup");
    std::fs::write(repo.join("a.txt"), b"one\n").unwrap();
    support::ok(
        &with_home(&repo, key_home, &["commit", "-m", "one"]),
        "commit",
    );
    repo
}

fn copy_key_dir_without(from: &Path, to: &Path, skip: &[&str]) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if skip.contains(&name.as_str()) {
            continue;
        }
        std::fs::copy(entry.path(), to.join(&name)).unwrap();
    }
}

#[test]
fn an_author_only_machine_and_a_maintainer_who_deleted_both_files_read_the_same() {
    let full = home("j3d-full");
    let repo = repository_with_a_queue(&full, "j3d-queue");
    let maintainer_files = ["maintainer.seed", "maintainer.key-id"];
    // The author-only machine: only the author's files were ever there.
    let author_only = home("j3d-author-only");
    copy_key_dir_without(
        &full.join("prikk"),
        &author_only.join("prikk"),
        &maintainer_files,
    );
    // The maintainer who deleted both files: everything was there, and the two maintainer files were removed.
    let deleted = home("j3d-deleted");
    copy_key_dir_without(&full.join("prikk"), &deleted.join("prikk"), &[]);
    for name in maintainer_files {
        std::fs::remove_file(deleted.join("prikk").join(name)).unwrap();
    }
    let seal = |key_home: &Path| {
        let output = with_home(&repo, key_home, &["seal", "--allow-no-audit"]);
        assert_eq!(output.status.code(), Some(1), "{}", text(&output));
        text(&output).replace(&key_home.display().to_string(), "<HOME>")
    };
    let first = seal(&author_only);
    let second = seal(&deleted);
    assert_eq!(first, second, "the two states read the same");
    assert!(
        first.contains("this machine holds an author key and no maintainer key")
            && first.contains(&prikk_store::new_key_to_path(
                prikk_store::NewKeyRole::Maintainer
            ))
            && first.contains("`prikk trust maintainer add` line it prints")
            && first.contains("PRIKK_MAINTAINER_SEED_FILE"),
        "{first}"
    );
    assert!(
        !first.contains("receiving"),
        "no sentence names a receiving maintainer: {first}"
    );

    // With no author key either, the clause is not true and is not shown.
    let nothing = home("j3d-nothing");
    std::fs::create_dir_all(nothing.join("prikk")).unwrap();
    let bare = seal(&nothing);
    assert!(!bare.contains("holds an author key"), "{bare}");
    // A named seed that is missing is not "no maintainer key": the machine may hold one elsewhere.
    let named = with_home_env(
        &repo,
        &author_only,
        &["seal", "--allow-no-audit"],
        "PRIKK_MAINTAINER_SEED_FILE",
        "/nonexistent/maintainer.seed",
    );
    assert!(
        !text(&named).contains("holds an author key"),
        "{}",
        text(&named)
    );
}

fn with_home_env(
    repo: &Path,
    home: &Path,
    args: &[&str],
    name: &str,
    value: &str,
) -> std::process::Output {
    let mut command: Command = support::prikk(repo);
    command
        .env("XDG_CONFIG_HOME", home)
        .env("HOME", home)
        .env("APPDATA", home)
        .env(name, value)
        .args(args);
    command.output().unwrap()
}

/// The fixture makes a second seed by this platform's new-key route (`support::new_key_by_route`: `key generate --out` where that works, `key generate` and the files
/// by hand on Windows, where `--out` refuses). The refusal's sentence and `key status`'s line are platform-independent text.
#[test]
fn the_not_trusted_refusal_lists_the_adopted_ids_and_key_status_says_the_same() {
    let key_home = home("j3d-trust-keys");
    let repo = repository_with_a_queue(&key_home, "j3d-trust-repo");
    let adopted = key_id_of(&repo, &key_home, "maintainer");
    let other_seed = key_home.join("other.seed");
    support::new_key_by_route(
        &|args| with_home(&repo, &key_home, args),
        &other_seed,
        &key_home.join("other.seed.key-id"),
        None,
    );
    let seal = with_home_env(
        &repo,
        &key_home,
        &["seal", "--allow-no-audit"],
        "PRIKK_MAINTAINER_SEED_FILE",
        other_seed.to_str().unwrap(),
    );
    let refused = text(&seal);
    assert_eq!(seal.status.code(), Some(1), "{refused}");
    assert!(refused.contains("is not trusted by policy"), "{refused}");
    assert!(
        refused.contains(&format!("(adopted here: {adopted})")),
        "{refused}"
    );
    let status = with_home_env(
        &repo,
        &key_home,
        &["key", "status", "--role", "maintainer"],
        "PRIKK_MAINTAINER_SEED_FILE",
        other_seed.to_str().unwrap(),
    );
    let status = out(&status);
    let lines: Vec<&str> = status.lines().collect();
    let at = lines
        .iter()
        .position(|line| *line == "binding: not-adopted")
        .unwrap_or_else(|| panic!("{status}"));
    assert_eq!(lines[at + 1], format!("adopted here: {adopted}"));
}

/// `#[cfg(unix)]`: every case writes a seed with `key generate --out`, which refuses on Windows (*`--out` does not write a seed to a file on Windows*). **So
/// `key generate --role`, which needs `--out`, cannot be used on Windows yet** (the next test holds that, there).
#[cfg(unix)]
#[test]
fn key_generate_prints_the_next_steps_of_its_role_and_is_unchanged_without_one() {
    let key_home = home("j3d-keygen");
    let repo = support::unique_repo("j3d-keygen-repo");
    let lines_of = |args: &[&str]| -> (i32, Vec<String>) {
        let output = with_home(&repo, &key_home, args);
        (
            output.status.code().unwrap_or(-1),
            out(&output).lines().map(str::to_string).collect(),
        )
    };
    let seed = |name: &str| key_home.join(name).display().to_string();
    // No `--role`: what it always printed.
    let (code, plain) = lines_of(&["key", "generate", "--out", &seed("plain.seed")]);
    assert_eq!(code, 0);
    assert!(plain[0].starts_with("wrote seed to "));
    assert!(plain[1].starts_with("key id: ed25519-"));
    assert!(plain[2].starts_with("public key: "));
    assert_eq!(plain[3], "");
    assert_eq!(plain[4], "next steps:");
    assert!(plain[5].starts_with("  prikk trust maintainer add --key-id "));
    assert!(plain[6].starts_with("  export PRIKK_MAINTAINER_SEED_FILE=\""));
    assert!(plain[7].starts_with("note: the same seed works as an AUTHOR key instead"));
    assert_eq!(plain.len(), 8, "{plain:?}");

    let (_, maintainer) = lines_of(&[
        "key",
        "generate",
        "--out",
        &seed("m.seed"),
        "--role",
        "maintainer",
    ]);
    assert!(
        maintainer
            .iter()
            .any(|l| l.starts_with("  prikk trust maintainer add --key-id "))
    );
    assert!(
        maintainer
            .iter()
            .any(|l| l.starts_with("  export PRIKK_MAINTAINER_SEED_FILE="))
    );
    assert!(
        !maintainer.iter().any(|l| l.contains("AUTHOR")),
        "{maintainer:?}"
    );

    let (_, author) = lines_of(&[
        "key",
        "generate",
        "--out",
        &seed("a.seed"),
        "--role",
        "author",
    ]);
    assert!(
        author
            .iter()
            .any(|l| l.starts_with("  export PRIKK_AUTHOR_SEED_FILE="))
    );
    assert!(author.iter().any(|l| l.contains("needs no trust step")));
    assert!(
        !author.iter().any(|l| l.contains("trust maintainer add")),
        "{author:?}"
    );

    let refused = with_home(&repo, &key_home, &["key", "generate", "--role", "author"]);
    assert_eq!(refused.status.code(), Some(2));
}

#[test]
fn the_author_key_is_printed_per_patch_in_show_status_and_sync_pending() {
    // `show` and `status --format json`, in a repository that authored the patches.
    let repo = support::unique_repo("j3d-author-local");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "gen1");
    let log = parse(&out(&run(&repo, &["log", "--format", "json"])));
    let block = log.get("blocks").as_array()[0]
        .get("block_id")
        .as_str()
        .to_string();
    let shown = out(&run(&repo, &["show", &block]));
    assert!(
        shown
            .lines()
            .any(|l| l.starts_with("author ") && l.contains("(sound), key ")),
        "{shown}"
    );
    let shown_json = parse(&out(&run(&repo, &["show", &block, "--format", "json"])));
    let author = shown_json.get("patches").as_array()[0].get("author");
    assert_eq!(author.get("outcome").as_str(), "sound");
    assert!(
        author.get("key_id").as_str().starts_with("ed25519-")
            || !author.get("key_id").as_str().is_empty()
    );
    std::fs::write(repo.join("b.txt"), b"queued\n").unwrap();
    support::ok(
        &support::commit(&repo, "heads/main", "queued"),
        "queued commit",
    );
    let status = parse(&out(&run(&repo, &["status", "--format", "json"])));
    let queued = status.get("queue").get("patches").as_array();
    assert_eq!(queued[0].get("author").get("outcome").as_str(), "sound");

    // `sync pending`: a delivery accepted by a receiver.
    let sender = sender();
    let receiver = receiver("j3d-author-recv");
    let artifact = build(
        &sender,
        &receiver,
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
        "x.bin",
    );
    support::ok(
        &run(&receiver, &["sync", "accept", artifact.to_str().unwrap()]),
        "accept",
    );
    let pending = parse(&out(&run(
        &receiver,
        &["sync", "pending", "--format", "json"],
    )));
    let patches = pending.get("patches").as_array();
    assert!(!patches.is_empty());
    for patch in patches {
        let author = patch.get("author");
        assert!(["sound", "unverifiable"].contains(&author.get("outcome").as_str()));
        assert!(!author.get("key_id").as_str().is_empty());
    }
    // The text keeps its shipped shape (RFC 172 §9, Amendment 2): the author is in `show <patch>`, not on these lines.
    let first_id = patches[0].get("patch_id").as_str();
    let shown_patch = out(&run(&receiver, &["show", first_id]));
    assert!(
        shown_patch
            .lines()
            .any(|l| l.starts_with("author ") && l.contains("(")),
        "{shown_patch}"
    );
    // With no key material recorded for the key id, `unverifiable`, and it says the id the signature names.
    let layout = prikk_store::RepositoryLayout::open(&receiver).unwrap();
    let _ = std::fs::remove_file(layout.author_key_container_path());
    let unrecorded = parse(&out(&run(
        &receiver,
        &["sync", "pending", "--format", "json"],
    )));
    assert_eq!(
        unrecorded.get("patches").as_array()[0]
            .get("author")
            .get("outcome")
            .as_str(),
        "unverifiable"
    );
}

/// `ref complete --plan-only` needs no seed: a seed path that is a directory does not stop it, it exits 0 and says what the real run needs; the real run refuses.
#[test]
fn ref_complete_plan_only_needs_no_seed_and_the_real_run_still_proves_it() {
    let repo = support::unique_repo("j3d-ref-complete");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "g1");
    // A completable lead: `branch create` ran, and its ref-log record was cut back to the length before it.
    let log_container = repo.join(".prikk/refs/containers/log-a.container");
    let before = std::fs::metadata(&log_container).unwrap().len();
    support::ok(
        &support::branch_create(&repo, "heads/topic", "heads/main"),
        "branch create",
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(&log_container)
        .unwrap()
        .set_len(before)
        .unwrap();
    support::trust_maintainer(&repo);
    let directory = support::unique_repo("j3d-seed-is-a-directory");
    let run_with_directory = |args: &[&str]| {
        support::prikk(&repo)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env("PRIKK_MAINTAINER_SEED_FILE", &directory)
            .args(args)
            .output()
            .unwrap()
    };
    let plan = run_with_directory(&["ref", "complete", "heads/topic", "--plan-only"]);
    assert_eq!(plan.status.code(), Some(0), "{}", text(&plan));
    let planned = out(&plan);
    assert!(
        planned.contains(&format!("completing key: {}", support::MAINTAINER_KEY_ID)),
        "{planned}"
    );
    assert!(
        planned.contains("the real run needs: the maintainer seed at "),
        "{planned}"
    );
    let real = run_with_directory(&["ref", "complete", "heads/topic"]);
    assert_eq!(real.status.code(), Some(1), "{}", text(&real));
}

/// **`sync pending`'s text is the shape promised to planeter on 2026-10-31 (RFC 172 §9, Amendment 2): the header, then exactly one patch id per line, nothing after
/// it.** Their driver diffs the list around a `sync accept`, so no line carries anything but the id. **Red control** (by hand,
/// `.git-exclude/logs/release-0.60.0-prep/red-control-P0-pending-author-on-line.log`): J-3d's `  <id>  author …` line fails it.
#[test]
fn sync_pending_text_is_the_header_then_one_id_per_line() {
    let sender = sender();
    let receiver = receiver("p0-pending-shape");
    let artifact = build(
        &sender,
        &receiver,
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
        "shape.bin",
    );
    support::ok(
        &run(&receiver, &["sync", "accept", artifact.to_str().unwrap()]),
        "accept",
    );
    let text = out(&run(&receiver, &["sync", "pending"]));
    let mut lines = text.lines();
    let header = lines.next().expect("a header");
    let count: usize = header
        .strip_prefix("pending (accepted, unsealed) patches: ")
        .unwrap_or_else(|| panic!("the header: {header}"))
        .parse()
        .unwrap();
    assert!(count > 0, "the fixture has pending patches");
    let rest: Vec<&str> = lines.collect();
    assert_eq!(rest.len(), count, "one line per patch: {text}");
    for line in &rest {
        let id = line
            .strip_prefix("  ")
            .unwrap_or_else(|| panic!("{line:?}"));
        assert!(
            id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "a line is exactly one id: {line:?}"
        );
    }
    let mut sorted = rest.clone();
    sorted.sort_unstable();
    assert_eq!(rest, sorted, "in patch-id order");
}

/// On Windows `key generate --out` refuses (a seed file at inherited permissions is not written), and `--role` needs `--out`: the pair is a refusal there, not a
/// next-steps list. The usage error of `--role` without `--out` is the same on every platform.
#[test]
fn key_generate_role_on_windows_is_the_out_refusal_and_without_out_is_a_usage_error_everywhere() {
    let key_home = home("j3d-keygen-win");
    let repo = support::unique_repo("j3d-keygen-win-repo");
    let without_out = with_home(&repo, &key_home, &["key", "generate", "--role", "author"]);
    assert_eq!(without_out.status.code(), Some(2));
    if cfg!(windows) {
        let seed = key_home.join("w.seed");
        let with_out = with_home(
            &repo,
            &key_home,
            &[
                "key",
                "generate",
                "--out",
                seed.to_str().unwrap(),
                "--role",
                "author",
            ],
        );
        assert_eq!(with_out.status.code(), Some(1));
        assert!(
            text(&with_out).contains("`--out` does not write a seed to a file on Windows"),
            "{}",
            text(&with_out)
        );
        assert!(!seed.exists(), "nothing is written");
    }
}
