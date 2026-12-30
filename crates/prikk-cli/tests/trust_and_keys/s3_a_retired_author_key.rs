//! 0.72.0 Series 3 (RFC 175 §3): **an AUTHOR key can be retired** (`prikk trust author retire --key-id ID`), through the compiled binary.
//!
//! The controls (each can fail: the comment on each says what its failing looks like):
//! * format 12 is made only by `format upgrade --to 12`; before it every part of the command refuses and writes nothing;
//! * the thief's patch is `sound` before, `retired` after, whether it was accepted before the retirement or after, and whether a colleague sealed it later;
//! * the user's own work stays `sound`: on a branch, on a closed branch, under a tag; and a patch that was on no branch reads `retired` after it is sealed;
//! * a retired key signs nothing: `commit` and `rollback-draft` refuse, the repository is byte for byte as it was, and the steps the sentence prints end in a new commit.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn text_of(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// One person's repository, with the keys `setup` made in its own config home.
struct Actor {
    dir: PathBuf,
    /// A stolen seed signing under another id: `PRIKK_AUTHOR_SEED_FILE` and `PRIKK_AUTHOR_KEY_ID` for every command of this actor.
    signs_as: Option<(PathBuf, String)>,
}

impl Actor {
    fn new(tag: &str) -> Self {
        let dir = support::unique_repo(tag);
        Self {
            dir,
            signs_as: None,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = support::prikk(&self.dir);
        if let Some((seed, id)) = &self.signs_as {
            command
                .env("PRIKK_AUTHOR_SEED_FILE", seed)
                .env("PRIKK_AUTHOR_KEY_ID", id);
        }
        command.args(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        support::ok(&output, &args.join(" "));
        text_of(&output)
    }

    fn refused(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{args:?} should be refused: {}",
            text_of(&output)
        );
        text_of(&output)
    }

    /// `setup` (keys, adoption of its own maintainer key), then format 12 where `twelve`.
    fn start(&self, twelve: bool) {
        self.ok(&["setup", "."]);
        if twelve {
            self.ok(&["format", "upgrade", "--to", "12"]);
        }
    }

    fn work(&self, file: &str) {
        std::fs::write(self.dir.join(file), format!("{file}\n")).unwrap();
        self.ok(&["commit", "--from-worktree", "-m", file]);
    }

    fn work_on(&self, branch: &str, file: &str) {
        self.ok(&["branch", "switch", branch]);
        std::fs::write(self.dir.join(file), format!("{file}\n")).unwrap();
        self.ok(&["commit", "--from-worktree", "--ref", branch, "-m", file]);
    }

    fn seal(&self, branch: &str) {
        self.ok(&["seal", "--allow-no-audit", "--ref", branch]);
    }

    fn author_key_id(&self) -> String {
        field(&self.ok(&["key", "status", "--role", "author"]), "key id: ")
    }

    fn maintainer_key_id(&self) -> String {
        field(
            &self.ok(&["key", "status", "--role", "maintainer"]),
            "key id: ",
        )
    }

    fn maintainer_public_key(&self) -> String {
        field(
            &self.ok(&["key", "status", "--role", "maintainer"]),
            "public key: ",
        )
    }

    fn trusts(&self, other: &Actor) {
        self.ok(&[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &other.maintainer_key_id(),
            "--public-key",
            &other.maintainer_public_key(),
        ]);
    }

    fn key_dir(&self) -> PathBuf {
        support::isolated_key_dir(&self.dir)
    }

    fn format_marker(&self) -> Vec<u8> {
        std::fs::read(self.dir.join(".prikk/FORMAT")).unwrap()
    }

    /// The block ids of `heads/main`, newest first.
    fn tip(&self, reference: &str) -> String {
        let log = self.ok(&["log", "--ref", reference]);
        log.split_whitespace()
            .find(|word| word.len() == 64 && word.chars().all(|c| c.is_ascii_hexdigit()))
            .unwrap()
            .to_string()
    }
}

/// The value after `prefix` on the line that starts with it (the first word).
fn field(text: &str, prefix: &str) -> String {
    text.lines()
        .find_map(|line| line.strip_prefix(prefix))
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no `{prefix}` line in {text}"))
        .to_string()
}

/// A person with `work` sealed on `heads/main`; the user's keys are the ones `setup` made.
fn the_user(tag: &str, twelve: bool) -> Actor {
    let user = Actor::new(tag);
    support::init(&user.dir);
    user.start(twelve);
    user.work("mine.txt");
    user.seal("heads/main");
    user
}

/// A thief: its own repository and maintainer key, **with the user's author key** (the stolen seed and its id file), who adds a patch of its own on top of the user's history.
fn a_thief(user: &Actor, tag: &str, file: &str) -> Actor {
    someone_building_on(user, tag, file, Some(None))
}

/// The same seed under **another id** (`author.key-id` rewritten): the id is a label, the key is what is stolen.
fn a_thief_under_another_id(user: &Actor, tag: &str, file: &str, id: &str) -> Actor {
    someone_building_on(user, tag, file, Some(Some(id)))
}

/// A colleague with a key of their own (the laptop), building on the user's history.
fn a_colleague(user: &Actor, tag: &str, file: &str) -> Actor {
    someone_building_on(user, tag, file, None)
}

/// `steal`: `None` keeps the colleague's own keys; `Some(None)` copies the user's seed and id file; `Some(Some(id))` copies the seed and writes `id` as its id.
fn someone_building_on(user: &Actor, tag: &str, file: &str, steal: Option<Option<&str>>) -> Actor {
    let mut thief = Actor::new(tag);
    support::init(&thief.dir);
    thief.ok(&["setup", "."]);
    match steal {
        None => {}
        Some(None) => {
            for name in ["author.seed", "author.key-id"] {
                std::fs::copy(user.key_dir().join(name), thief.key_dir().join(name)).unwrap();
            }
        }
        Some(Some(id)) => {
            // The seed in a file of its own, and the id by the variable: the seed's public key is the user's, the id is another word.
            let seed = thief.key_dir().join("stolen.seed");
            std::fs::copy(user.key_dir().join("author.seed"), &seed).unwrap();
            thief.signs_as = Some((seed, id.to_string()));
        }
    }
    // The thief holds what the user holds, to build on it: a bundle of the user's branch.
    thief.trusts(user);
    user.trusts(&thief);
    let bundle = std::env::temp_dir().join(format!(
        "prikk-s3-{tag}-{}.bundle",
        support::unique_suffix()
    ));
    user.ok(&[
        "bundle",
        "export",
        "--ref",
        "heads/main",
        "--output",
        &bundle.display().to_string(),
    ]);
    thief.ok(&[
        "bundle",
        "import",
        "--input",
        &bundle.display().to_string(),
        "--adopt",
    ]);
    thief.work(file);
    thief.seal("heads/main");
    thief
}

/// What the thief sends: an artifact of its newest block, for what `user` holds.
fn artifact(user: &Actor, thief: &Actor, name: &str) -> PathBuf {
    let have =
        std::env::temp_dir().join(format!("prikk-s3-have-{name}-{}", support::unique_suffix()));
    let out =
        std::env::temp_dir().join(format!("prikk-s3-art-{name}-{}", support::unique_suffix()));
    user.ok(&[
        "sync",
        "have",
        "heads/main",
        "--output",
        &have.display().to_string(),
    ]);
    thief.ok(&[
        "sync",
        "build",
        "heads/main",
        "--have",
        &have.display().to_string(),
        "--output",
        &out.display().to_string(),
    ]);
    out
}

fn accept(user: &Actor, artifact: &Path) {
    user.ok(&["sync", "accept", &artifact.display().to_string()]);
}

fn pending(user: &Actor) -> Vec<String> {
    user.ok(&["sync", "pending"])
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .map(str::to_string)
        .collect()
}

/// The outcome word `show <id>` prints for the patch's author: `sound`, `retired`, …
fn outcome_of(user: &Actor, patch_or_block: &str) -> Vec<String> {
    user.ok(&["show", patch_or_block])
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("author ")?;
            let open = rest.find('(')?;
            let close = rest.find(')')?;
            Some(rest[open + 1..close].to_string())
        })
        .collect()
}

