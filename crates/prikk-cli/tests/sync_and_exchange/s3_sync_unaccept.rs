//! 0.72.0 Series 3 (RFC 175 §3): **`prikk sync unaccept`**, through the compiled binary.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

pub(crate) fn text_of(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// One person's repository.
pub(crate) struct Actor {
    pub(crate) dir: PathBuf,
}

impl Actor {
    fn new(tag: &str) -> Self {
        Self {
            dir: support::unique_repo(tag),
        }
    }

    pub(crate) fn run(&self, args: &[&str]) -> Output {
        support::prikk(&self.dir).args(args).output().unwrap()
    }

    pub(crate) fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        support::ok(&output, &args.join(" "));
        text_of(&output)
    }

    pub(crate) fn refused(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{args:?} should be refused: {}",
            text_of(&output)
        );
        text_of(&output)
    }

    pub(crate) fn work(&self, file: &str) {
        std::fs::write(self.dir.join(file), format!("{file}\n")).unwrap();
        self.ok(&["commit", "--from-worktree", "-m", file]);
    }

    pub(crate) fn seal(&self) {
        self.ok(&["seal", "--allow-no-audit", "--ref", "heads/main"]);
    }

    fn key_field(&self, role: &str, prefix: &str) -> String {
        self.ok(&["key", "status", "--role", role])
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .and_then(|rest| rest.split_whitespace().next())
            .unwrap()
            .to_string()
    }

    fn trusts(&self, other: &Actor) {
        self.ok(&[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &other.key_field("maintainer", "key id: "),
            "--public-key",
            &other.key_field("maintainer", "public key: "),
        ]);
    }

    pub(crate) fn pending(&self) -> Vec<String> {
        self.ok(&["sync", "pending"])
            .lines()
            .filter_map(|line| line.strip_prefix("  "))
            .map(str::to_string)
            .collect()
    }

    pub(crate) fn pending_json(&self) -> String {
        self.ok(&["sync", "pending", "--format", "json"])
    }
}

/// The owner (format 12, one sealed block of its own) and a colleague who built `files` on top of it, one sealed block each; **the artifact of all of them**.
pub(crate) fn world(tag: &str, twelve: bool, files: &[&str]) -> (Actor, Actor, PathBuf) {
    let owner = Actor::new(&format!("{tag}-o"));
    support::init(&owner.dir);
    owner.ok(&["setup", "."]);
    if twelve {
        owner.ok(&["format", "upgrade", "--to", "12"]);
    }
    owner.work("mine.txt");
    owner.seal();
    let colleague = Actor::new(&format!("{tag}-c"));
    support::init(&colleague.dir);
    colleague.ok(&["setup", "."]);
    colleague.trusts(&owner);
    owner.trusts(&colleague);
    let bundle = std::env::temp_dir().join(format!(
        "prikk-unacc-{tag}-{}.bundle",
        support::unique_suffix()
    ));
    owner.ok(&[
        "bundle",
        "export",
        "--ref",
        "heads/main",
        "--output",
        &bundle.display().to_string(),
    ]);
    colleague.ok(&[
        "bundle",
        "import",
        "--input",
        &bundle.display().to_string(),
        "--adopt",
    ]);
    for file in files {
        colleague.work(file);
        colleague.seal();
    }
    let artifact = artifact_of(&owner, &colleague, tag);
    (owner, colleague, artifact)
}

