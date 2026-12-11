//! 0.63.0 Series 3b E3, through the compiled binary: **the advice for an unresolvable current-branch pointer is walked to the end.** For every state the table in
//! `0.63.0-series-3b-every-named-way-out-works-handoff-v1.md` lists, in a repository `init` made and one `setup` made: read the advice from `doctor --format json`, see
//! it in `verify` and in `commit`'s refusal, **run exactly the commands it names** (at most three: 0.64.0's repair, then `seal` and the switch), and **`commit` works.** A broken pointer never grants what a whole one
//! refuses: with a branch published, `branch switch heads/main` over the broken pointer refuses.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::v063s2a5_the_trust_anchor::text;
use crate::support;

#[derive(Clone, Copy, Debug)]
pub(super) enum Made {
    ByInit,
    BySetup,
}

const BOTH: [Made; 2] = [Made::ByInit, Made::BySetup];

pub(super) fn pointer(repo: &Path) -> PathBuf {
    repo.join(".prikk/current-branch")
}

pub(super) fn repository(tag: &str, made: Made) -> PathBuf {
    let repo = support::unique_repo(tag);
    match made {
        Made::ByInit => support::init(&repo),
        Made::BySetup => support::ok(
            &support::prikk(&repo).args(["setup", "."]).output().unwrap(),
            "setup",
        ),
    }
    repo
}

/// `prikk` with the keys the repository as it was made can sign with: `init`'s takes the fixed test keys, `setup`'s the ones it adopted.
fn prikk_in(repo: &Path, made: Made) -> std::process::Command {
    let mut command = support::prikk(repo);
    if let Made::ByInit = made {
        support::trust_maintainer(repo);
        command
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(support::AUTHOR_SEED_HEX),
            )
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            );
    }
    command
}

pub(super) fn run(repo: &Path, made: Made, args: &[&str]) -> Output {
    prikk_in(repo, made).args(args).output().unwrap()
}

pub(super) fn write_and_commit(repo: &Path, made: Made, name: &str, extra: &[&str]) -> Output {
    std::fs::write(repo.join(name), name).unwrap();
    let mut args = vec!["commit", "--from-worktree", "-m", name];
    args.extend_from_slice(extra);
    run(repo, made, &args)
}

/// The advice `doctor --format json` carries for the current-branch pointer: the `recommendation` of that issue, read from the text (the sentence holds no quote and
/// no backslash, so it is not escaped; the test crate has no JSON dependency and takes none for this).
pub(super) fn advice(repo: &Path, made: Made) -> String {
    let out = run(repo, made, &["doctor", "--format", "json"]);
    let body = text(&out);
    let at = body
        .find("\"PRIKK-DOCTOR-CURRENT-BRANCH\"")
        .unwrap_or_else(|| panic!("no current-branch issue: {body}"));
    let key = "\"recommendation\": \"";
    let from = at + body[at..].find(key).expect("a recommendation") + key.len();
    let len = body[from..]
        .find('"')
        .expect("the end of the recommendation");
    body[from..from + len].to_string()
}

/// The commands a sentence names: the backtick-quoted spans that start with `prikk `, as argument lists.
pub(super) fn named_commands(sentence: &str) -> Vec<Vec<String>> {
    sentence
        .split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|span| span.strip_prefix("prikk "))
        .map(|span| span.split_whitespace().map(str::to_string).collect())
        .collect()
}

