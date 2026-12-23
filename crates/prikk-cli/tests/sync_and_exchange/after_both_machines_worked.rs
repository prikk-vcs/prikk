//! 0.70.0, after both machines worked: **the refusal of `sync seal` names a route that works.**
//!
//! Two machines share `heads/main`. Both commit and seal, and each takes the other's claims with `sync`: they are `in-sync`. From then on every later `sync seal` refuses (*claim … builds on
//! block …, which heads/main does not reach*), and its advice ended in `prikk branch create heads/main --from <that-branch>`, which answers *branch heads/main already exists*. The work
//! is not lost: a bundle and a merge, in each direction, brings the two to the same files.
//!
//! | state | the refusal's own commands, run to the end |
//! |---|---|
//! | the target branch **exists here**, and the history the claim was made on is another line of it ([`the_refusal_for_a_branch_that_exists_here_names_a_route_that_ends_in_equal_files`]) | export on the other machine, import and merge here, then the same the other way round: equal files, `in-sync`, `verify` 0 on both |
//! | the target branch **does not exist here**, and no branch here holds the history ([`the_refusal_for_a_branch_that_does_not_exist_here_names_a_carry_that_ends_in_a_sealed_branch`]) | the carry the sentence names, then `branch create`, then the refused `sync seal` again: the claim is sealed, with the sender's files |
//!
//! **Red control:** the old sentence for the first state (the carry ending in `branch create <ref> --from <that-branch>`) fails the first test where it looks for the bundle commands; and, run to its end, it
//! stops at *branch heads/main already exists*.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn scratch(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "both-worked-{tag}-{}.bin",
        support::unique_suffix()
    ))
}

fn with_maintainer(mut command: std::process::Command) -> std::process::Command {
    command
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        );
    command
}

fn run(repo: &Path, args: &[&str]) -> Output {
    with_maintainer(support::prikk(repo))
        .args(args)
        .output()
        .unwrap()
}

/// A repository that trusts the one maintainer key the harness signs with.
/// Its own directory holds the repository as `repo`: the sentences write their files beside the repository (`../branch.bundle`), and two machines must not share that directory.
fn machine(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag).join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

/// One whole `sync` round, as a person types it: `have` where the work is wanted, `build` where it is, `accept` and `seal` where it is wanted. Returns the `seal` output (a refusal is a result).
fn sync_round(from: &Path, to: &Path, tag: &str) -> Output {
    let have = scratch(&format!("{tag}-have"));
    let artifact = scratch(&format!("{tag}-artifact"));
    let claims = scratch(&format!("{tag}-claims"));
    support::ok(
        &run(
            to,
            &[
                "sync",
                "have",
                "heads/main",
                "--output",
                have.to_str().unwrap(),
            ],
        ),
        "sync have",
    );
    support::ok(
        &run(
            from,
            &[
                "sync",
                "build",
                "heads/main",
                "--have",
                have.to_str().unwrap(),
                "--output",
                artifact.to_str().unwrap(),
            ],
        ),
        "sync build",
    );
    support::ok(
        &run(
            to,
            &[
                "sync",
                "accept",
                artifact.to_str().unwrap(),
                "--claims-out",
                claims.to_str().unwrap(),
            ],
        ),
        "sync accept",
    );
    run(
        to,
        &[
            "sync",
            "seal",
            "heads/main",
            "--claims",
            claims.to_str().unwrap(),
        ],
    )
}