fn artifact_of(owner: &Actor, colleague: &Actor, name: &str) -> PathBuf {
    let have = std::env::temp_dir().join(format!(
        "prikk-unacc-have-{name}-{}",
        support::unique_suffix()
    ));
    let out = std::env::temp_dir().join(format!(
        "prikk-unacc-art-{name}-{}",
        support::unique_suffix()
    ));
    owner.ok(&[
        "sync",
        "have",
        "heads/main",
        "--output",
        &have.display().to_string(),
    ]);
    colleague.ok(&[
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

pub(crate) fn accept(owner: &Actor, artifact: &Path) -> String {
    owner.ok(&["sync", "accept", &artifact.display().to_string()])
}

// ---- the controls ---------------------------------------------------------------------------------

/// The pending patches and their claims **in the order they were built** (`a <- b <- c`): found through the claims in `sync pending --format json`: the claim whose parent block is
/// no pending claim's block is first, the claim that builds on it second, and so on.
pub(crate) fn ordered(owner: &Actor) -> Vec<(String, String)> {
    let json = owner.pending_json();
    let mut entries: Vec<(String, String, String, String)> = Vec::new(); // (patch, claim, target block, parent block)
    for part in json.split("{\"patch_id\": \"").skip(1) {
        let after = |key: &str| {
            part.split(key)
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .to_string()
        };
        entries.push((
            part.split('"').next().unwrap().to_string(),
            after("\"claim_id\": \""),
            after("\"target_block_id\": \""),
            after("\"parent_block_ids\": [\""),
        ));
    }
    let mut out = Vec::new();
    let mut parent = entries
        .iter()
        .find(|e| !entries.iter().any(|other| other.2 == e.3))
        .map(|e| e.3.clone())
        .unwrap();
    while let Some(next) = entries.iter().find(|e| e.3 == parent) {
        out.push((next.0.clone(), next.1.clone()));
        parent = next.2.clone();
    }
    assert_eq!(out.len(), entries.len(), "{json}");
    out
}

/// The three patches of a chain `a <- b <- c`.
fn chain(owner: &Actor) -> [String; 3] {
    let found = ordered(owner);
    assert_eq!(found.len(), 3);
    [found[0].0.clone(), found[1].0.clone(), found[2].0.clone()]
}

/// The last non-empty line of `text`, which is the command a refusal prints (`prikk sync unaccept <ids>`), as its arguments.
fn printed_command(text: &str) -> Vec<String> {
    let line = text
        .lines()
        .map(str::trim)
        .rfind(|line| line.starts_with("prikk sync unaccept "))
        .unwrap_or_else(|| panic!("no printed command in {text}"));
    line.split_whitespace()
        .skip(1)
        .map(str::to_string)
        .collect()
}

fn run_strings(owner: &Actor, args: &[String]) -> Output {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    owner.run(&refs)
}

/// **Exactly what was named, or nothing, and the command the refusal prints works as printed.** The middle patch alone is refused (the last builds on it): nothing is written (the
/// store is byte for byte as it was), the sentence names the missing patch with the reason *builds on* and prints the whole command; that command, run as printed, takes both back
/// and leaves the first pending. The last patch alone, a leaf, is taken back by itself. Fails if the refusal writes, names no command, prints one that is refused again, or if more
/// or less than the printed set is taken back.
#[test]
fn what_is_named_is_taken_back_or_nothing_and_the_printed_command_works_as_printed() {
    let (owner, _colleague, artifact) = world("exact", true, &["a.txt", "b.txt", "c.txt"]);
    accept(&owner, &artifact);
    let [a, b, c] = chain(&owner);
    let before = support::store_bytes(&owner.dir);
    let said = owner.refused(&["sync", "unaccept", &b]);
    assert_eq!(
        support::store_bytes(&owner.dir),
        before,
        "a refusal writes nothing"
    );
    assert!(
        said.contains(&c) && said.contains("builds on") && said.contains("Nothing was taken back"),
        "{said}"
    );
    let command = printed_command(&said);
    assert_eq!(command[..2], ["sync", "unaccept"]);
    let mut expected = [b.clone(), c.clone()];
    expected.sort();
    assert_eq!(command[2..], expected[..], "the whole command, in id order");
    // the same refusal as a document
    let json = owner.run(&["sync", "unaccept", &b, "--format", "json"]);
    assert_eq!(json.status.code(), Some(1));
    let document = text_of(&json);
    assert!(
        document.contains("\"refusal\": \"unaccept-incomplete\"")
            && document.contains("\"why\": \"builds-on\"")
            && document.contains(&format!("\"patch_id\": \"{c}\"")),
        "{document}"
    );
    assert_eq!(support::store_bytes(&owner.dir), before);
    // run as printed
    let done = run_strings(&owner, &command);
    support::ok(&done, "the printed command");
    let said = text_of(&done);
    assert!(
        said.contains("taken back: 2 patch(es) in 2 claim(s)"),
        "{said}"
    );
    assert_eq!(owner.pending(), vec![a.clone()]);
    // the leaf by itself
    let (owner2, _c2, artifact2) = world("exact-leaf", true, &["a.txt", "b.txt", "c.txt"]);
    accept(&owner2, &artifact2);
    let [a2, b2, c2] = chain(&owner2);
    owner2.ok(&["sync", "unaccept", &c2]);
    let mut left = owner2.pending();
    left.sort();
    let mut want = vec![a2, b2];
    want.sort();
    assert_eq!(left, want);
}

/// **Taken back already is named, and all of them is nothing to do**: exit 0, the number is `0`, the store is as it was; and in JSON the counts and ids. Fails on a refusal, a write,
/// or a document without the numbers.
#[test]
fn naming_what_is_taken_back_already_is_nothing_to_do() {
    let (owner, _c, artifact) = world("again", true, &["a.txt", "b.txt"]);
    accept(&owner, &artifact);
    let ids = owner.pending();
    let mut args = vec!["sync", "unaccept"];
    args.extend(ids.iter().map(String::as_str));
    owner.ok(&args);
    let before = support::store_bytes(&owner.dir);
    let said = owner.ok(&args);
    assert!(
        said.contains("taken back: 0 patch(es) in 0 claim(s)"),
        "{said}"
    );
    assert!(
        said.contains("already taken back, counted as named: 2"),
        "{said}"
    );
    assert_eq!(support::store_bytes(&owner.dir), before);
    let mut json_args = args.clone();
    json_args.extend(["--format", "json"]);
    let document = owner.ok(&json_args);
    assert!(
        document.contains("\"schema_version\": \"sync-unaccept-v1\"")
            && document.contains("\"taken_back\": 0")
            && document.contains("\"already_taken_back\": 2"),
        "{document}"
    );
}

/// **A sealed patch, and an id that is nothing here, are refused with the word that tells what to do**: the sealed one names the branch that holds it and `prikk rollback-draft`;
/// the other names `prikk sync pending`. Nothing is written. Fails if a sealed patch is taken back, or the sentences name no next step.
#[test]
fn a_sealed_patch_and_an_unknown_id_are_refused_naming_what_to_do() {
    let (owner, _c, artifact) = world("sealed", true, &["a.txt"]);
    accept(&owner, &artifact);
    let claim = {
        let json = owner.pending_json();
        json.split("\"claim_id\": \"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_string()
    };
    let patch = owner.pending().remove(0);
    owner.ok(&["sync", "seal", "heads/main", "--claim", &claim]);
    assert!(owner.pending().is_empty());
    let before = support::store_bytes(&owner.dir);
    let said = owner.refused(&["sync", "unaccept", &patch]);
    assert!(
        said.contains("sealed")
            && said.contains("heads/main")
            && said.contains("prikk rollback-draft"),
        "{said}"
    );
    let nothing = "ab".repeat(32);
    let said = owner.refused(&["sync", "unaccept", &nothing]);
    assert!(said.contains("prikk sync pending"), "{said}");
    assert_eq!(support::store_bytes(&owner.dir), before);
}

/// **Who learns, and what it says**: `sync pending` (the header and id lines are as they were, with one more non-indented line, and the document lists the ids), `show` (one line,
/// *no longer accepted here*), `verify` (the patch reads unreached; exit 0), `sync seal` (refuses naming accepting again), `archive export` (the archive carries neither the claim,
/// nor the patch, nor the blob, and says it counted them). Fails if any reader still sees it pending, or the archive still holds the content.
#[test]
fn everything_that_reads_it_learns_it_was_taken_back() {
    let (owner, _c, artifact) = world("learn", true, &["a.txt", "b.txt"]);
    accept(&owner, &artifact);
    let archive_before = owner.dir.join("before.prepo");
    owner.ok(&["archive", "export", &archive_before.display().to_string()]);
    let ids = owner.pending();
    let mut args = vec!["sync", "unaccept"];
    args.extend(ids.iter().map(String::as_str));
    let said = owner.ok(&args);
    assert!(
        said.contains("stays on this disk")
            && said.contains("archive made before")
            && said.contains("keep the artifact"),
        "{said}"
    );
    // sync pending
    let pending = owner.ok(&["sync", "pending"]);
    let lines: Vec<&str> = pending.lines().collect();
    assert_eq!(lines[0], "pending (accepted, unsealed) patches: 0");
    assert!(
        lines[1].starts_with("taken back here: 2 patch(es)"),
        "{pending}"
    );
    assert_eq!(lines.len(), 2);
    let json = owner.pending_json();
    assert!(
        json.contains("\"patches\": []") && json.contains(&format!("\"{}\"", ids[0])),
        "{json}"
    );
    // show
    let shown = owner.ok(&["show", &ids[0]]);
    assert!(shown.contains("no longer accepted here"), "{shown}");
    // verify: no error, the patch is unreached
    let verified = support::verify(&owner.dir);
    support::ok(&verified, "verify after taking back");
    // sync seal of a claim that was taken back
    // accepting again brings them back; read the first claim, then take back again
    accept(&owner, &artifact);
    let claim = ordered(&owner)[0].1.clone();
    owner.ok(&args);
    let said = owner.refused(&["sync", "seal", "heads/main", "--claim", &claim]);
    assert!(
        said.contains("was taken back") && said.contains("prikk sync accept"),
        "{said}"
    );
    // archive export: nothing of it in the copy, and the counts
    let archive_after = owner.dir.join("after.prepo");
    let said = owner.ok(&["archive", "export", &archive_after.display().to_string()]);
    assert!(
        said.contains("left out: 2 claim(s) of work taken back"),
        "{said}"
    );
    let before = std::fs::read(&archive_before).unwrap();
    let after = std::fs::read(&archive_after).unwrap();
    let blob_content = b"a.txt\n";
    let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(
        has(&before, blob_content),
        "the control: the archive made before holds the blob"
    );
    assert!(
        !has(&after, blob_content),
        "the archive made after holds no blob that was taken back"
    );
    // What a repository made from each archive holds: the claims travel in the one made before and not in the one made after.
    let made_from = |tag: &str, archive: &Path| {
        let fresh = Actor::new(tag);
        support::init(&fresh.dir);
        fresh.ok(&["format", "upgrade", "--to", "12"]);
        fresh.ok(&[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &owner.key_field("maintainer", "key id: "),
            "--public-key",
            &owner.key_field("maintainer", "public key: "),
        ]);
        fresh.ok(&[
            "archive",
            "import",
            &archive.display().to_string(),
            "--adopt",
        ]);
        fresh
    };
    let from_before = made_from("learn-fresh-before", &archive_before);
    assert_eq!(
        from_before.pending().len(),
        2,
        "the control: the archive made before carries the claims"
    );
    let from_after = made_from("learn-fresh-after", &archive_after);
    assert!(
        from_after.pending().is_empty(),
        "a repository made from the archive made after has nothing pending"
    );
    let said = from_after.ok(&["sync", "pending"]);
    assert!(
        !said.contains("taken back here"),
        "it has no log entry of its own: {said}"
    );
}

/// **Accepting again brings it back, also when nothing new is stored**: the same artifact, accepted again, says the claims are pending again, says nothing was new, and the patches
/// are pending; the claim then seals. Fails if a second accept leaves the work taken back (the content is held, so no object is written) or does not say so.
#[test]
fn accepting_the_artifact_again_brings_it_back_also_when_nothing_is_new() {
    let (owner, _c, artifact) = world("back", true, &["a.txt", "b.txt"]);
    accept(&owner, &artifact);
    let ids = owner.pending();
    let mut args = vec!["sync", "unaccept"];
    args.extend(ids.iter().map(String::as_str));
    owner.ok(&args);
    assert!(owner.pending().is_empty());
    let said = accept(&owner, &artifact);
    assert!(said.contains("new objects: 0"), "{said}");
    assert!(
        said.contains("accepted again: 2 claim(s)")
            && said.contains("nothing in this artifact was new"),
        "{said}"
    );
    let mut now = owner.pending();
    now.sort();
    let mut was = ids.clone();
    was.sort();
    assert_eq!(now, was);
    let json = owner.ok(&[
        "sync",
        "accept",
        &artifact.display().to_string(),
        "--format",
        "json",
    ]);
    assert!(
        json.contains("\"accepted_again_claims\": []"),
        "a third accept brings back nothing: {json}"
    );
    // and the first claim seals
    let claim = ordered(&owner)[0].1.clone();
    owner.ok(&["sync", "seal", "heads/main", "--claim", &claim]);
}

/// The paths whose bytes differ between two `store_bytes` maps.
fn changed(
    before: &std::collections::BTreeMap<PathBuf, Vec<u8>>,
    after: &std::collections::BTreeMap<PathBuf, Vec<u8>>,
) -> Vec<String> {
    let mut paths: std::collections::BTreeSet<&PathBuf> = before.keys().collect();
    paths.extend(after.keys());
    paths
        .into_iter()
        .filter(|path| before.get(*path) != after.get(*path))
        .map(|path| path.display().to_string())
        .collect()
}

// ---- a log that does not read ---------------------------------------------------------------------

pub(crate) fn log_path(actor: &Actor) -> PathBuf {
    actor.dir.join(".prikk/unaccepted.container")
}

/// A format-12 owner who accepted three claims and took back the last, then the first two (**two records**, so that a byte changed in the first is damage inside the file).
pub(crate) fn two_records(tag: &str) -> (Actor, Actor, PathBuf, Vec<String>, String) {
    let (owner, colleague, artifact) = world(tag, true, &["a.txt", "b.txt", "c.txt"]);
    accept(&owner, &artifact);
    let first_claim = ordered(&owner)[0].1.clone();
    let [a, b, c] = chain(&owner);
    owner.ok(&["sync", "unaccept", &c]);
    owner.ok(&["sync", "unaccept", &a, &b]);
    (owner, colleague, artifact, vec![a, b, c], first_claim)
}

/// **A torn tail (a stopped append) stops every writer before its first write, naming `doctor --repair-tails`; readers that take no lock go on.** `sync accept` and `sync unaccept` refuse
/// with the store byte for byte as it was; `sync pending`, `show` and `verify` do not call it damage... `verify` says the tail, `doctor --repair-tails` removes it, and then both writers work.
/// Fails if a writer appends behind the tail, a reader refuses, or the sentence names no way out.
#[test]
fn a_torn_tail_stops_the_writers_naming_repair_tails_and_not_the_readers() {
    let (owner, colleague, artifact, ids, _claim) = two_records("torn");
    // an artifact with work that is new here, so that an accept that went on would write objects before it met the tail
    colleague.work("later.txt");
    colleague.seal();
    let newer = artifact_of(&owner, &colleague, "torn-newer");
    let log = log_path(&owner);
    let mut bytes = std::fs::read(&log).unwrap();
    let cut = bytes[..7].to_vec();
    bytes.extend_from_slice(&cut);
    std::fs::write(&log, &bytes).unwrap();
    let before = support::store_bytes(&owner.dir);
    for args in [
        vec!["sync", "accept", artifact.to_str().unwrap()],
        vec!["sync", "accept", newer.to_str().unwrap()],
        vec!["sync", "unaccept", ids[0].as_str()],
    ] {
        let said = owner.refused(&args);
        assert!(
            said.contains("prikk doctor --repair-tails"),
            "{args:?}: {said}"
        );
        assert_eq!(
            support::store_bytes(&owner.dir),
            before,
            "{args:?} wrote nothing"
        );
    }
    // readers
    let pending = owner.ok(&["sync", "pending"]);
    assert!(
        pending.contains("taken back here: 3 patch(es)"),
        "{pending}"
    );
    owner.ok(&["show", &ids[0]]);
    let verified = owner.run(&["verify"]);
    assert!(
        text_of(&verified).contains("unaccepted log"),
        "{}",
        text_of(&verified)
    );
    // the way out
    owner.ok(&["doctor", "--repair-tails"]);
    support::ok(&support::verify(&owner.dir), "verify after the repair");
    let said = accept(&owner, &artifact);
    assert!(said.contains("accepted again: 3 claim(s)"), "{said}");
}

/// **A log damaged inside, and a log that is not there, are never read as "nothing was taken back".** `sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept` and `archive export`
/// refuse naming `doctor --unaccept-all`, and write nothing; `show` goes on and says it is not known whether the patch is still accepted; `verify` runs the rest and exits 1 naming the
/// log; `commit`, `log` and `bundle export` do not read it. Fails if any of them reads the log as empty (the taken-back work would be pending again).
#[test]
fn a_damaged_or_missing_log_is_never_read_as_nothing_taken_back() {
    for missing in [false, true] {
        let tag = if missing { "missing" } else { "damaged" };
        let (owner, _colleague, artifact, ids, first_claim) = two_records(tag);
        let log = log_path(&owner);
        if missing {
            std::fs::remove_file(&log).unwrap();
        } else {
            let mut bytes = std::fs::read(&log).unwrap();
            let middle = bytes.len() / 4;
            bytes[middle] ^= 0xFF;
            std::fs::write(&log, &bytes).unwrap();
        }
        let before = support::store_bytes_but_the_caches(&owner.dir);
        let out = owner.dir.join("x.prepo").display().to_string();
        let claim = first_claim.clone();
        for args in [
            vec!["sync", "pending"],
            vec!["sync", "pending", "--format", "json"],
            vec!["sync", "seal", "heads/main", "--claim", claim.as_str()],
            vec!["sync", "accept", artifact.to_str().unwrap()],
            vec!["sync", "unaccept", ids[0].as_str()],
            vec!["archive", "export", out.as_str()],
        ] {
            let said = owner.refused(&args);
            assert!(
                said.contains("prikk doctor --unaccept-all"),
                "{tag} {args:?}: {said}"
            );
            if missing {
                assert!(said.contains("is missing"), "{tag} {args:?}: {said}");
            }
        }
        assert_eq!(
            changed(&before, &support::store_bytes_but_the_caches(&owner.dir)),
            Vec::<String>::new(),
            "{tag}: every refusal wrote nothing (a derived cache aside)"
        );
        // show goes on
        let shown = owner.ok(&["show", &ids[0]]);
        assert!(
            shown.contains("not known whether it is still accepted here"),
            "{tag}: {shown}"
        );
        // verify: the rest of its stages run, and the log is named
        let verified = owner.run(&["verify"]);
        assert_eq!(verified.status.code(), Some(1), "{tag}");
        assert!(
            text_of(&verified).contains("unaccepted log"),
            "{tag}: {}",
            text_of(&verified)
        );
        // what does not read it
        owner.ok(&["log", "--ref", "heads/main"]);
        owner.ok(&["status"]);
        // the plan lists and writes nothing
        let plan = owner.ok(&["doctor", "--unaccept-all", "--plan-only"]);
        assert!(
            plan.contains("would take back 3 claim(s) naming 3 patch(es)")
                && plan.contains("accepted work that you still wanted is no longer pending either")
                && plan.contains("plan only -- nothing written"),
            "{tag}: {plan}"
        );
        for id in &ids {
            assert!(plan.contains(id), "{tag}: the plan lists patch {id}");
        }
        assert_eq!(
            changed(&before, &support::store_bytes_but_the_caches(&owner.dir)),
            Vec::<String>::new(),
            "{tag}: the plan wrote nothing"
        );
        // the run: the damaged file is kept, a new log is written, nothing is pending, nothing returns
        let done = owner.ok(&["doctor", "--unaccept-all"]);
        assert!(done.contains("took back 3 claim(s)"), "{tag}: {done}");
        if missing {
            assert!(done.contains("there was no file to keep"), "{tag}: {done}");
        } else {
            assert!(done.contains("the damaged file is kept"), "{tag}: {done}");
            let listed = owner.ok(&["doctor", "--recovery-list"]);
            assert!(listed.contains("unaccepted"), "{tag}: {listed}");
        }
        support::ok(&support::verify(&owner.dir), "verify after the way out");
        let pending = owner.ok(&["sync", "pending"]);
        assert!(
            pending.starts_with("pending (accepted, unsealed) patches: 0"),
            "{tag}: {pending}"
        );
        assert!(
            pending.contains("taken back here: 3 patch(es)"),
            "{tag}: {pending}"
        );
        // and a sound log is no case for it
        let said = owner.refused(&["doctor", "--unaccept-all"]);
        assert!(
            said.contains("reads sound") && said.contains("prikk sync unaccept"),
            "{tag}: {said}"
        );
        // accepting again brings the work back
        accept(&owner, &artifact);
        assert_eq!(owner.pending().len(), 3, "{tag}");
    }
}

/// **The way out refuses a log that only has a torn tail (naming `--repair-tails`), and below format 12.** Fails if it rewrites a log that holds a tail.
#[test]
fn unaccept_all_refuses_a_torn_tail_and_a_repository_below_12() {
    let (owner, _colleague, _artifact, _ids, _claim) = two_records("unaccept-all-torn");
    let log = log_path(&owner);
    let mut bytes = std::fs::read(&log).unwrap();
    let cut = bytes[..5].to_vec();
    bytes.extend_from_slice(&cut);
    std::fs::write(&log, &bytes).unwrap();
    let before = support::store_bytes(&owner.dir);
    let said = owner.refused(&["doctor", "--unaccept-all"]);
    assert!(said.contains("prikk doctor --repair-tails"), "{said}");
    assert_eq!(support::store_bytes(&owner.dir), before);
    // below 12
    let (ten, _c, _a) = world("unaccept-all-ten", false, &["a.txt"]);
    let said = ten.refused(&["doctor", "--unaccept-all"]);
    assert!(said.contains("format 12"), "{said}");
    let said = ten.refused(&["sync", "unaccept", &"ab".repeat(32)]);
    assert!(
        said.contains("needs repository format 12")
            && said.contains("prikk format upgrade --to 12"),
        "{said}"
    );
}

/// **The marker and the log**: `format upgrade --to 12` makes the log before it moves the marker; a **lost marker on a repository that holds the log is restored as 12** (the file proves
/// 12, as a retirement record does: before 0.72.0 it would have been restored as 10, and the repository would have read a log it was meant to ignore); an upgrade **stopped between the
/// log and the marker** leaves a sound format-10 repository with an empty log beside it, in which every command works and the upgrade run again finishes. Fails if the restored number is
/// 10, if a command refuses beside the stray log, or if the upgrade replaces a log that holds records.
#[test]
fn the_log_proves_format_12_and_a_stopped_upgrade_leaves_a_working_repository() {
    // the upgrade makes the log
    let (owner, _c, _a) = world("marker", false, &["a.txt"]);
    assert!(!log_path(&owner).exists());
    owner.ok(&["format", "upgrade", "--to", "12"]);
    assert!(log_path(&owner).is_file(), "the upgrade made the log");
    let empty_log = std::fs::read(log_path(&owner)).unwrap();
    // a lost marker, restored as 12 by the file
    std::fs::write(owner.dir.join(".prikk/FORMAT"), b"x").unwrap();
    let said = owner.ok(&["format", "upgrade"]);
    assert!(said.contains("12"), "{said}");
    assert_eq!(
        std::fs::read(owner.dir.join(".prikk/FORMAT")).unwrap(),
        b"12\n"
    );
    support::ok(&support::verify(&owner.dir), "verify after the restore");
    // a stopped upgrade: format 10 and the empty log beside it
    let (stopped, _c2, artifact) = world("stopped", false, &["a.txt", "b.txt"]);
    std::fs::write(log_path(&stopped), &empty_log).unwrap();
    assert_eq!(
        std::fs::read(stopped.dir.join(".prikk/FORMAT")).unwrap(),
        b"10\n"
    );
    support::ok(
        &support::verify(&stopped.dir),
        "verify beside the stray log",
    );
    accept(&stopped, &artifact);
    assert_eq!(stopped.pending().len(), 2);
    stopped.ok(&["status"]);
    stopped.ok(&[
        "archive",
        "export",
        &stopped.dir.join("s.prepo").display().to_string(),
    ]);
    stopped.ok(&["format", "upgrade", "--to", "12"]);
    assert_eq!(
        std::fs::read(stopped.dir.join(".prikk/FORMAT")).unwrap(),
        b"12\n"
    );
    // the upgrade run again over a log that holds records keeps it
    let [a, b] = [stopped.pending()[0].clone(), stopped.pending()[1].clone()];
    let _ = (&a, &b);
    let ids = stopped.pending();
    let mut args = vec!["sync", "unaccept"];
    args.extend(ids.iter().map(String::as_str));
    stopped.ok(&args);
    let with_records = std::fs::read(log_path(&stopped)).unwrap();
    stopped.ok(&["format", "upgrade", "--to", "12"]);
    assert_eq!(std::fs::read(log_path(&stopped)).unwrap(), with_records);
    // 0.73.0: an unreadable file where the log goes: the upgrade restores the marker whatever the log holds (the log is the architect's finding F1: nothing says *move it aside*, and the
    // bytes are not touched), and says the log's own way out, which is `prikk doctor --unaccept-all`
    let (broken, _c3, _a3) = world("broken-stray", false, &["a.txt"]);
    // **damage, not an incomplete end** (RFC 164 Rule A: an invalid record is damage where a sound one follows it): a record of the log above with a byte flipped, and the whole record again behind it
    // (the incomplete end is `--repair-tails`' case, tried in `part8_the_log_of_work_taken_back_is_never_ignored`)
    let mut planted = with_records.clone();
    *planted.get_mut(60).expect("a record body") ^= 0x55;
    planted.extend_from_slice(&with_records);
    std::fs::write(log_path(&broken), &planted).unwrap();
    let said = broken.ok(&["format", "upgrade", "--to", "12"]);
    assert!(
        said.contains("prikk doctor --unaccept-all"),
        "the output names the log's own way out: {said}"
    );
    assert!(
        !said.contains("move it aside"),
        "no sentence says to move it aside: {said}"
    );
    assert_eq!(
        std::fs::read(log_path(&broken)).unwrap(),
        planted,
        "the log's bytes are untouched"
    );
    assert_eq!(
        std::fs::read(broken.dir.join(".prikk/FORMAT")).unwrap(),
        b"12\n",
        "the marker is restored"
    );
}

/// **A later artifact from the same branch brings taken-back work back** (RFC 175: it is not only the same artifact). Three claims are accepted and taken back; the sender then makes
/// one more patch on top and a new artifact; accepting **that one** puts all three back in the pending list, beside the new patch, and says `accepted again: 3 claim(s)`. And the
/// sentence a person reads when taking work back says so, and says how to keep it away. Fails if the later artifact leaves the work taken back (the old sentence), or if the sentences
/// still say *only* the same artifact.
#[test]
fn a_later_artifact_from_the_same_branch_brings_the_work_back_and_the_sentences_say_so() {
    let (owner, colleague, artifact) = world("later", true, &["a.txt", "b.txt", "c.txt"]);
    accept(&owner, &artifact);
    let ids = owner.pending();
    assert_eq!(ids.len(), 3);
    let mut args = vec!["sync", "unaccept"];
    args.extend(ids.iter().map(String::as_str));
    let said = owner.ok(&args);
    assert!(
        said.contains("an artifact that carries it")
            && said.contains("a later one from the same branch")
            && said.contains("do not accept from that branch")
            && said.contains("look at `prikk sync pending` before you seal")
            && said.contains("keep the artifact"),
        "{said}"
    );
    assert!(owner.pending().is_empty());
    let shown = owner.ok(&["show", &ids[0]]);
    assert!(
        shown.contains("a later one from the same branch"),
        "show says it too: {shown}"
    );
    assert!(
        owner
            .ok(&["sync", "pending"])
            .contains("an artifact that carries them brings them back"),
        "the pending line says it"
    );
    colleague.work("later.txt");
    colleague.seal();
    let newer = artifact_of(&owner, &colleague, "later-newer");
    let said = accept(&owner, &newer);
    assert!(said.contains("accepted again: 3 claim(s)"), "{said}");
    let now = owner.pending();
    assert_eq!(now.len(), 4, "the three and the new patch: {now:?}");
    for id in &ids {
        assert!(now.contains(id), "{id} is pending again");
    }
}