/// Read the advice, see it in `verify` and in `commit`'s refusal, run exactly what it names, and `commit`. Returns the advice. **Its callers' states have nothing
/// published, so none of the three says that `--ref` still works** (release preparation G1).
pub(super) fn walk(repo: &Path, made: Made, what: &str, expect_in_advice: &[&str]) -> String {
    let said = advice(repo, made);
    for needle in expect_in_advice {
        assert!(said.contains(needle), "{what}: {said}");
    }
    let verify = text(&run(repo, made, &["verify"]));
    assert!(verify.contains(&said), "{what}: verify names it\n{verify}");
    assert!(
        !said.contains("still works meanwhile") && !verify.contains("still works meanwhile"),
        "{what}: nothing is published: {said}\n{verify}"
    );
    let refused = write_and_commit(repo, made, "refused.txt", &[]);
    assert_eq!(refused.status.code(), Some(1), "{what}: {}", text(&refused));
    assert!(
        text(&refused).contains(&said),
        "{what}: the refusal names the same way out\n{}",
        text(&refused)
    );
    assert!(
        !text(&refused).contains("still works meanwhile"),
        "{what}: {}",
        text(&refused)
    );
    std::fs::remove_file(repo.join("refused.txt")).unwrap();
    let commands = named_commands(&said);
    assert!(
        !commands.is_empty() && commands.len() <= 3,
        "{what}: one to three commands, not {commands:?}"
    );
    for argv in &commands {
        let args: Vec<&str> = argv.iter().map(String::as_str).collect();
        let out = run(repo, made, &args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{what}: `prikk {}` must work\n{}",
            argv.join(" "),
            text(&out)
        );
    }
    let committed = write_and_commit(repo, made, "after.txt", &[]);
    assert_eq!(
        committed.status.code(),
        Some(0),
        "{what}: commit after the advice: {}",
        text(&committed)
    );
    said
}

const BROKEN: [(&str, &[u8]); 2] = [("empty", b""), ("a missing branch", b"heads/gone\n")];