/// The state of `arch-sync-k9.sh` S3: both machines hold `a`; each works (`c` there, `e` here), and they exchange both ways by `sync`; then each works again, one at a time (`f` there, `g` here).
fn both_worked() -> (PathBuf, PathBuf) {
    let laptop = machine("bw-laptop");
    let desktop = machine("bw-desktop");
    support::generation(&laptop, "heads/main", "a.txt", b"a\n", "a");
    let bundle = scratch("start");
    support::ok(
        &run(
            &laptop,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    support::ok(
        &run(
            &desktop,
            &[
                "bundle",
                "import",
                "--input",
                bundle.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "bundle import --adopt",
    );
    support::generation(&laptop, "heads/main", "c.txt", b"c\n", "c");
    support::generation(&desktop, "heads/main", "e.txt", b"e\n", "e");
    support::ok(
        &sync_round(&laptop, &desktop, "s2-ld"),
        "sync seal laptop to desktop",
    );
    support::ok(
        &sync_round(&desktop, &laptop, "s2-dl"),
        "sync seal desktop to laptop",
    );
    support::generation(&laptop, "heads/main", "f.txt", b"f\n", "f");
    support::generation(&desktop, "heads/main", "g.txt", b"g\n", "g");
    (laptop, desktop)
}

/// The commands a sentence names: each backticked piece that starts with `prikk `, with the leading `prikk ` taken off, in the order it says them.
fn commands_named(said: &str) -> Vec<Vec<String>> {
    said.split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|piece| piece.strip_prefix("prikk "))
        .map(|command| command.split_whitespace().map(str::to_string).collect())
        .collect()
}

/// A command as the `&str`s `run` takes.
fn words(command: &[String]) -> Vec<&str> {
    command.iter().map(String::as_str).collect()
}

fn files(repo: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(repo)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".prikk")
        .collect();
    found.sort();
    found
}

fn verify_is_zero(repo: &Path, what: &str) {
    let out = run(repo, &["verify"]);
    assert_eq!(out.status.code(), Some(0), "verify {what}: {}", text(&out));
}

/// **The first state.** The refusal names the other machine's export, this machine's import and merge, and says to do the same the other way round; those commands, **run as printed**, take each
/// side to the same files, and `sync compare` says `in-sync`. **Red with the old sentence:** it names no export, and its carry ends in `branch create heads/main --from <that-branch>`.
#[test]
fn the_refusal_for_a_branch_that_exists_here_names_a_route_that_ends_in_equal_files() {
    let (laptop, desktop) = both_worked();
    let refused = sync_round(&laptop, &desktop, "s3");
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("builds on block"), "{said}");
    assert!(
        said.contains("heads/main exists here"),
        "the sentence says the branch exists: {said}"
    );
    assert!(
        !said.contains("prikk branch create heads/main --from"),
        "the dead advice is gone: {said}"
    );
    let commands = commands_named(&said);
    assert_eq!(
        commands
            .iter()
            .map(|c| c[..2].join(" "))
            .collect::<Vec<_>>(),
        ["bundle export", "bundle import", "merge --allow-no-audit"],
        "the three commands, in order: {said}"
    );
    // The way the sentence says it: the other machine exports, this one imports and merges, then the same the other way round, with the second name. **No file is removed:** the
    // files are beside the repositories, and a worktree holds none of them.
    let carry = |from: &Path, to: &Path, file: &str| {
        let named = |command: &Vec<String>| -> Vec<String> {
            command
                .iter()
                .map(|word| word.replace("../branch.bundle", &format!("../{file}")))
                .collect()
        };
        support::ok(
            &run(from, &words(&named(&commands[0]))),
            "the export it names",
        );
        std::fs::copy(from.join("..").join(file), to.join("..").join(file)).unwrap();
        support::ok(
            &run(to, &words(&named(&commands[1]))),
            "the import it names",
        );
        support::ok(&run(to, &words(&named(&commands[2]))), "the merge it names");
    };
    assert!(
        said.contains("`../branch-back.bundle`"),
        "the second name is said: {said}"
    );
    carry(&laptop, &desktop, "branch.bundle");
    carry(&desktop, &laptop, "branch-back.bundle");
    assert_eq!(files(&laptop), files(&desktop), "equal files");
    assert_eq!(
        files(&laptop),
        ["a.txt", "c.txt", "e.txt", "f.txt", "g.txt"],
        "and all the work is there"
    );
    verify_is_zero(&laptop, "on the laptop");
    verify_is_zero(&desktop, "on the desktop");
    let summary = scratch("compare");
    support::ok(
        &run(
            &laptop,
            &["sync", "summary", "--output", summary.to_str().unwrap()],
        ),
        "sync summary",
    );
    let compared = run(
        &desktop,
        &["sync", "compare", "--summary", summary.to_str().unwrap()],
    );
    assert!(
        text(&compared).contains("heads/main in-sync"),
        "{}",
        text(&compared)
    );
    // **Red with the bare names (`branch.bundle` in the worktree):** the next commit records the bundle as a file of the project. New work on each side must be the only thing a patch holds.
    for (repo, file) in [(&laptop, "h.txt"), (&desktop, "i.txt")] {
        std::fs::write(repo.join(file), b"new\n").unwrap();
        let committed = support::commit(repo, "heads/main", "new work");
        support::ok(&committed, "commit new work");
        let said = text(&committed);
        assert!(said.contains(file), "the new file is in the patch: {said}");
        assert!(!said.contains(".bundle"), "no bundle in the patch: {said}");
        assert!(said.contains("operations: 1"), "only the new file: {said}");
        support::ok(&support::seal(repo, "heads/main"), "seal new work");
    }
    assert!(
        laptop.join("../branch.bundle").exists() && desktop.join("../branch-back.bundle").exists(),
        "no file was removed"
    );
}

/// **The second state:** the target branch does not exist here and no branch here holds the history. The sentence's own carry (`sync have`, `sync build`, `sync accept`, `sync seal`, then
/// `branch create <ref> --from <that-branch>`), run as printed with `<that-branch>` = `heads/main`, ends in the sender's `heads/feature`.
#[test]
fn the_refusal_for_a_branch_that_does_not_exist_here_names_a_carry_that_ends_in_a_sealed_branch() {
    let old = machine("bw2-old");
    for i in 1..=3 {
        support::generation(
            &old,
            "heads/main",
            &format!("m{i}.txt"),
            format!("main {i}\n").as_bytes(),
            &format!("main {i}"),
        );
    }
    support::ok(
        &support::branch_create(&old, "heads/feature", "heads/main"),
        "branch create heads/feature",
    );
    support::ok(
        &run(&old, &["branch", "switch", "heads/feature"]),
        "switch to heads/feature",
    );
    support::generation(&old, "heads/feature", "f.txt", b"feature\n", "feature f1");
    // A third repository holds `heads/feature`'s history up to the feature's own commit (as a branch of `heads/main` it took in), so that its have-list leaves only the feature's claim to build.
    let holder = machine("bw2-holder");
    let have_empty = scratch("holder-have-empty");
    let main_artifact = scratch("main-artifact");
    support::ok(
        &run(
            &holder,
            &[
                "sync",
                "have",
                "heads/main",
                "--output",
                have_empty.to_str().unwrap(),
            ],
        ),
        "sync have",
    );
    support::ok(
        &run(
            &old,
            &[
                "sync",
                "build",
                "heads/main",
                "--have",
                have_empty.to_str().unwrap(),
                "--output",
                main_artifact.to_str().unwrap(),
            ],
        ),
        "sync build main",
    );
    let main_claims = scratch("holder-claims");
    support::ok(
        &run(
            &holder,
            &[
                "sync",
                "accept",
                main_artifact.to_str().unwrap(),
                "--claims-out",
                main_claims.to_str().unwrap(),
            ],
        ),
        "sync accept main",
    );
    support::ok(
        &run(
            &holder,
            &[
                "sync",
                "seal",
                "heads/main",
                "--claims",
                main_claims.to_str().unwrap(),
            ],
        ),
        "sync seal main",
    );
    support::ok(
        &support::branch_create(&holder, "heads/feature", "heads/main"),
        "branch create heads/feature",
    );
    let have_main = scratch("have-feature");
    support::ok(
        &run(
            &holder,
            &[
                "sync",
                "have",
                "heads/feature",
                "--output",
                have_main.to_str().unwrap(),
            ],
        ),
        "sync have (holding main as heads/feature)",
    );
    let feature_artifact = scratch("feature-artifact");
    support::ok(
        &run(
            &old,
            &[
                "sync",
                "build",
                "heads/feature",
                "--have",
                have_main.to_str().unwrap(),
                "--output",
                feature_artifact.to_str().unwrap(),
            ],
        ),
        "sync build feature",
    );
    // The receiver has no branch at all, and takes in only the feature's claim.
    let new = machine("bw2-new");
    let claims = scratch("feature-claims");
    support::ok(
        &run(
            &new,
            &[
                "sync",
                "accept",
                feature_artifact.to_str().unwrap(),
                "--claims-out",
                claims.to_str().unwrap(),
            ],
        ),
        "sync accept feature",
    );
    let refused = run(
        &new,
        &[
            "sync",
            "seal",
            "heads/feature",
            "--claims",
            claims.to_str().unwrap(),
        ],
    );
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("is not held on any local branch here"),
        "{said}"
    );
    // The carry, as printed, with `<that-branch>` named `heads/main`; the files are written beside the repository (`../have.bin`), not in it, and carried between the two directories by hand.
    let named = commands_named(&said);
    let (have, build, accept, seal, create) =
        (&named[0], &named[1], &named[2], &named[3], &named[4]);
    let fill = |command: &Vec<String>| -> Vec<String> {
        command
            .iter()
            .map(|word| match word.as_str() {
                "<that-branch>" => "heads/main".to_string(),
                other => other.to_string(),
            })
            .collect()
    };
    let args = |command: Vec<String>| command;
    let go = |repo: &Path, command: Vec<String>| {
        let words: Vec<&str> = command.iter().map(String::as_str).collect();
        let out = run(repo, &words);
        support::ok(&out, &format!("the carry's `prikk {}`", command.join(" ")));
    };
    assert_eq!(&have[..2], ["sync", "have"], "{said}");
    go(&new, args(fill(have)));
    std::fs::copy(new.join("../have.bin"), old.join("../have.bin")).unwrap();
    go(&old, args(fill(build)));
    std::fs::copy(old.join("../art.bin"), new.join("../art.bin")).unwrap();
    go(&new, args(fill(accept)));
    go(&new, args(fill(seal)));
    assert_eq!(&create[..2], ["branch", "create"], "{said}");
    go(&new, args(fill(create)));
    // And the refused command again, which now seals.
    let again = run(
        &new,
        &[
            "sync",
            "seal",
            "heads/feature",
            "--claims",
            claims.to_str().unwrap(),
        ],
    );
    support::ok(&again, "the refused sync seal, again");
    let tree = run(&new, &["tree", "--ref", "heads/feature"]);
    support::ok(&tree, "tree");
    let mut listed: Vec<String> = text(&tree)
        .split_whitespace()
        .filter(|word| word.ends_with(".txt"))
        .map(str::to_string)
        .collect();
    listed.sort();
    assert_eq!(
        listed,
        ["f.txt", "m1.txt", "m2.txt", "m3.txt"],
        "the sender's files"
    );
    verify_is_zero(&new, "on the receiver");
    for name in ["have.bin", "art.bin", "claims.txt"] {
        assert!(
            !new.join(name).exists() && new.parent().unwrap().join(name).exists(),
            "{name} is beside the repository, not in it"
        );
    }
}