fn pending_outcome_json(user: &Actor) -> Vec<String> {
    let json = user.ok(&["sync", "pending", "--format", "json"]);
    json.split("\"author\": {\"outcome\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_string)
        .collect()
}

// ---- format 12 ------------------------------------------------------------------------------

/// **`init` makes 10 and only `format upgrade --to 12` makes 12; the command refuses before then, naming the step and what it does to an older prikk, and writes nothing.** Fails if
/// `init` made 12, if the command wrote a record at format 10, or if the sentence named no step.
#[test]
fn the_command_needs_format_12_and_says_what_the_step_does() {
    let user = the_user("s3-needs-12", false);
    assert_eq!(user.format_marker(), b"10\n");
    let key = user.author_key_id();
    let before = support::store_bytes(&user.dir);
    for args in [
        vec!["trust", "author", "retire", "--key-id", &key],
        vec!["trust", "author", "retire", "--key-id", &key, "--plan-only"],
    ] {
        let said = user.refused(&args);
        assert!(
            said.contains("needs repository format 12")
                && said.contains("prikk format upgrade --to 12"),
            "{said}"
        );
        assert!(
            said.contains(
                "Every program that opens this repository with a prikk older than 0.72.0 is refused"
            ) && said.contains("no way back"),
            "{said}"
        );
        assert_eq!(
            support::store_bytes(&user.dir),
            before,
            "{args:?} wrote nothing"
        );
    }
}

/// `format upgrade --to 12` moves 10 to 12, says that **every** program with an older prikk is refused and that there is no way back, and is idempotent; 11 moves to 12, and a plain
/// `format upgrade` or `--to 11` of a 12 leaves it. Fails on a marker other than `12\n`, a missing sentence, or a repeat that writes.
#[test]
fn format_upgrade_to_12_says_what_it_does_to_older_programs_and_repeats_as_nothing() {
    let user = the_user("s3-upgrade", false);
    let said = user.ok(&["format", "upgrade", "--to", "12"]);
    assert_eq!(user.format_marker(), b"12\n");
    assert!(said.contains("upgraded from 10 to 12"), "{said}");
    assert!(
        said.contains("Every program that opens this repository with a prikk older than 0.72.0 is refused from now on")
            && said.contains("unsupported format version: 12")
            && said.contains("there is no downgrade"),
        "{said}"
    );
    support::ok(&support::verify(&user.dir), "verify at 12");
    let before = support::store_bytes(&user.dir);
    for args in [
        vec!["format", "upgrade", "--to", "12"],
        vec!["format", "upgrade"],
        vec!["format", "upgrade", "--to", "11"],
    ] {
        let said = user.ok(&args);
        assert!(
            said.contains("already 12; nothing changed"),
            "{args:?}: {said}"
        );
    }
    assert_eq!(
        support::store_bytes(&user.dir),
        before,
        "a repeat writes nothing"
    );

    let eleven = the_user("s3-upgrade-11", false);
    eleven.ok(&["format", "upgrade", "--to", "11"]);
    assert_eq!(eleven.format_marker(), b"11\n");
    assert!(
        eleven
            .ok(&["format", "upgrade", "--to", "12"])
            .contains("upgraded from 11 to 12")
    );
    assert_eq!(eleven.format_marker(), b"12\n");

    let output = user.run(&["format", "upgrade", "--to", "13"]);
    assert_eq!(output.status.code(), Some(2), "{}", text_of(&output));
    let said = text_of(&output);
    assert!(
        said.contains("takes 11") && said.contains("or 12"),
        "{said}"
    );
}

/// **A fresh `init` is 10**; every other state is a command's work (`init --repository-format 12` is refused).
#[test]
fn init_does_not_make_12() {
    let dir = support::unique_repo("s3-init");
    support::init(&dir);
    assert_eq!(std::fs::read(dir.join(".prikk/FORMAT")).unwrap(), b"10\n");
    let other = support::unique_repo("s3-init-12");
    let output = support::prikk(&other)
        .args(["init", "--repository-format", "12"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text_of(&output));
}

// ---- the thief ---------------------------------------------------------------------------------

/// **The thief's work is `sound` before the retirement and `retired` after it, in `show` and in `sync pending`, whether it was accepted before or after it, and a patch a colleague
/// sealed later still reads `retired`.** `plan-only` writes nothing. Fails if `retired` is not shown, if work accepted after the retirement is `sound`, or if sealing it made it
/// `sound` again.
#[test]
fn the_thieves_work_reads_retired_before_and_after_it_is_sealed() {
    let user = the_user("s3-thief", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "s3-thief-t", "stolen-1.txt");
    let first = artifact(&user, &thief, "one");
    accept(&user, &first);
    let ids = pending(&user);
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert_eq!(
        outcome_of(&user, &ids[0]),
        vec!["sound"],
        "before the retirement"
    );
    assert_eq!(pending_outcome_json(&user), vec!["sound"]);

    let before = support::store_bytes(&user.dir);
    let plan = user.ok(&["trust", "author", "retire", "--key-id", &key, "--plan-only"]);
    assert_eq!(
        support::store_bytes(&user.dir),
        before,
        "--plan-only writes nothing"
    );
    assert!(
        plan.contains("will read retired: 1 patch(es)")
            && plan.contains("0 queued, 1 pending, 0 received"),
        "{plan}"
    );
    assert!(
        plan.contains("stays sound: 1 patch(es) already on a local branch (heads/main)"),
        "{plan}"
    );

    let done = user.ok(&[
        "trust",
        "author",
        "retire",
        "--key-id",
        &key,
        "--reason",
        "stolen laptop",
    ]);
    assert!(
        done.contains("now read retired: 1 patch(es)") && !done.contains("to keep"),
        "{done}"
    );
    assert_eq!(
        outcome_of(&user, &ids[0]),
        vec!["retired"],
        "after the retirement"
    );
    assert_eq!(pending_outcome_json(&user), vec!["retired"]);

    // The thief sends a second thing after the retirement: it is retired on arrival.
    thief.work("stolen-2.txt");
    thief.seal("heads/main");
    let second = artifact(&user, &thief, "two");
    // `sync accept` itself says `retired` in its JSON (the patch it accepts is on no branch here).
    let accepted = user.ok(&[
        "sync",
        "accept",
        &second.display().to_string(),
        "--format",
        "json",
    ]);
    assert!(
        accepted.contains("\"outcome\": \"retired\""),
        "sync accept after the retirement: {accepted}"
    );
    let both = pending(&user);
    assert_eq!(both.len(), 2, "{both:?}");
    for id in &both {
        assert_eq!(outcome_of(&user, id), vec!["retired"], "{id}");
    }
    assert_eq!(pending_outcome_json(&user), vec!["retired", "retired"]);

    // A colleague seals the pending work: it is on a branch now, and still reads `retired`, because it was on none when the key was retired.
    let claims = user.ok(&["sync", "pending", "--format", "json"]);
    let claim_ids: Vec<String> = claims
        .split("\"claim_id\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_string)
        .collect();
    assert_eq!(claim_ids.len(), 2, "{claims}");
    // The order the history needs is the one the refusal names, whichever the list printed first: two passes seal both.
    for _ in 0..2 {
        for claim in &claim_ids {
            let _ = user.run(&["sync", "seal", "heads/main", "--claim", claim]);
        }
    }
    assert!(pending(&user).is_empty(), "both claims are sealed");
    for id in &both {
        assert_eq!(
            outcome_of(&user, id),
            vec!["retired"],
            "{id}: on a branch now, and still `retired`, because it was on none when the key was retired"
        );
    }
    support::ok(
        &support::verify(&user.dir),
        "verify prints nothing for `retired` and exits 0",
    );
}

/// **Nothing is retired twice and nothing is un-retired**: a repeat is *nothing to do*, exit 0, writing nothing; an id nobody recorded is refused before any write.
#[test]
fn a_repeat_is_nothing_to_do_and_an_unknown_id_is_refused() {
    let user = the_user("s3-repeat", true);
    let key = user.author_key_id();
    user.ok(&[
        "trust",
        "author",
        "retire",
        "--key-id",
        &key,
        "--reason",
        "lost-the-laptop",
    ]);
    let before = support::store_bytes(&user.dir);
    let said = user.ok(&["trust", "author", "retire", "--key-id", &key]);
    assert!(
        said.contains("nothing to do") && said.contains("no un-retire"),
        "{said}"
    );
    assert_eq!(support::store_bytes(&user.dir), before);
    let said = user.refused(&[
        "trust",
        "author",
        "retire",
        "--key-id",
        "nobody-recorded-this",
    ]);
    assert!(
        said.contains("no AUTHOR key nobody-recorded-this is recorded")
            && said.contains("trust author list"),
        "{said}"
    );
    assert_eq!(support::store_bytes(&user.dir), before);
    // The reason is in the chain view (the record), text and JSON.
    let chain = user.ok(&["trust", "maintainer", "list"]);
    assert!(
        chain.contains("retire-author") && chain.contains("(reason: lost-the-laptop)"),
        "{chain}"
    );
    let listed = user.ok(&["trust", "author", "list"]);
    assert!(
        listed.contains(&key) && listed.contains("(retired)"),
        "{listed}"
    );
    let json = user.ok(&["trust", "author", "list", "--format", "json"]);
    assert!(json.contains("\"retired\": true"), "{json}");
    let status = user.ok(&["key", "status", "--role", "author"]);
    assert!(status.contains("retired: yes"), "{status}");
}

// ---- the user's own work ---------------------------------------------------------------------

/// **Work already on a branch stays `sound`: on the current branch, on another, on a closed one, and under a tag; and a patch that was on no branch reads `retired` after it is
/// sealed.** Fails if any of the first four reads `retired` (the point must take every local ref, closed ones and tags included), or if the last reads `sound`.
#[test]
fn work_on_any_local_branch_stays_sound_and_work_on_none_does_not() {
    let user = the_user("s3-own", true);
    // another branch, a closed branch and a tag, each with work of its own, all sealed before the retirement
    user.ok(&["branch", "create", "heads/work", "--from", "heads/main"]);
    user.work_on("heads/work", "on-work.txt");
    user.seal("heads/work");
    user.ok(&["branch", "create", "heads/old", "--from", "heads/main"]);
    user.work_on("heads/old", "on-old.txt");
    user.seal("heads/old");
    let old_tip = user.tip("heads/old");
    user.ok(&["branch", "close", "heads/old"]);
    let main_tip = user.tip("heads/main");
    user.ok(&["tag", "create", "tags/v1", "--target", &main_tip]);
    let work_tip = user.tip("heads/work");

    // main moves on, so that `work` can be merged into it later
    user.work_on("heads/main", "on-main.txt");
    user.seal("heads/main");
    let main_tip = user.tip("heads/main");
    user.ok(&["tag", "create", "tags/v2", "--target", &main_tip]);

    // queued (not sealed) work of the user's own, which the plan counts
    user.ok(&["branch", "create", "heads/later", "--from", "heads/main"]);
    user.work_on("heads/later", "queued.txt");

    let key = user.author_key_id();
    let done = user.ok(&["trust", "author", "retire", "--key-id", &key]);
    assert!(done.contains("1 queued, 0 pending, 0 received"), "{done}");
    assert!(
        done.contains("heads/old") && done.contains("tags/v1"),
        "the point names every local ref, a closed one and a tag included: {done}"
    );

    for (what, block) in [
        ("main", &main_tip),
        ("work", &work_tip),
        ("closed branch", &old_tip),
    ] {
        let words = outcome_of(&user, block);
        assert!(!words.is_empty(), "{what}: `show` names authors");
        assert!(
            words.iter().all(|word| word == "sound"),
            "{what}: {words:?}"
        );
    }

    // work on a branch is `sound` when a merge later names it in a new block, too
    user.ok(&[
        "merge",
        "--allow-no-audit",
        "--into",
        "heads/main",
        "--from",
        "heads/work",
    ]);
    let merged_tip = user.tip("heads/main");
    let words = outcome_of(&user, &merged_tip);
    assert!(
        words.iter().all(|word| word == "sound"),
        "a branch merged after the retirement: {words:?}"
    );

    // the queued patch reads `retired`; sealing it afterwards does not make it `sound`
    let status = user.ok(&["status", "--format", "json"]);
    assert!(status.contains("\"outcome\": \"retired\""), "{status}");
    user.seal("heads/later");
    let later_tip = user.tip("heads/later");
    let words = outcome_of(&user, &later_tip);
    assert!(
        words.iter().any(|word| word == "retired"),
        "work that was on no branch when the key was retired reads `retired` once it is sealed: {words:?}"
    );
}

/// The two paths and the command a refusal of a retired key prints: `to use a new key: move <seed> and <key id file> out of that folder, then run <the route of this platform>` (`prikk_store::new_key_command_at`).
struct PrintedSteps {
    seed: String,
    key_id_file: String,
    command: Vec<String>,
}

impl PrintedSteps {
    fn read(said: &str) -> Self {
        let unquote = |text: &str| text.trim().trim_matches('"').to_string();
        let moved = said
            .split("move ")
            .nth(1)
            .and_then(|rest| rest.split(" out of that folder").next())
            .unwrap_or_else(|| panic!("no `move … out of that folder` in {said}"));
        let (seed, key_id_file) = moved
            .split_once(" and ")
            .unwrap_or_else(|| panic!("two paths in {moved}"));
        let typed = said
            .split("then run `prikk ")
            .nth(1)
            .and_then(|rest| rest.split('`').next())
            .unwrap_or_else(|| panic!("no command in {said}"));
        // Unix: `key generate --out <seed>` (the path may be quoted). Windows: `key generate` alone (`--out` refuses there), and the sentence says where to save what it prints.
        let command: Vec<String> = match typed.split_once(" --out ") {
            Some((head, out)) => {
                let mut command: Vec<String> =
                    head.split_whitespace().map(str::to_string).collect();
                command.push("--out".to_string());
                command.push(unquote(out));
                command
            }
            None => typed.split_whitespace().map(str::to_string).collect(),
        };
        Self {
            seed: unquote(seed),
            key_id_file: unquote(key_id_file),
            command,
        }
    }
}

// ---- a retired key signs nothing ------------------------------------------------------------------

/// **`commit` and `rollback-draft` refuse a retired key before the first write, the repository is byte for byte as it was, and the steps the sentence prints end in a commit.** Fails
/// if either command wrote anything, if the sentence names no path, or if the printed steps (moved by hand, then the new-key route of the platform) do not end in a new commit.
#[test]
fn a_retired_key_signs_nothing_and_the_printed_steps_end_in_a_commit() {
    let user = the_user("s3-signs-nothing", true);
    let key = user.author_key_id();
    user.ok(&["trust", "author", "retire", "--key-id", &key]);

    std::fs::write(user.dir.join("next.txt"), "next\n").unwrap();
    let before = support::store_bytes(&user.dir);
    let said = user.refused(&["commit", "--from-worktree", "-m", "next"]);
    assert_eq!(
        support::store_bytes(&user.dir),
        before,
        "commit wrote nothing"
    );
    assert!(
        said.contains("was retired in this repository")
            && said.contains("commit will not sign with it"),
        "{said}"
    );
    let draft = user.refused(&["rollback-draft", "--append-inverse", "-m", "undo"]);
    assert_eq!(
        support::store_bytes(&user.dir),
        before,
        "rollback-draft wrote nothing"
    );
    assert!(
        draft.contains("rollback-draft will not sign with it"),
        "{draft}"
    );

    // The steps, **as printed**: two paths to move (read out of the sentence), one command to run (read out of its backticks). On Windows the same code prints the paths, and this runs them.
    let printed = PrintedSteps::read(&said);
    support::assert_same_path(&printed.seed, &user.key_dir().join("author.seed"));
    support::assert_same_path(&printed.key_id_file, &user.key_dir().join("author.key-id"));
    // **The route of the platform where this runs** (`new_key_command_at`): `--out` on Unix, and on Windows, where `--out` refuses, `key generate` alone and the two files saved by hand.
    if cfg!(windows) {
        assert_eq!(
            printed.command,
            ["key", "generate"],
            "Windows is told `key generate`, never `--out`: {said}"
        );
        assert!(!said.contains("--out"), "{said}");
    } else {
        assert_eq!(
            printed.command,
            ["key", "generate", "--out", &printed.seed],
            "the command is typed with the seed's path: {said}"
        );
        // The second step alone refuses, because the files exist; so the first step comes first.
        let alone = user.run(
            &printed
                .command
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        assert_ne!(
            alone.status.code(),
            Some(0),
            "the new key cannot be made over the old files"
        );
    }
    let aside = user.key_dir().join("retired-keys");
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::rename(&printed.seed, aside.join("author.seed")).unwrap();
    std::fs::rename(&printed.key_id_file, aside.join("author.key-id")).unwrap();
    // The step, as printed, on every platform: Unix runs the command; Windows runs `key generate` and saves the seed and the key id where the sentence says (the by-hand route).
    if cfg!(windows) {
        support::new_key_by_hand(
            &|args| user.run(args),
            std::path::Path::new(&printed.seed),
            std::path::Path::new(&printed.key_id_file),
        );
    } else {
        user.ok(&printed
            .command
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>());
    }
    user.ok(&["commit", "--from-worktree", "-m", "next"]);
    support::ok(
        &support::verify(&user.dir),
        "verify after the new key's commit",
    );
    assert_ne!(
        user.author_key_id(),
        key,
        "the new commit is signed by a new key"
    );
}

// ---- the format step and what it meets ----------------------------------------------------------

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("prikk-s3-{name}-{}", support::unique_suffix()))
}

/// **A chain record that retires an AUTHOR key is read by a repository of format 12 only.** `trust export` of a format-12 repository holding one is refused by `trust import` into a fresh
/// format-10 repository (nothing written, the sentence names `format upgrade --to 12`) and taken by a fresh format-12 one, which then calls the key retired. Fails if the format-10
/// repository took the record (an older reader would call it damage), or if the format-12 one did not.
#[test]
fn a_trust_record_with_a_retirement_needs_a_receiver_at_format_12() {
    let user = the_user("s3-export", true);
    let key = user.author_key_id();
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let file = scratch("trust.export");
    user.ok(&["trust", "export", &file.display().to_string()]);

    let ten = Actor::new("s3-import-10");
    support::init(&ten.dir);
    let before = support::store_bytes(&ten.dir);
    let said = ten.refused(&["trust", "import", &file.display().to_string()]);
    assert!(
        said.contains("prikk format upgrade --to 12"),
        "the refusal names the step: {said}"
    );
    assert_eq!(
        support::store_bytes(&ten.dir),
        before,
        "nothing was written"
    );

    let twelve = Actor::new("s3-import-12");
    support::init(&twelve.dir);
    twelve.ok(&["format", "upgrade", "--to", "12"]);
    twelve.ok(&["trust", "import", &file.display().to_string()]);
    support::ok(&support::verify(&twelve.dir), "verify after the import");
    // The recorded author key travels with the record only where it was recorded; the retirement itself is in the chain.
    let chain = twelve.ok(&["trust", "maintainer", "list"]);
    assert!(chain.contains("retire-author"), "{chain}");
}

/// **A lost marker over a chain that holds an author retirement is restored as 12, not 10 or 11** (a 10 would make the chain's record read as damage). Fails if the marker is anything but
/// `12\n` afterwards or `verify` does not exit 0.
#[test]
fn a_lost_marker_over_a_retirement_is_restored_as_12() {
    let user = the_user("s3-lost-marker", true);
    let key = user.author_key_id();
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    std::fs::remove_file(user.dir.join(".prikk/FORMAT")).unwrap();
    let said = user.ok(&["format", "upgrade"]);
    assert_eq!(user.format_marker(), b"12\n", "{said}");
    support::ok(&support::verify(&user.dir), "verify after the restore");
    assert!(user.ok(&["trust", "author", "list"]).contains("(retired)"));
}

/// A marker that holds 12 is read by this binary as a format it knows, and 13 as a newer prikk's: the marker tells an older prikk it is too old by its own refusal (0.65.0 to 0.71.0 read 12 as
/// *unsupported format version: 12*, measured in the report), and this one says the same of 13.
#[test]
fn a_marker_above_12_is_a_newer_prikks() {
    let user = the_user("s3-marker-13", true);
    std::fs::write(user.dir.join(".prikk/FORMAT"), b"13\n").unwrap();
    let said = user.refused(&["status"]);
    assert!(said.contains("unsupported format version: 13"), "{said}");
}

/// **A repository at 12 meets every other: an archive and a bundle, plain and `--adopt`, sent from 10 or from 12 and received at 10 or at 12, all exit 0, `verify` exits 0 after, and the
/// receiver keeps its own format.** Fails if any cell of the sixteen differs.
#[test]
fn a_repository_at_12_meets_one_at_10_by_archive_and_bundle() {
    let mut senders = Vec::new();
    for (tag, twelve) in [("s3-m-s10", false), ("s3-m-s12", true)] {
        let sender = the_user(tag, twelve);
        let archive = scratch(&format!("{tag}.prepo"));
        sender.ok(&["archive", "export", &archive.display().to_string()]);
        let bundle = scratch(&format!("{tag}.bundle"));
        sender.ok(&[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            &bundle.display().to_string(),
        ]);
        senders.push((sender, archive, bundle, twelve));
    }
    for (sender, archive, bundle, sender_twelve) in &senders {
        for receiver_twelve in [false, true] {
            for (how, args) in [
                ("archive plain", vec!["archive", "import", path(archive)]),
                (
                    "archive adopt",
                    vec!["archive", "import", path(archive), "--adopt"],
                ),
                (
                    "bundle plain",
                    vec!["bundle", "import", "--input", path(bundle)],
                ),
                (
                    "bundle adopt",
                    vec!["bundle", "import", "--input", path(bundle), "--adopt"],
                ),
            ] {
                let receiver = Actor::new("s3-m-r");
                support::init(&receiver.dir);
                receiver.ok(&["setup", "."]);
                if receiver_twelve {
                    receiver.ok(&["format", "upgrade", "--to", "12"]);
                }
                receiver.trusts(sender);
                let cell = format!(
                    "from {} to {}, {how}",
                    if *sender_twelve { 12 } else { 10 },
                    if receiver_twelve { 12 } else { 10 }
                );
                let said = receiver.ok(&args);
                support::ok(&support::verify(&receiver.dir), &cell);
                assert_eq!(
                    receiver.format_marker(),
                    if receiver_twelve {
                        b"12\n".to_vec()
                    } else {
                        b"10\n".to_vec()
                    },
                    "{cell}: {said}"
                );
            }
        }
    }
}

fn path(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// **A fresh `init` (10), `format upgrade --to 12`, then `archive import --adopt` works with no signing key anywhere** (the planeter stage: a delivery is made into a new repository at the live
/// format). Fails if the import needs a key, or the repository is not at 12 with `verify` exit 0 afterwards.
#[test]
fn a_fresh_init_upgraded_to_12_takes_an_adopted_archive_without_a_signing_key() {
    let sender = the_user("s3-fresh-sender", false);
    let archive = scratch("fresh.prepo");
    sender.ok(&["archive", "export", &archive.display().to_string()]);
    let stage = Actor::new("s3-fresh-stage");
    support::init(&stage.dir);
    stage.ok(&["format", "upgrade", "--to", "12"]);
    stage.trusts(&sender);
    assert!(
        !support::isolated_key_dir(&stage.dir).exists(),
        "the stage holds no key of its own"
    );
    stage.ok(&["archive", "import", path(&archive), "--adopt"]);
    support::ok(&support::verify(&stage.dir), "verify the stage");
    assert_eq!(stage.format_marker(), b"12\n");
    assert!(
        !support::isolated_key_dir(&stage.dir).exists(),
        "the import made no key"
    );
}

/// **An archive gives no retirement away, and says when pending work under a retired key travels in it.** The retirement's reason (a string only the chain holds) is in no byte of the archive;
/// a repository made from the archive does not call the key retired; and `archive export` says, in the pending count's own words, that the work travels and which two commands carry the record.
/// Fails if the reason is found in the archive, if the receiver calls the key retired, or if the sentence is missing (or present when nothing pending is under a retired key).
#[test]
fn an_archive_does_not_carry_a_retirement_and_export_says_when_pending_work_travels() {
    let user = the_user("s3-archive", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "s3-archive-t", "stolen-a.txt");
    accept(&user, &artifact(&user, &thief, "arch"));

    // Before the retirement nothing is retired: the line is absent.
    let first = scratch("before.prepo");
    let said = user.ok(&["archive", "export", &first.display().to_string()]);
    assert!(!said.contains("retired key"), "{said}");

    let reason = "reason-only-the-chain-holds-7c1e";
    user.ok(&[
        "trust", "author", "retire", "--key-id", &key, "--reason", reason,
    ]);
    let second = scratch("after.prepo");
    let said = user.ok(&["archive", "export", &second.display().to_string()]);
    assert!(
        said.contains("accepted, not sealed: 1 patch(es) are carried")
            && said.contains(&format!(
                "retired key: 1 of those pending patch(es) are under the retired author key {key}."
            ))
            && said.contains(
                "`prikk trust export <file>` here; there, `prikk format upgrade --to 12`"
            )
            && said.contains("then `prikk trust import <file>`, before `prikk archive import`"),
        "{said}"
    );
    for archive in [&first, &second] {
        let bytes = std::fs::read(archive).unwrap();
        assert!(
            !bytes
                .windows(reason.len())
                .any(|window| window == reason.as_bytes()),
            "the retirement's reason is in no byte of {}",
            archive.display()
        );
    }
    // A repository made from the archive (no trust record given) calls the work sound: the sentence is true, and the retirement is not carried.
    let copy = Actor::new("s3-archive-copy");
    support::init(&copy.dir);
    copy.ok(&["format", "upgrade", "--to", "12"]);
    copy.trusts(&user);
    copy.trusts(&thief);
    copy.ok(&["archive", "import", path(&second), "--adopt"]);
    assert!(
        !copy.ok(&["trust", "author", "list"]).contains("(retired)"),
        "the archive carried no retirement"
    );
    assert_eq!(pending_outcome_json(&copy), vec!["sound"]);
    // ... and with the record given first (the order the sentence prints) it is `retired`.
    let file = scratch("arch.trust");
    user.ok(&["trust", "export", &file.display().to_string()]);
    let restored = Actor::new("s3-archive-restored");
    support::init(&restored.dir);
    restored.ok(&["format", "upgrade", "--to", "12"]);
    restored.ok(&["trust", "import", path(&file)]);
    restored.ok(&["archive", "import", path(&second), "--adopt"]);
    assert_eq!(pending_outcome_json(&restored), vec!["retired"]);
}

// ---- the review's five fixes (H1 to H5), each with what makes it fail ------------------------------

/// **H1: the steps to a new key are for the machine whose key it is.** The desktop retires the **laptop's** key: nothing is said about moving the desktop's own sound key, and the desktop
/// goes on committing; retiring the desktop's own key still prints the steps (the test above). Fails if the run (or `--plan-only`, or `key status`) names `author.seed` after retiring
/// another machine's key.
#[test]
fn retiring_the_laptops_key_says_nothing_about_the_desktops_own_key() {
    let desktop = the_user("s3-h1-desktop", true);
    let laptop = a_colleague(&desktop, "s3-h1-laptop", "from-laptop.txt");
    let laptop_key = laptop.author_key_id();
    assert_ne!(laptop_key, desktop.author_key_id());
    accept(&desktop, &artifact(&desktop, &laptop, "h1"));

    let plan = desktop.ok(&[
        "trust",
        "author",
        "retire",
        "--key-id",
        &laptop_key,
        "--plan-only",
    ]);
    assert!(!plan.contains("author.seed"), "{plan}");
    let done = desktop.ok(&["trust", "author", "retire", "--key-id", &laptop_key]);
    assert!(
        done.contains("now read retired: 1 patch(es)"),
        "the retirement happened: {done}"
    );
    assert!(
        !done.contains("author.seed") && !done.contains("key generate") && !done.contains("move "),
        "nothing about keys on a machine whose own key is sound: {done}"
    );
    let status = desktop.ok(&["key", "status", "--role", "author"]);
    assert!(
        !status.contains("retired: yes") && !status.contains("key generate"),
        "{status}"
    );
    desktop.work("desktop-goes-on.txt");
}

/// **H2: the key is retired, and not the word beside it.** The stolen seed under another id reads `retired` (before it, `sound`); the owner's own retired seed does not sign again under
/// another id (`PRIKK_AUTHOR_KEY_ID`); retiring that other id is *nothing to do*; and `trust author list` and `key status` say retired for the key under any id. Fails if the judge or
/// the refusal compares the id only.
#[test]
fn the_key_is_retired_whatever_id_it_is_called_by() {
    let user = the_user("s3-h2", true);
    let key = user.author_key_id();
    let thief = a_thief_under_another_id(&user, "s3-h2-t", "stolen.txt", "somebody");
    accept(&user, &artifact(&user, &thief, "h2"));
    let ids = pending(&user);
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert_eq!(
        outcome_of(&user, &ids[0]),
        vec!["sound"],
        "before the retirement"
    );

    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    assert_eq!(
        outcome_of(&user, &ids[0]),
        vec!["retired"],
        "the same key under the id `somebody` is retired too"
    );
    assert_eq!(pending_outcome_json(&user), vec!["retired"]);
    // `sync accept` of a second thing under the other id says the same.
    thief.work("stolen-2.txt");
    thief.seal("heads/main");
    let again = user.ok(&[
        "sync",
        "accept",
        &artifact(&user, &thief, "h2b").display().to_string(),
        "--format",
        "json",
    ]);
    assert!(again.contains("\"outcome\": \"retired\""), "{again}");

    // The owner's own seed under another id: the store compares the key, not the word.
    std::fs::write(user.dir.join("next.txt"), "next\n").unwrap();
    let before = support::store_bytes(&user.dir);
    let refused = support::prikk(&user.dir)
        .env("PRIKK_AUTHOR_KEY_ID", "some-other-id")
        .args(["commit", "--from-worktree", "-m", "next"])
        .output()
        .unwrap();
    assert_eq!(
        refused.status.code(),
        Some(1),
        "commit under another id of a retired key: {}",
        text_of(&refused)
    );
    assert_eq!(support::store_bytes(&user.dir), before, "nothing written");

    // Another id of a key that is retired already: nothing to do, nothing written.
    let said = user.ok(&["trust", "author", "retire", "--key-id", "somebody"]);
    assert!(said.contains("nothing to do"), "{said}");
    let planned = user.ok(&[
        "trust",
        "author",
        "retire",
        "--key-id",
        "somebody",
        "--plan-only",
    ]);
    assert!(planned.contains("nothing to plan"), "{planned}");
    let listed = user.ok(&["trust", "author", "list"]);
    assert!(
        listed
            .lines()
            .filter(|line| line.contains("(retired)"))
            .count()
            >= 2,
        "both ids of the key read retired: {listed}"
    );
    let chain = user.ok(&["trust", "maintainer", "list", "--format", "json"]);
    assert!(chain.contains("retire-author"), "{chain}");
}

/// **H3: each of the four numbers of the plan is counted at a value that is not 0.** One colleague key under the desktop: 1 on a local branch (the colleague's merged work), 1 queued
/// (the colleague's patch committed here... not possible), so the four are made by four keys: stays sound, queued, pending, received. Fails if `received` is read from the published refs.
#[test]
fn every_number_of_the_plan_is_counted_where_it_is_not_zero() {
    // received: a colleague's bundle imported without `--adopt` lands under `remotes/`, on no local branch
    let user = the_user("s3-h3", true);
    let colleague = Actor::new("s3-h3-c");
    support::init(&colleague.dir);
    colleague.start(true);
    colleague.work("theirs.txt");
    colleague.seal("heads/main");
    colleague.trusts(&user);
    user.trusts(&colleague);
    let bundle =
        std::env::temp_dir().join(format!("prikk-s3-h3-{}.bundle", support::unique_suffix()));
    colleague.ok(&[
        "bundle",
        "export",
        "--ref",
        "heads/main",
        "--output",
        &bundle.display().to_string(),
    ]);
    user.ok(&["bundle", "import", "--input", &bundle.display().to_string()]);
    let key = colleague.author_key_id();
    let plan = user.ok(&["trust", "author", "retire", "--key-id", &key, "--plan-only"]);
    assert!(
        plan.contains("0 queued, 0 pending, 1 received")
            && plan.contains("will read retired: 1 patch(es)"),
        "{plan}"
    );
    // and after `received remove` the work is held, on no branch: the sentence says what was looked at, and `show` agrees
    user.ok(&["received", "remove", "remotes/heads/main"]);
    let gone = user.ok(&["trust", "author", "retire", "--key-id", &key, "--plan-only"]);
    assert!(
        gone.contains("none is queued, pending or on a received branch")
            && !gone.contains("every patch under this key is on a local branch"),
        "{gone}"
    );
}

/// **H4: `sync accept` asks what `show` asks.** Accept an artifact, seal it, retire the key, accept the artifact again: the patch is on a branch, so `show` says `sound` and `sync accept`
/// says `sound` of the same patch. Fails if `sync accept` says `retired` of work that is on a branch.
#[test]
fn accepting_again_work_that_is_on_a_branch_says_sound() {
    let user = the_user("s3-h4", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "s3-h4-t", "stolen.txt");
    let art = artifact(&user, &thief, "h4");
    accept(&user, &art);
    let claim = user.ok(&["sync", "pending", "--format", "json"]);
    let claim_id = claim
        .split("\"claim_id\": \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap()
        .to_string();
    user.ok(&["sync", "seal", "heads/main", "--claim", &claim_id]);
    let sealed = user.tip("heads/main");
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let words = outcome_of(&user, &sealed);
    assert!(
        words.iter().all(|word| word == "sound"),
        "on a branch at the retirement: {words:?}"
    );
    let again = user.ok(&[
        "sync",
        "accept",
        &art.display().to_string(),
        "--format",
        "json",
    ]);
    assert!(
        !again.contains("\"outcome\": \"retired\""),
        "work on a branch is not `retired` when it is accepted again: {again}"
    );
}

/// **The route Windows is told (`key generate`, then the seed and the key id saved by hand where the sentence says), walked on every platform.** The printed sentence of the
/// platform is held by the test above; this one types the Windows steps on Unix too, so Linux CI walks what a Windows person does: retire, the refusal, the two files moved, `key generate`,
/// the seed and the key id written at the old paths, then a commit signed by the new key. Fails if a seed saved that way is not read as the author key, or the commit is refused.
#[test]
fn the_windows_route_to_a_new_author_key_is_walked_by_hand_on_every_platform() {
    let user = the_user("s3-windows-route", true);
    let key = user.author_key_id();
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    std::fs::write(user.dir.join("next.txt"), "next\n").unwrap();
    let said = user.refused(&["commit", "--from-worktree", "-m", "next"]);
    let printed = PrintedSteps::read(&said);
    let aside = user.key_dir().join("retired-keys");
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::rename(&printed.seed, aside.join("author.seed")).unwrap();
    std::fs::rename(&printed.key_id_file, aside.join("author.key-id")).unwrap();
    let made = support::new_key_by_hand(
        &|args| user.run(args),
        std::path::Path::new(&printed.seed),
        std::path::Path::new(&printed.key_id_file),
    );
    user.ok(&["commit", "--from-worktree", "-m", "next"]);
    support::ok(
        &support::verify(&user.dir),
        "verify after the new key's commit",
    );
    assert_eq!(
        user.author_key_id(),
        made.id,
        "the commit is signed by the key saved by hand"
    );
    assert_ne!(made.id, key);
}

// ---- the text says it (0.72.0, the round before the cut, part 1) ---------------------------------------------------------------------------------------------------------------------

/// The lines of `text` that say a retired key has work here.
fn retired_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("retired author key: "))
        .collect()
}

fn claim_ids_pending(user: &Actor) -> Vec<String> {
    user.ok(&["sync", "pending", "--format", "json"])
        .split("\"claim_id\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_string)
        .collect()
}

/// **A retired key is said where a person decides: in the text of `sync accept` and `sync pending`.** One more line, not indented, for each retired key with work there, **and nothing when there is
/// none**; in `sync accept` the count is of what the artifact carried and is pending here, in `sync pending` of what is listed. The header and the id lines stay as they were. `status` says nothing
/// of it. Each control can fail: *before the retirement* (a line printed always fails it), *work under another key* (a line counting every pending patch fails it), *the artifact's own count*
/// (a count of every pending patch of the key fails it: the second accept carries one and two are pending), *`status`*.
#[test]
fn a_retired_key_is_said_in_the_text_of_sync_accept_and_sync_pending() {
    let user = the_user("s3-say", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "s3-say-t", "t1.txt");
    let first = artifact(&user, &thief, "say-1");

    // Before the retirement: nothing is said.
    let accepted = user.ok(&["sync", "accept", &first.display().to_string()]);
    assert!(
        retired_lines(&accepted).is_empty(),
        "before the retirement: {accepted}"
    );
    assert!(retired_lines(&user.ok(&["sync", "pending"])).is_empty());

    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let pending_text = user.ok(&["sync", "pending"]);
    let lines: Vec<&str> = pending_text.lines().collect();
    assert_eq!(lines.len(), 3, "header, one id, one line: {pending_text}");
    assert_eq!(lines[0], "pending (accepted, unsealed) patches: 1");
    assert!(
        lines[1].starts_with("  ") && lines[1].trim().len() == 64,
        "the id line is as it was: {pending_text}"
    );
    assert_eq!(
        lines[2],
        format!(
            "retired author key: 1 of these patch(es) are under {key}: `prikk sync pending --format json` names them, and `prikk sync unaccept <patch-id>...` takes them back"
        ),
        "not indented, after the ids"
    );

    // The second delivery carries both patches and says two; then the first delivery again carries one while two are pending: `sync accept` counts what the artifact carried.
    thief.work("t2.txt");
    thief.seal("heads/main");
    let second = artifact(&user, &thief, "say-2");
    let accepted = user.ok(&["sync", "accept", &second.display().to_string()]);
    let said = retired_lines(&accepted);
    assert_eq!(said.len(), 1, "{accepted}");
    assert!(
        said[0].starts_with(&format!(
            "retired author key: 2 of these patch(es) are under {key}:"
        )),
        "{accepted}"
    );
    assert!(
        accepted
            .lines()
            .last()
            .unwrap()
            .starts_with("retired author key: "),
        "it ends the output: {accepted}"
    );
    let again = user.ok(&["sync", "accept", &first.display().to_string()]);
    assert!(
        retired_lines(&again)[0].starts_with(&format!(
            "retired author key: 1 of these patch(es) are under {key}:"
        )),
        "the artifact's own count (one carried, two pending), not every pending patch of the key: {again}"
    );
    let listed = user.ok(&["sync", "pending"]);
    assert!(
        retired_lines(&listed)[0].contains("2 of these patch(es)"),
        "{listed}"
    );

    // Work under another key: said of nobody, counted for nobody.
    let colleague = a_colleague(&user, "s3-say-c", "c1.txt");
    let third = artifact(&user, &colleague, "say-3");
    let accepted = user.ok(&["sync", "accept", &third.display().to_string()]);
    assert!(
        retired_lines(&accepted).is_empty(),
        "an artifact of a key that is not retired says nothing: {accepted}"
    );
    let listed = user.ok(&["sync", "pending"]);
    let said = retired_lines(&listed);
    assert_eq!(said.len(), 1, "{listed}");
    assert!(
        said[0].contains("2 of these patch(es)") && said[0].contains(&key),
        "the colleague's patch is not counted: {listed}"
    );

    // `status` stays as it is: the JSON and `show <patch>` are where a program reads it.
    assert!(
        !user.ok(&["status"]).contains("retired author key"),
        "status says nothing of it"
    );
}

/// **What counts for nothing prints nothing**: work of the key on a branch, an artifact accepted again after its work was sealed, and a repository of a format below 12. Fails if a line is
/// printed for a patch a branch holds, or in a format-10 repository.
#[test]
fn a_retired_key_with_nothing_pending_says_nothing_and_format_10_prints_nothing_new() {
    let user = the_user("s3-say-none", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "s3-say-none-t", "t1.txt");
    let art = artifact(&user, &thief, "say-none");
    accept(&user, &art);
    let claim = claim_ids_pending(&user);
    assert_eq!(claim.len(), 1);
    user.ok(&["sync", "seal", "heads/main", "--claim", &claim[0]]);
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let listed = user.ok(&["sync", "pending"]);
    assert_eq!(listed.trim_end(), "pending (accepted, unsealed) patches: 0");
    let again = user.ok(&["sync", "accept", &art.display().to_string()]);
    assert!(
        retired_lines(&again).is_empty(),
        "accepted again after its work was sealed: {again}"
    );

    let ten = the_user("s3-say-ten", false);
    let thief = a_thief(&ten, "s3-say-ten-t", "t1.txt");
    let art = artifact(&ten, &thief, "say-ten");
    let accepted = ten.ok(&["sync", "accept", &art.display().to_string()]);
    assert!(
        retired_lines(&accepted).is_empty()
            && retired_lines(&ten.ok(&["sync", "pending"])).is_empty(),
        "a repository of format 10 prints nothing new"
    );
}

// ---- what the upgrade says it wrote (0.72.0, the round before the cut, fix v2 part 2) ----------------------------------------------------------------------------------------------

/// **The files an upgrade to 12 changes are the files its note names**, from 8, 9, 10 and 11 and after a stop between the log and the marker; the note names the log of work taken back
/// (`.prikk/unaccepted.container`) **when this run made it and not otherwise**, and says what format 12 adds: both commands. The set is read off the bytes, before and after, not off a
/// list in the test. Fails if a file changes that the note does not name, if the note names the log where an earlier stopped run had made it, or if either command is missing.
#[test]
fn the_note_of_the_upgrade_to_12_names_the_files_it_wrote_and_both_commands() {
    for source in ["8", "9", "10", "11", "stopped"] {
        let repo = support::unique_repo(&format!("s3-note-{source}"));
        let init = match source {
            "8" | "9" | "10" => vec!["init", "--repository-format", source],
            _ => vec!["init"],
        };
        let user = Actor {
            dir: repo,
            signs_as: None,
        };
        user.ok(&init);
        user.ok(&["setup", "."]);
        user.work("f.txt");
        user.seal("heads/main");
        if source == "11" {
            user.ok(&["format", "upgrade", "--to", "11"]);
        }
        if source == "stopped" {
            // A stop between the log and the marker: the empty log is there, the marker is still 10.
            std::fs::write(user.dir.join(".prikk/unaccepted.container"), b"").unwrap();
            assert_eq!(user.format_marker(), b"10\n");
        }
        let before = support::store_bytes(&user.dir);
        let said = user.ok(&["format", "upgrade", "--to", "12"]);
        assert_eq!(user.format_marker(), b"12\n", "{source}: {said}");
        let after = support::store_bytes(&user.dir);

        let note = said
            .lines()
            .find(|line| line.starts_with("note: it wrote"))
            .unwrap_or_else(|| panic!("{source}: no note in {said}"));
        let written = note.split(". **Every program").next().unwrap();
        // The paths the note names, and the marker by its word.
        let mut named: Vec<String> = written
            .split('(')
            .skip(1)
            .filter_map(|rest| rest.split([')', ',']).next())
            .map(|path| path.trim().to_string())
            .filter(|path| path.starts_with(".prikk/"))
            .collect();
        if written.contains("the marker") {
            named.push(".prikk/FORMAT".to_string());
        }
        let changed: Vec<String> = after
            .iter()
            .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
            .map(|(path, _)| {
                path.strip_prefix(&user.dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        for path in &changed {
            assert!(
                named.contains(path),
                "{source}: {path} changed and the note does not name it: {note}"
            );
        }
        let made_the_log = !before.contains_key(&user.dir.join(".prikk/unaccepted.container"));
        assert_eq!(
            written.contains(".prikk/unaccepted.container"),
            made_the_log,
            "{source}: the note names the log exactly when this run made it: {note}"
        );
        assert!(
            changed.contains(&".prikk/unaccepted.container".to_string()) == made_the_log,
            "{source}: {changed:?}"
        );
        assert!(
            said.contains("`prikk trust author retire --key-id <id>`")
                && said.contains("`prikk sync unaccept <patch-id>...`"),
            "{source}: both commands that format 12 adds: {said}"
        );
        let verified = support::verify(&user.dir);
        support::ok(&verified, "verify after the upgrade");
    }
}

/// The help line of `format upgrade` names both commands that `--to 12` brings.
#[test]
fn the_help_of_the_upgrade_names_both_commands_format_12_adds() {
    let user = Actor::new("s3-help-12");
    support::init(&user.dir);
    let help = user.ok(&["format", "--help"]);
    let line = help
        .lines()
        .find(|line| line.contains("--to 12"))
        .unwrap_or_else(|| panic!("{help}"));
    assert!(
        line.contains("`prikk trust author retire --key-id <id>`")
            && line.contains("`prikk sync unaccept <patch-id>...`")
            && line.contains("the empty log of work taken back"),
        "{line}"
    );
}

/// 0.73.0 step 1, part 9, rows 2 and 5: **a retirement the trust record holds and no work has shown is listed, and a lost marker says why it is restored as 12.** A format-12 repository that takes a
/// trust record retiring an author key it has seen no work of lists the id in `trust author list` as retired (text and JSON, `recorded: false`); its marker, lost, is restored as 12 by `prikk format
/// upgrade`, and the sentence names the reason (the chain holds a record that retires an AUTHOR key). Fails where the list leaves the id out, or the restore says nothing of why.
#[test]
fn a_retirement_no_work_has_shown_is_listed_and_the_restored_marker_says_why() {
    let user = the_user("p9-unseen", true);
    let key = user.author_key_id();
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let file = scratch("p9-unseen.trust");
    user.ok(&["trust", "export", &file.display().to_string()]);

    let twelve = Actor::new("p9-unseen-12");
    support::init(&twelve.dir);
    twelve.ok(&["format", "upgrade", "--to", "12"]);
    twelve.ok(&["trust", "import", &file.display().to_string()]);

    let listed = twelve.ok(&["trust", "author", "list"]);
    assert!(
        listed.lines().any(|line| line.contains(&key)
            && line.contains("(retired; no work of it has been seen here)")),
        "the text lists the retirement: {listed}"
    );
    let json = twelve.ok(&["trust", "author", "list", "--format", "json"]);
    let document = support::json::parse(&json);
    let entry = document
        .get("keys")
        .as_array()
        .iter()
        .find(|entry| entry.get("key_id").as_str() == key)
        .unwrap_or_else(|| panic!("the JSON lists the id: {json}"));
    assert!(
        entry.get("retired").as_bool() && !entry.get("recorded").as_bool(),
        "{json}"
    );

    std::fs::remove_file(twelve.dir.join(".prikk/FORMAT")).unwrap();
    let restored = twelve.ok(&["format", "upgrade"]);
    assert!(
        restored.contains(
            "The log of work taken back (.prikk/unaccepted.container) is here, and the chain holds a record that retires an AUTHOR key, which only format 12 holds"
        ) && restored.contains("so the repository is now format 12"),
        "{restored}"
    );
    assert_eq!(twelve.format_marker(), b"12\n");
    support::ok(&support::verify(&twelve.dir), "verify after the restore");
    let _ = std::fs::remove_file(file);
}

/// 0.73.0 step 1, part 9, row 14: **`sync seal` of work under an AUTHOR key retired here says so in one line**, beside the seal: how many patches of the branch, which id, that they read `retired` beside
/// the work, that `verify` says nothing of it and that whoever seals decides. Fails where the seal says nothing.
#[test]
fn sealing_work_under_a_key_retired_here_says_so_in_one_line() {
    let user = the_user("p9-retired-seal", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "p9-retired-seal-t", "stolen-1.txt");
    accept(&user, &artifact(&user, &thief, "p9"));
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let claims = user.ok(&["sync", "pending", "--format", "json"]);
    let claim_ids: Vec<String> = claims
        .split("\"claim_id\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_string)
        .collect();
    assert_eq!(claim_ids.len(), 1, "{claims}");
    let said = user.ok(&["sync", "seal", "heads/main", "--claim", &claim_ids[0]]);
    let line = said
        .lines()
        .find(|line| line.starts_with("retired author key:"))
        .unwrap_or_else(|| panic!("the seal says the work is under a retired key: {said}"));
    assert!(
        line.contains("1 of the patch(es) just landed on heads/main are under")
            && line.contains(&key)
            && line.contains("read `retired` beside the work")
            && line.contains("nothing else changes")
            && !line.contains("whoever seals decides"),
        "{line}"
    );
    assert_eq!(
        said.lines()
            .filter(|l| l.starts_with("retired author key:"))
            .count(),
        1
    );
}

/// Round 3 (architect review v1 §3.2): **the line counts what the command landed**, and not every patch of the branch. Before, every seal after the first printed it again for work it did not bring,
/// and nothing a person could do ended it. Work of the retired key is sealed once (one line); then another person's work is accepted and sealed, twice (no line). **Fails** where the count is of the whole branch.
#[test]
fn a_seal_says_it_only_of_the_work_it_landed() {
    let user = the_user("r3-retired-seal-landed", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "r3-retired-seal-landed-t", "stolen-1.txt");
    accept(&user, &artifact(&user, &thief, "r3a"));
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let claims = claim_ids_pending(&user);
    assert_eq!(claims.len(), 1);
    let first = user.ok(&["sync", "seal", "heads/main", "--claim", &claims[0]]);
    assert_eq!(
        retired_lines(&first).len(),
        1,
        "the work of the key landed: {first}"
    );
    // Another person builds on what the user holds now (the retired work included), and sends two states of work of their own.
    let colleague = a_colleague(&user, "r3-retired-seal-landed-c", "c-1.txt");
    accept(&user, &artifact(&user, &colleague, "r3b"));
    let claims = claim_ids_pending(&user);
    assert_eq!(claims.len(), 1, "{claims:?}");
    let second = user.ok(&["sync", "seal", "heads/main", "--claim", &claims[0]]);
    assert!(
        retired_lines(&second).is_empty(),
        "the seal brought none of the retired key's work: {second}"
    );
    colleague.work("c-2.txt");
    colleague.seal("heads/main");
    accept(&user, &artifact(&user, &colleague, "r3c"));
    let claims = claim_ids_pending(&user);
    assert_eq!(claims.len(), 1, "{claims:?}");
    let third = user.ok(&["sync", "seal", "heads/main", "--claim", &claims[0]]);
    assert!(
        retired_lines(&third).is_empty(),
        "nor did the one after it: {third}"
    );
}

/// The lines of a preview, which prints its adoption lines indented by two spaces.
fn indented_retired_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("retired author key: "))
        .collect()
}

/// The same for an adopting import: one that brings the retired work says so, the next one that does not says nothing, and **the preview says it before the work is here**, in text and in JSON,
/// with the delivery's own AUTHOR key counted as known. Fails where the line counts the whole branch, or where the preview says nothing.
#[test]
fn an_adopting_import_and_its_preview_say_it_of_the_work_that_would_land() {
    let user = the_user("r3-retired-import", true);
    let key = user.author_key_id();
    let thief = a_thief(&user, "r3-retired-import-t", "stolen-1.txt");
    user.ok(&["trust", "author", "retire", "--key-id", &key]);
    let bundle = |from: &Actor, tag: &str| -> String {
        let out =
            std::env::temp_dir().join(format!("r3-{tag}-{}.bundle", support::unique_suffix()));
        from.ok(&[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            &out.display().to_string(),
        ]);
        out.display().to_string()
    };
    let delivery = bundle(&thief, "thief");
    let before = user.tip("heads/main");

    let preview = user.ok(&["bundle", "preview", "--input", &delivery, "--adopt"]);
    let said = indented_retired_lines(&preview);
    assert_eq!(said.len(), 1, "the preview says it: {preview}");
    assert!(
        said[0].contains("1 of the patch(es) this import would land on heads/main are under")
            && said[0].contains(&key),
        "{preview}"
    );
    let json = user.ok(&[
        "bundle", "preview", "--input", &delivery, "--adopt", "--format", "json",
    ]);
    assert!(
        json.contains(&format!(
            "\"retired_author_work\": [{{\"key_id\": \"{key}\", \"patches\": 1}}]"
        )),
        "{json}"
    );
    assert_eq!(user.tip("heads/main"), before, "a preview moves nothing");

    let imported = user.ok(&["bundle", "import", "--input", &delivery, "--adopt"]);
    let said = retired_lines(&imported);
    assert_eq!(said.len(), 1, "{imported}");
    assert!(
        said[0].contains("1 of the patch(es) just landed on heads/main are under")
            && said[0].contains(&key),
        "{imported}"
    );

    // The next delivery builds on what the user holds now and brings none of it: no line, in the preview or the import.
    // (A colleague with a key of their own, who takes what the user holds **with its ref-log records**, so that their states extend the user's branch, and adds work of their own.)
    let colleague = Actor::new("r3-retired-import-c");
    support::init(&colleague.dir);
    colleague.ok(&["setup", "."]);
    colleague.trusts(&user);
    colleague.trusts(&thief);
    user.trusts(&colleague);
    let with_records = |from: &Actor, tag: &str| -> String {
        let out =
            std::env::temp_dir().join(format!("r3-{tag}-{}.bundle", support::unique_suffix()));
        from.ok(&[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--with-ref-log",
            "--output",
            &out.display().to_string(),
        ]);
        out.display().to_string()
    };
    let taken = colleague.ok(&[
        "bundle",
        "import",
        "--input",
        &with_records(&user, "user-after"),
        "--adopt",
    ]);
    assert!(taken.contains("adopted as a local branch"), "{taken}");
    colleague.work("c-1.txt");
    colleague.seal("heads/main");
    let next = with_records(&colleague, "colleague");
    let preview = user.ok(&["bundle", "preview", "--input", &next, "--adopt"]);
    assert!(indented_retired_lines(&preview).is_empty(), "{preview}");
    let json = user.ok(&[
        "bundle", "preview", "--input", &next, "--adopt", "--format", "json",
    ]);
    assert!(json.contains("\"retired_author_work\": []"), "{json}");
    let imported = user.ok(&["bundle", "import", "--input", &next, "--adopt"]);
    assert!(
        imported.contains("heads/main: advanced by 1 state"),
        "the branch moved (so a line would have been printed if it counted the whole branch): {imported}"
    );
    assert!(retired_lines(&imported).is_empty(), "{imported}");
}