/// Row 1: nothing published, nothing queued, no marker: the switch to `heads/main`.
#[test]
fn nothing_published_and_nothing_queued() {
    for made in BOTH {
        for (what, held) in BROKEN {
            let repo = repository("s3b-empty", made);
            std::fs::write(pointer(&repo), held).unwrap();
            let said = walk(
                &repo,
                made,
                &format!("{made:?} {what}"),
                &["prikk branch switch heads/main"],
            );
            assert!(!said.contains("branch create"), "{said}");
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// Row 2 (P5): **the warning's own `--ref heads/main` leads here**: a queue owned by `heads/main`, nothing published. The advice is still the switch (the self-switch),
/// and it works.
#[test]
fn a_queue_owned_by_the_default_is_the_self_switch() {
    for made in BOTH {
        for (what, held) in BROKEN {
            let repo = repository("s3b-queue-main", made);
            std::fs::write(pointer(&repo), held).unwrap();
            let first = advice(&repo, made);
            assert!(first.contains("prikk branch switch heads/main"), "{first}");
            // A commit to the default, given explicitly, works over the broken pointer and leads to the same advice.
            let explicit = write_and_commit(&repo, made, "explicit.txt", &["--ref", "heads/main"]);
            assert_eq!(explicit.status.code(), Some(0), "{}", text(&explicit));
            let said = walk(
                &repo,
                made,
                &format!("{made:?} {what} after --ref heads/main"),
                &["prikk branch switch heads/main"],
            );
            assert!(!said.contains("branch create"), "{said}");
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// Row 3 (P4): **a queue owned by another ref, nothing published**: the advice is `seal --ref <owner>`, then the switch to it; both work, and `commit` then works.
#[test]
fn a_queue_owned_by_another_ref_is_sealed_then_switched_to() {
    for made in BOTH {
        for (what, held) in BROKEN {
            let repo = repository("s3b-queue-other", made);
            let queued = write_and_commit(&repo, made, "queued.txt", &["--ref", "heads/x"]);
            assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
            std::fs::write(pointer(&repo), held).unwrap();
            let said = walk(
                &repo,
                made,
                &format!("{made:?} {what}"),
                &["prikk seal", "--ref heads/x", "prikk branch switch heads/x"],
            );
            assert!(!said.contains("branch create"), "{said}");
            assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/x\n");
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// Row 4 (P3): **anything published: the general sentence, and A does not apply.** `branch switch heads/main` over the broken pointer refuses, as it does over a whole
/// one, and writes nothing; switching to the published branch works and `commit` then does too.
#[test]
fn with_a_branch_published_the_switch_to_the_default_is_refused() {
    for made in BOTH {
        for (what, held) in BROKEN {
            let repo = repository("s3b-published", made);
            let queued = write_and_commit(&repo, made, "a.txt", &["--ref", "heads/other"]);
            assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
            support::ok(
                &run(
                    &repo,
                    made,
                    &["seal", "--allow-no-audit", "--ref", "heads/other"],
                ),
                "seal heads/other",
            );
            std::fs::write(pointer(&repo), held).unwrap();
            let said = advice(&repo, made);
            assert!(
                said.contains("prikk branch switch heads/<name>"),
                "{made:?} {what}: {said}"
            );

            let refused = run(&repo, made, &["branch", "switch", "heads/main"]);
            assert_ne!(refused.status.code(), Some(0), "{}", text(&refused));
            assert_eq!(
                std::fs::read(pointer(&repo)).unwrap(),
                held,
                "{made:?} {what}: a broken pointer grants nothing a whole one refuses"
            );
            // `branch switch` takes no `--ref`: the same way out as `doctor`'s, without that clause (release preparation F2).
            let (way, clause) = said
                .split_once("; `--ref` given explicitly")
                .expect("doctor says the clause");
            assert!(!clause.is_empty() && !text(&refused).contains("--ref"));
            assert!(
                text(&refused).contains(way) && !text(&refused).contains("` first"),
                "{made:?} {what}: the refusal names the way out, not `branch create`, which refuses over a broken pointer\n{}",
                text(&refused)
            );

            support::ok(
                &run(&repo, made, &["branch", "switch", "heads/other"]),
                "switch to the published branch",
            );
            let committed = write_and_commit(&repo, made, "after.txt", &[]);
            assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// The general sentence's second half, walked: **where no published branch is open, `branch create heads/<new> --from heads/<name>` makes one to switch to**, and it works
/// over a broken pointer.
#[test]
fn with_every_published_branch_closed_a_new_one_is_made_from_one() {
    for made in BOTH {
        let repo = repository("s3b-all-closed", made);
        let queued = write_and_commit(&repo, made, "a.txt", &["--ref", "heads/other"]);
        assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
        support::ok(
            &run(
                &repo,
                made,
                &["seal", "--allow-no-audit", "--ref", "heads/other"],
            ),
            "seal heads/other",
        );
        std::fs::write(pointer(&repo), b"").unwrap();
        support::ok(
            &run(&repo, made, &["branch", "close", "heads/other"]),
            "close the only published branch",
        );
        let said = advice(&repo, made);
        assert!(
            said.contains("prikk branch create heads/<new> --from heads/<name>"),
            "{made:?}: {said}"
        );
        for args in [
            &["branch", "create", "heads/new", "--from", "heads/other"][..],
            &["branch", "switch", "heads/new"],
        ] {
            support::ok(&run(&repo, made, args), &format!("{made:?} {args:?}"));
        }
        let committed = write_and_commit(&repo, made, "after.txt", &[]);
        assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **Over a whole pointer the `branch create` sentence stays, because there it works**: a branch is published, `heads/main` never was, and following the sentence
/// reaches a working `commit` on it.
#[test]
fn over_a_whole_pointer_the_create_sentence_works() {
    for made in BOTH {
        let repo = repository("s3b-whole", made);
        let queued = write_and_commit(&repo, made, "a.txt", &["--ref", "heads/other"]);
        assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
        support::ok(
            &run(
                &repo,
                made,
                &["seal", "--allow-no-audit", "--ref", "heads/other"],
            ),
            "seal heads/other",
        );
        std::fs::write(pointer(&repo), b"heads/other\n").unwrap();
        let refused = run(&repo, made, &["branch", "switch", "heads/main"]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        assert!(
            text(&refused).contains("run `prikk branch create heads/main` first"),
            "{}",
            text(&refused)
        );
        for args in [
            &["branch", "create", "heads/main"][..],
            &["branch", "switch", "heads/main"],
        ] {
            support::ok(&run(&repo, made, args), &format!("{made:?} {args:?}"));
        }
        let committed = write_and_commit(&repo, made, "after.txt", &[]);
        assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **`run prikk branch create heads/main first` is never reached for the unborn default** where `create` cannot work: nothing published, whatever is queued, over a
/// whole pointer or a broken one, for the switch to `heads/main` and to the ref a queue belongs to.
#[test]
fn the_create_sentence_is_never_reached_while_nothing_is_published() {
    for made in BOTH {
        for queued_for in [None, Some("heads/main"), Some("heads/x")] {
            for held in [None, Some(&b""[..]), Some(b"heads/gone\n")] {
                let repo = repository("s3b-create", made);
                if let Some(owner) = queued_for {
                    let queued = write_and_commit(&repo, made, "q.txt", &["--ref", owner]);
                    assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
                }
                if let Some(held) = held {
                    std::fs::write(pointer(&repo), held).unwrap();
                }
                // `heads/x` is asked only where it owns the queue: another absent target over a whole pointer keeps its old sentence, which
                // `rfc146_unpublished_current_branch_listing`'s control 4 holds (see the report).
                let targets: &[&str] = if queued_for == Some("heads/x") {
                    &["heads/main", "heads/x"]
                } else {
                    &["heads/main"]
                };
                for target in targets.iter().copied() {
                    let out = run(&repo, made, &["branch", "switch", target]);
                    let said = text(&out);
                    assert!(
                        !said.contains("branch create"),
                        "{made:?} queued {queued_for:?} pointer {held:?} switch {target}: {said}"
                    );
                    assert!(
                        !said.contains("switched from heads/main to heads/main"),
                        "{said}"
                    );
                }
                let _ = std::fs::remove_dir_all(repo);
            }
        }
    }
}

/// **The same switch refusals over a healthy pointer** (the unborn `heads/main`, the queue another ref's): `create` cannot work there either, so each names `seal` then
/// the switch, and **following exactly that** reaches a working `commit` -- for the queue's own ref and for a ref that is nowhere.
#[test]
fn over_a_healthy_unborn_default_a_queue_owners_sentence_works() {
    for made in BOTH {
        for target in ["heads/x", "heads/nowhere"] {
            let repo = repository("s3b-healthy-queue", made);
            let queued = write_and_commit(&repo, made, "q.txt", &["--ref", "heads/x"]);
            assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
            let refused = run(&repo, made, &["branch", "switch", target]);
            let said = text(&refused);
            assert_eq!(refused.status.code(), Some(1), "{said}");
            assert!(!said.contains("branch create"), "{made:?} {target}: {said}");
            let commands = named_commands(&said);
            assert_eq!(commands.len(), 2, "{made:?} {target}: {said}");
            for argv in &commands {
                let args: Vec<&str> = argv.iter().map(String::as_str).collect();
                support::ok(&run(&repo, made, &args), &format!("{made:?} {argv:?}"));
            }
            let committed = write_and_commit(&repo, made, "after.txt", &[]);
            assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// **A ref whose own commits are queued, beside a published branch**: `create` refuses a ref the queue owns, so the switch to it names `seal` then the switch, and
/// following that reaches a working `commit` on it.
#[test]
fn beside_a_published_branch_a_switch_to_the_queued_ref_names_seal() {
    for made in BOTH {
        let repo = repository("s3b-published-queue", made);
        let first = write_and_commit(&repo, made, "a.txt", &["--ref", "heads/other"]);
        assert_eq!(first.status.code(), Some(0), "{}", text(&first));
        support::ok(
            &run(
                &repo,
                made,
                &["seal", "--allow-no-audit", "--ref", "heads/other"],
            ),
            "seal heads/other",
        );
        // The published branch's file leaves the worktree first: `commit --ref` for an unborn ref refuses over content that was last written from another branch.
        std::fs::remove_file(repo.join("a.txt")).unwrap();
        let queued = write_and_commit(&repo, made, "q.txt", &["--ref", "heads/x"]);
        assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
        let refused = run(&repo, made, &["branch", "switch", "heads/x"]);
        let said = text(&refused);
        assert_eq!(refused.status.code(), Some(1), "{said}");
        assert!(!said.contains("branch create"), "{made:?}: {said}");
        let commands = named_commands(&said);
        assert_eq!(commands.len(), 2, "{made:?}: {said}");
        for argv in &commands {
            let args: Vec<&str> = argv.iter().map(String::as_str).collect();
            support::ok(&run(&repo, made, &args), &format!("{made:?} {argv:?}"));
        }
        let committed = write_and_commit(&repo, made, "after.txt", &[]);
        assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Row 5: **a switch marker pending: the marker's own way out, unchanged, and only it.** A switch from `heads/other` to `heads/t` stopped at the pointer's write
/// (the worktree already holds `t`'s files, the pointer is empty or names nothing, the marker names `t`): the advice is the switch to `t`, the refusal says it once and
/// names no other way, and running it reaches a working `commit`.
#[test]
fn a_pending_switch_marker_names_only_its_own_way_out() {
    for made in BOTH {
        for (what, held) in BROKEN {
            let repo = repository("s3b-marker", made);
            let queued = write_and_commit(&repo, made, "a.txt", &["--ref", "heads/other"]);
            assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
            for args in [
                &["seal", "--allow-no-audit", "--ref", "heads/other"][..],
                &["branch", "create", "heads/t", "--from", "heads/other"],
            ] {
                support::ok(&run(&repo, made, args), &format!("{made:?} {args:?}"));
            }
            std::fs::write(pointer(&repo), held).unwrap();
            std::fs::write(
                repo.join(".prikk/worktree.marker"),
                b"PRIKK-WORKTREE-DIRTY\ntarget switch heads/t\n",
            )
            .unwrap();
            let refused = text(&write_and_commit(&repo, made, "refused.txt", &[]));
            assert_eq!(
                refused.matches("prikk branch switch").count(),
                1,
                "{made:?} {what}: one way out: {refused}"
            );
            assert!(
                !refused.contains("heads/<name>"),
                "{made:?} {what}: {refused}"
            );
            std::fs::remove_file(repo.join("refused.txt")).unwrap();
            walk(
                &repo,
                made,
                &format!("{made:?} {what}"),
                &[
                    "a branch switch to heads/t was interrupted",
                    "prikk branch switch heads/t",
                ],
            );
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// **Damage keeps its own sentence: no switch is named as its way out.** A healthy pointer over a missing object (the branch's `RefState`), a healthy pointer over a
/// damaged pointer index, and a broken pointer beside a damaged pointer index: the refusal of a reader of the default ref names no `branch switch`.
#[test]
fn damage_under_the_pointer_is_not_answered_with_a_switch() {
    let ref_states = ".prikk/containers/ref-state/a.container";
    let index = ".prikk/refs/containers/pointer-index-a.container";
    for (what, held, damaged) in [
        ("a missing RefState", &b"heads/other\n"[..], ref_states),
        ("a damaged pointer index", b"heads/other\n", index),
        ("a broken pointer and a damaged pointer index", b"", index),
    ] {
        let repo = repository("s3b-damage", Made::ByInit);
        for name in ["a.txt", "b.txt"] {
            let queued = write_and_commit(&repo, Made::ByInit, name, &["--ref", "heads/other"]);
            assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
            support::ok(
                &run(
                    &repo,
                    Made::ByInit,
                    &["seal", "--allow-no-audit", "--ref", "heads/other"],
                ),
                "seal heads/other",
            );
        }
        std::fs::write(pointer(&repo), held).unwrap();
        let path = repo.join(damaged);
        let mut bytes = std::fs::read(&path).unwrap();
        if damaged == ref_states {
            bytes.clear();
        } else {
            bytes[40] ^= 0xff;
        }
        std::fs::write(&path, bytes).unwrap();
        let refused = run(&repo, Made::ByInit, &["log"]);
        let said = text(&refused);
        assert_eq!(refused.status.code(), Some(1), "{what}: {said}");
        assert!(!said.contains("branch switch"), "{what}: {said}");
        // Where the pointer is the refusal and the state beside it cannot be read, the CLI has no way out to say: the store's words stay.
        if held.is_empty() {
            assert!(
                said.contains("`prikk doctor` names the way out"),
                "{what}: {said}"
            );
        }
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **The readers' refusal names the way out** (E2): `commit`, and a reader of the default ref, over each unresolvable pointer, name something to type -- the same sentence
/// `doctor` prints.
#[test]
fn every_reader_of_the_default_ref_names_the_way_out() {
    let repo = repository("s3b-readers", Made::ByInit);
    std::fs::write(pointer(&repo), b"").unwrap();
    let said = advice(&repo, Made::ByInit);
    for args in [
        &["worktree-status"][..],
        &["log"],
        &["commit", "--from-worktree", "-m", "m"],
    ] {
        let out = run(&repo, Made::ByInit, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
        assert!(
            text(&out).contains(&said),
            "{args:?} names the way out\n{}",
            text(&out)
        );
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// 0.63.0 Series 3c G2, row 1: **a branch published, the current branch (`heads/main`) unborn, the pointer whole.** `create` without `--from` refuses there, so the switch
/// to an absent ref names the `--from` form; followed from `commit --ref`'s own advice, with the placeholder filled by the published branch, it reaches a working `commit`.
#[test]
fn under_an_unpublished_current_branch_the_create_form_with_from_works() {
    for made in BOTH {
        let repo = repository("s3c-from", made);
        let queued = write_and_commit(&repo, made, "a.txt", &["--ref", "heads/other"]);
        assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
        support::ok(
            &run(
                &repo,
                made,
                &["seal", "--allow-no-audit", "--ref", "heads/other"],
            ),
            "seal heads/other",
        );
        let first = text(&write_and_commit(
            &repo,
            made,
            "x.txt",
            &["--ref", "heads/x"],
        ));
        // 0.67.0 Series 3 A5: the commit names what the switch's own refusal names (the `--from` form here), then the switch.
        assert_eq!(
            named_commands(&first).first(),
            Some(&vec![
                "branch".to_string(),
                "create".to_string(),
                "heads/x".to_string(),
                "--from".to_string(),
                "heads/<name>".to_string()
            ]),
            "{made:?}: {first}"
        );
        std::fs::remove_file(repo.join("x.txt")).unwrap();
        let switched = run(&repo, made, &["branch", "switch", "heads/x"]);
        let said = text(&switched);
        assert_eq!(switched.status.code(), Some(1), "{made:?}: {said}");
        assert_eq!(
            named_commands(&said),
            [["branch", "create", "heads/x", "--from", "heads/<name>"]],
            "{made:?}: {said}"
        );
        for args in [
            &["branch", "create", "heads/x", "--from", "heads/other"][..],
            &["branch", "switch", "heads/x"],
        ] {
            support::ok(&run(&repo, made, args), &format!("{made:?} {args:?}"));
        }
        let committed = write_and_commit(&repo, made, "after.txt", &[]);
        assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Row 2: **nothing published, the pointer whole.** No `branch create` works, so the switch to an absent ref names no command, and the current branch is still one to
/// commit on. Row 3, the same under the marker an interrupted publication leaves: the marker's own way out (in `commit`'s refusal) still works.
#[test]
fn with_nothing_published_the_switch_to_an_absent_ref_names_no_create() {
    for made in BOTH {
        for interrupted in [false, true] {
            let repo = repository("s3c-nothing", made);
            if interrupted {
                std::fs::write(
                    repo.join(".prikk/worktree.marker"),
                    b"PRIKK-WORKTREE-DIRTY\ntarget switch heads/main\n",
                )
                .unwrap();
            }
            let refused = run(&repo, made, &["branch", "switch", "heads/nowhere"]);
            let said = text(&refused);
            assert_eq!(refused.status.code(), Some(1), "{made:?}: {said}");
            if interrupted {
                // 0.63.0 Series 3f: a stopped run of another ref is finished first, and that is the one command named.
                assert!(
                    said.contains("a switch of heads/main stopped part-way"),
                    "{made:?}: {said}"
                );
                assert_eq!(
                    named_commands(&said),
                    [["branch", "switch", "heads/main"]],
                    "{made:?}: {said}"
                );
            } else {
                assert!(
                    said.contains(
                        "heads/nowhere does not exist, and nothing is published to create it from"
                    ),
                    "{made:?}: {said}"
                );
                assert!(named_commands(&said).is_empty(), "{made:?}: {said}");
            }
            if interrupted {
                let held = text(&write_and_commit(&repo, made, "held.txt", &[]));
                std::fs::remove_file(repo.join("held.txt")).unwrap();
                for argv in named_commands(&held) {
                    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
                    support::ok(&run(&repo, made, &args), &format!("{made:?} {argv:?}"));
                }
            }
            let committed = write_and_commit(&repo, made, "after.txt", &[]);
            assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// 0.63.0 Series 3c G3: **one way out per refusal.** Over each of the pointer's three refusals, where the CLI can say the way out it takes the place of the store's
/// "`prikk doctor` names the way out": `commit`'s refusal and `verify`'s warning hold the way out once and no pointer to `doctor`.
#[test]
fn a_refusal_holds_exactly_one_way_out() {
    let repo = repository("s3c-one-way", Made::ByInit);
    for args in [
        &["branch", "create", "heads/old"][..],
        &["branch", "close", "heads/old"],
    ] {
        if args[1] == "create" {
            let queued = write_and_commit(&repo, Made::ByInit, "a.txt", &[]);
            assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
            support::ok(
                &run(&repo, Made::ByInit, &["seal", "--allow-no-audit"]),
                "seal",
            );
        }
        support::ok(&run(&repo, Made::ByInit, args), &format!("{args:?}"));
    }
    for (what, held) in [
        ("malformed", &b""[..]),
        ("absent", b"heads/gone\n"),
        ("closed", b"heads/old\n"),
    ] {
        std::fs::write(pointer(&repo), held).unwrap();
        let way = advice(&repo, Made::ByInit);
        for args in [&["commit", "--from-worktree", "-m", "m"][..], &["verify"]] {
            let said = text(&run(&repo, Made::ByInit, args));
            // 0.65.0 Series 3c, W1: a **writer** onto the closed current branch (`commit`) ends its route before the reader's last clause, which would invite `--ref` onto
            // the branch it just refused; the way out is otherwise the same words, held once.
            // 0.67.0 fix round 1 F1: the reports' way out of a closed current branch is the switch or the reopen (every command reads it); the writer's
            // refusal names the reopen in its own sentence and then the general way to another branch.
            let way_here = match (what, args[0]) {
                ("closed", "commit") => {
                    "run `prikk branch switch heads/<name>` to a branch that exists and is open; where none is, `prikk branch create heads/<new> --from heads/<name>` makes one to switch to"
                }
                _ => &way,
            };
            assert_eq!(said.matches(way_here).count(), 1, "{what} {args:?}: {said}");
            assert!(
                !said.contains("names the way out"),
                "{what} {args:?}: a second way-out clause: {said}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// 0.63.0 Series 3d H3: `doctor` does not send its reader to `doctor`; its recommendation follows the message.
#[test]
fn doctors_own_message_does_not_name_doctor() {
    for broken in ["", "heads/gone\n"] {
        let repo = repository("s3d-doctor-itself", Made::ByInit);
        std::fs::write(pointer(&repo), broken).unwrap();
        for args in [&["doctor"][..], &["doctor", "--format", "json"]] {
            let said = text(&run(&repo, Made::ByInit, args));
            assert!(
                said.contains("PRIKK-DOCTOR-CURRENT-BRANCH"),
                "{broken:?}: {said}"
            );
            assert!(
                said.contains("prikk branch switch heads/main"),
                "{broken:?}: {said}"
            );
            assert!(
                !said.contains("names the way out"),
                "{broken:?} {args:?}: {said}"
            );
        }
        let _ = std::fs::remove_dir_all(repo);
    }
}
