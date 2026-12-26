//! 0.71.0 Series 3e: **the temporary a stopped worktree write leaves is judged, listed and named.** A worktree writer names its temporary as a `.prikk` writer does
//! (`<file>.tmp.<pid>.<writer token>.<random>`; the store's own test holds the name), and:
//!
//! * `doctor --remove-stale-temps` (and its `--plan-only`) lists the ones beside a file **the current branch tracks**, and removes one **only when its name proves it was made on this
//!   machine by a pid that is not running**; a live writer's is kept; a 0.63.0 through 0.70.0 leftover (no token) and another machine's are **listed and never removed, `--force`
//!   included**; a temporary beside a file nothing tracks is not listed;
//! * `worktree-status` names an untracked temporary as what it is and says `commit` refuses it, and `commit` refuses it by the same sentence.
//!
//! **Red controls:** the worktree scan removed from the verb (nothing is listed, the removal assertion fails); the unjudgeable guard removed (`--force` removes the old-style one).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

use crate::support;

const RANDOM: &str = "0123456789abcdef0123456789abcdef";

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn token() -> String {
    prikk_store::writer_token_for_test_support().expect("this machine has an identity")
}

fn gone_pid() -> u32 {
    let mut child = Command::new(env!("CARGO_BIN_EXE_prikk"))
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

fn live_child() -> Child {
    Command::new(if cfg!(windows) { "cmd" } else { "sleep" })
        .args(if cfg!(windows) {
            vec!["/c", "ping -n 60 127.0.0.1 > nul"]
        } else {
            vec!["60"]
        })
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

fn repo(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "g1");
    repo
}

fn plant(repo: &Path, name: String) -> PathBuf {
    let path = repo.join(name);
    std::fs::write(&path, b"a copy a stopped write left\n").unwrap();
    path
}

#[test]
fn doctor_lists_a_worktree_leftover_and_removes_only_one_whose_writer_is_proved_gone() {
    let repo = repo("s3e-doctor");
    let token = token();
    let gone = gone_pid();
    let mut live = live_child();
    let stale = plant(&repo, format!("a.txt.tmp.{gone}.{token}.{RANDOM}"));
    let alive = plant(&repo, format!("a.txt.tmp.{}.{token}.{RANDOM}", live.id()));
    let old = plant(&repo, format!("a.txt.tmp.{gone}.{RANDOM}"));
    let elsewhere = plant(&repo, format!("a.txt.tmp.{gone}.ffffffffffffffff.{RANDOM}"));
    let loose = plant(&repo, format!("loose.txt.tmp.{gone}.{token}.{RANDOM}"));
    let before = std::fs::read(repo.join("a.txt")).unwrap();

    let plan = run(&repo, &["doctor", "--remove-stale-temps", "--plan-only"]);
    assert_eq!(plan.status.code(), Some(0), "{}", out(&plan));
    let plan_text = out(&plan);
    assert!(
        plan_text.contains(&format!(
            "a.txt.tmp.{gone}.{token}.{RANDOM}: would be removed"
        )),
        "the plan names the worktree file by its repository path: {plan_text}"
    );
    assert!(
        !plan_text.contains("loose.txt.tmp"),
        "a temporary beside a file nothing tracks is not listed: {plan_text}"
    );
    assert!(stale.exists() && old.exists());

    let real = run(&repo, &["doctor", "--remove-stale-temps", "--force"]);
    assert_eq!(real.status.code(), Some(0), "{}", out(&real));
    let text = out(&real);
    assert!(
        !stale.exists(),
        "a gone writer's temporary is removed: {text}"
    );
    assert!(alive.exists(), "a live writer's temporary is never removed");
    assert!(
        old.exists() && elsewhere.exists(),
        "`--force` does not remove a worktree file whose writer cannot be judged: {text}"
    );
    assert!(
        loose.exists(),
        "a file beside an untracked name is nobody's to remove"
    );
    assert!(
        text.contains(&format!("a.txt.tmp.{gone}.{RANDOM}: kept"))
            && text.contains("its name does not say which machine wrote it"),
        "the old-style leftover is listed and kept, with the reason: {text}"
    );
    assert_eq!(std::fs::read(repo.join("a.txt")).unwrap(), before);
    live.kill().unwrap();
    live.wait().unwrap();
}

#[test]
fn worktree_status_names_a_leftover_and_commit_refuses_it_by_the_same_sentence() {
    let repo = repo("s3e-status");
    let name = format!("a.txt.tmp.{}.{}.{RANDOM}", gone_pid(), token());
    plant(&repo, name.clone());
    let status = run(&repo, &["worktree-status"]);
    let text = out(&status);
    assert!(
        text.contains(&format!(
            "untracked {name} \u{2014} worktree file is not in the baseline: it is a temporary a stopped prikk write left while writing a.txt"
        )),
        "{text}"
    );
    assert!(text.contains("[refused: "), "{text}");
    let commit = support::commit(&repo, "heads/main", "tries");
    assert_eq!(commit.status.code(), Some(1));
    let said = String::from_utf8_lossy(&commit.stderr).to_string();
    let refusal = text
        .split("[refused: ")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("the refusal sentence");
    assert!(
        said.contains(refusal),
        "commit says what the status says: {said} / {refusal}"
    );
}
