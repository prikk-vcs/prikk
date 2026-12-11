//! 0.60.0 J-1a (RFC 174 §3; J2a ruling 6): **exactly one JSON document on stdout, for every case of every JSON form** -- and a refusal of any
//! command with a JSON form is a `refusal-v1`, printed from one place, only when nothing else was written to stdout.
//!
//! The cases are J1's (`.git-exclude/logs/0.59.0-J1/refusals.sh`, 47 cases) plus one per command J1 found printing nothing, plus the three the
//! seam exists for: a report that exits 1 (`verify` on a damaged store, `worktree-status` on a dirty tree, `trust maintainer check` of an id that is
//! not adopted) must be followed by **no** second document.
//!
//! **Red control (the named assertion `no_second_document_after_a_report`):** make `refusal::due_document` ignore whether stdout was written, and
//! the three report cases print a report and then a `refusal-v1`: the count is 2 and this fails.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

/// The top-level JSON values in `text`, in order, or `None` if anything other than whitespace sits between or after them (a stray line of prose, a
/// second document glued on). Strings and escapes are skipped, so braces inside a message do not count.
pub(crate) fn documents(text: &str) -> Option<Vec<&str>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b' ' | b'\n' | b'\r' | b'\t' => at += 1,
            b'{' => {
                let start = at;
                let mut depth = 0usize;
                let mut in_string = false;
                let mut escaped = false;
                while at < bytes.len() {
                    let byte = bytes[at];
                    at += 1;
                    if in_string {
                        if escaped {
                            escaped = false;
                        } else if byte == b'\\' {
                            escaped = true;
                        } else if byte == b'"' {
                            in_string = false;
                        }
                        continue;
                    }
                    match byte {
                        b'"' => in_string = true,
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if depth != 0 {
                    return None;
                }
                found.push(&text[start..at]);
            }
            _ => return None,
        }
    }
    Some(found)
}

/// The **value** of the string `"key": "..."` in a document (first occurrence at any depth; the fields read here are top-level): the text up to the
/// closing quote that is not escaped, with the JSON escapes decoded (`\"`, `\\`, `\/`, `\b`, `\f`, `\n`, `\r`, `\t`, `\uXXXX`). **Not the raw slice:** a Windows path
/// in a message is written with doubled backslashes, and a message may carry an escaped quote, so a raw slice is not what stderr says (the J-1a test
/// that compared the two failed on Windows for that reason).
pub(crate) fn string_field(document: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\": \"");
    let start = document.find(&needle)? + needle.len();
    unescape_json_string(&document[start..])
}

/// The decoded text of a JSON string whose opening quote is already consumed, up to its closing quote; `None` if the string never closes or an escape is
/// malformed.
pub(crate) fn unescape_json_string(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let unit = u32::from_str_radix(&hex, 16).ok()?;
                    // A surrogate pair is two escapes.
                    if (0xD800..0xDC00).contains(&unit) {
                        if chars.next()? != '\\' || chars.next()? != 'u' {
                            return None;
                        }
                        let low: String = chars.by_ref().take(4).collect();
                        let low = u32::from_str_radix(&low, 16).ok()?;
                        out.push(char::from_u32(
                            0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00),
                        )?);
                    } else {
                        out.push(char::from_u32(unit)?);
                    }
                }
                _ => return None,
            },
            other => out.push(other),
        }
    }
}

pub(crate) struct Fixture {
    pub(crate) repo: PathBuf,
    pub(crate) not_a_repo: PathBuf,
    pub(crate) archive: PathBuf,
    pub(crate) bundle: PathBuf,
    pub(crate) garbage: PathBuf,
    /// A repository that holds `remotes/heads/main`, received from `bundle` (0.60.0 J-2c: `log --paths` refuses a received ref).
    pub(crate) received: PathBuf,
    /// A repository with `heads/main` and a branch `heads/other` whose block is in no history of `heads/main` (0.60.0 J-2d: `log --after` refuses it).
    pub(crate) diverged: PathBuf,
    pub(crate) foreign_block: String,
    pub(crate) block: String,
    pub(crate) patch: String,
}

pub(crate) fn text(output: &Output) -> (String, String, i32) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

pub(crate) fn fixture() -> Fixture {
    let repo = support::unique_repo("j1a-seam");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "g1");
    support::generation(&repo, "heads/main", "a.txt", b"one\ntwo\n", "g2");
    let log = support::prikk(&repo)
        .args(["log", "--format", "json"])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&log.stdout).into_owned();
    let block = string_field(&log, "block_id").unwrap().to_string();
    let patch = string_field(&log, "patch_id").unwrap().to_string();
    let scratch = support::unique_repo("j1a-seam-files");
    let archive = scratch.join("a.archive");
    support::ok(
        &support::prikk(&repo)
            .args(["archive", "export", archive.to_str().unwrap()])
            .output()
            .unwrap(),
        "archive export",
    );
    let bundle = scratch.join("b.bundle");
    support::ok(
        &support::prikk(&repo)
            .args([
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ])
            .output()
            .unwrap(),
        "bundle export",
    );
    let garbage = scratch.join("garbage.bin");
    std::fs::write(&garbage, b"garbage").unwrap();
    let received = support::unique_repo("j1a-seam-received");
    support::init(&received);
    support::ok(
        &support::prikk(&received)
            .args(["bundle", "import", "--input", bundle.to_str().unwrap()])
            .output()
            .unwrap(),
        "bundle import",
    );
    let diverged = support::unique_repo("j1a-seam-diverged");
    support::init(&diverged);
    support::generation(&diverged, "heads/main", "a.txt", b"one\n", "g1");
    support::ok(
        &support::branch_create(&diverged, "heads/other", "heads/main"),
        "branch other",
    );
    std::fs::write(diverged.join("o.txt"), b"other\n").unwrap();
    support::ok(
        &support::commit(&diverged, "heads/other", "o1"),
        "commit other",
    );
    support::ok(&support::seal(&diverged, "heads/other"), "seal other");
    let foreign = support::prikk(&diverged)
        .args([
            "log",
            "--ref",
            "heads/other",
            "--limit",
            "1",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    let foreign_block = string_field(&String::from_utf8_lossy(&foreign.stdout), "block_id")
        .unwrap()
        .to_string();
    Fixture {
        repo,
        not_a_repo: support::unique_repo("j1a-seam-empty"),
        archive,
        bundle,
        garbage,
        received,
        diverged,
        foreign_block,
        block,
        patch,
    }
}

pub(crate) fn run(dir: &Path, args: &[&str]) -> Output {
    support::prikk(dir).args(args).output().unwrap()
}

pub(crate) fn nothing_installed(dir: &Path) {
    // `unique_repo` makes the directory; a not-a-repository case needs one with no `.prikk`.
    assert!(!dir.join(".prikk").exists());
}

/// **Every JSON form, answering: exit 0, one document, and it is not a refusal.**
#[test]
fn every_json_form_that_answers_prints_exactly_one_document() {
    let f = fixture();
    let path = |p: &Path| p.to_str().unwrap().to_string();
    let missing_ok = path(&f.archive);
    let cases: Vec<(&str, Vec<String>)> = vec![
        (
            "status",
            vec!["status".into(), "--format".into(), "json".into()],
        ),
        (
            "worktree-status",
            vec!["worktree-status".into(), "--format".into(), "json".into()],
        ),
        ("log", vec!["log".into(), "--format".into(), "json".into()]),
        (
            "show block",
            vec![
                "show".into(),
                f.block.clone(),
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "show patch",
            vec![
                "show".into(),
                f.patch.clone(),
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "diff",
            vec!["diff".into(), "--format".into(), "json".into()],
        ),
        (
            "tree",
            vec!["tree".into(), "--format".into(), "json".into()],
        ),
        (
            "cat",
            vec![
                "cat".into(),
                "--path".into(),
                "a.txt".into(),
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "checkout patch-plan",
            vec![
                "checkout".into(),
                "--patch-plan".into(),
                "--format".into(),
                "json".into(),
                "--content-path".into(),
                "a.txt".into(),
            ],
        ),
        (
            "branch",
            vec!["branch".into(), "--format".into(), "json".into()],
        ),
        ("tag", vec!["tag".into(), "--format".into(), "json".into()]),
        (
            "key status",
            vec![
                "key".into(),
                "status".into(),
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "sync pending",
            vec![
                "sync".into(),
                "pending".into(),
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "trust list",
            vec![
                "trust".into(),
                "maintainer".into(),
                "list".into(),
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "verify",
            vec!["verify".into(), "--format".into(), "json".into()],
        ),
        (
            "archive verify",
            vec![
                "archive".into(),
                "verify".into(),
                missing_ok,
                "--format".into(),
                "json".into(),
            ],
        ),
        (
            "bundle preview",
            vec![
                "bundle".into(),
                "preview".into(),
                "--input".into(),
                path(&f.bundle),
                "--format".into(),
                "json".into(),
            ],
        ),
    ];
    let mut count = 0;
    for (name, args) in &cases {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (stdout, stderr, code) = text(&run(&f.repo, &refs));
        let docs = documents(&stdout)
            .unwrap_or_else(|| panic!("{name}: stdout is not one document: {stdout:?}"));
        assert_eq!(docs.len(), 1, "{name}: {stdout}");
        assert_eq!(code, 0, "{name}: exit {code}, stderr {stderr}");
        assert_ne!(
            string_field(docs[0], "schema_version").as_deref(),
            Some("refusal-v1"),
            "{name}"
        );
        count += 1;
    }
    assert_eq!(count, cases.len());
}

/// **Every refusal of a command with a JSON form, by case: exit 1, one `refusal-v1` with the expected id, the message exactly stderr's, and the
/// document in the one shape.** The twelve commands J1 found printing nothing are in here (`status`, `worktree-status`, `log`, `diff`, `tree`,
/// `checkout --patch-plan`, `branch`, `tag`, `sync pending`, `verify`, `trust maintainer list`, `trust maintainer add`), as are `show`, `archive`
/// and `bundle`, and the five that already printed one (`extract`, `cat`, `bundle import`, `archive import`, `trust maintainer add`).
/// One refusal case: (name, directory, args, `command` field, id). **The conformance cases** (0.60.0 J-1b): the one table every refusal assertion reads, and
/// the table the page's list of where `refused` can appear is generated from (`j1b_details_and_the_store`).
pub(crate) type RefusalCase = (
    &'static str,
    PathBuf,
    Vec<String>,
    &'static str,
    &'static str,
);

pub(crate) fn refusal_cases(f: &Fixture) -> Vec<RefusalCase> {
    let zeros = "0".repeat(64);
    let garbage = f.garbage.to_str().unwrap().to_string();
    let nope = f
        .garbage
        .with_file_name("nope.bin")
        .to_str()
        .unwrap()
        .to_string();
    let odd = f
        .garbage
        .with_file_name("back\\slash\"quote.bin")
        .to_str()
        .unwrap()
        .to_string();
    let archive = f.archive.to_str().unwrap().to_string();
    let dest = f
        .garbage
        .with_file_name("dest-extract")
        .to_str()
        .unwrap()
        .to_string();

    // (name, directory, args, command field, id)
    let r =
        |name: &'static str, dir: &Path, args: &[&str], command: &'static str, id: &'static str| {
            (
                name,
                dir.to_path_buf(),
                args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>(),
                command,
                id,
            )
        };
    let (nr, re) = (&f.not_a_repo, &f.repo);
    vec![
        r(
            "status, no repository",
            nr,
            &["status", "--format", "json"],
            "status",
            "not-a-repository",
        ),
        r(
            "worktree-status, no repository",
            nr,
            &["worktree-status", "--format", "json"],
            "worktree-status",
            "not-a-repository",
        ),
        r(
            "log, no repository",
            nr,
            &["log", "--format", "json"],
            "log",
            "not-a-repository",
        ),
        r(
            "diff, no repository",
            nr,
            &["diff", "--format", "json"],
            "diff",
            "not-a-repository",
        ),
        r(
            "tree, no repository",
            nr,
            &["tree", "--format", "json"],
            "tree",
            "not-a-repository",
        ),
        r(
            "checkout, no repository",
            nr,
            &[
                "checkout",
                "--patch-plan",
                "--format",
                "json",
                "--content-path",
                "a.txt",
            ],
            "checkout",
            "not-a-repository",
        ),
        r(
            "branch, no repository",
            nr,
            &["branch", "--format", "json"],
            "branch",
            "not-a-repository",
        ),
        r(
            "tag, no repository",
            nr,
            &["tag", "--format", "json"],
            "tag",
            "not-a-repository",
        ),
        r(
            "sync pending, no repository",
            nr,
            &["sync", "pending", "--format", "json"],
            "sync-pending",
            "not-a-repository",
        ),
        r(
            "verify, no repository",
            nr,
            &["verify", "--format", "json"],
            "verify",
            "not-a-repository",
        ),
        r(
            "trust list, no repository",
            nr,
            &["trust", "maintainer", "list", "--format", "json"],
            "trust-maintainer-list",
            "not-a-repository",
        ),
        r(
            "trust add, no repository",
            nr,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ed25519-x",
                "--public-key",
                &zeros,
                "--format",
                "json",
            ],
            "trust-maintainer-add",
            "not-a-repository",
        ),
        r(
            "show, no repository",
            nr,
            &["show", &zeros, "--format", "json"],
            "show",
            "not-a-repository",
        ),
        r(
            "cat, no repository",
            nr,
            &["cat", "--path", "a.txt", "--format", "json"],
            "cat",
            "not-a-repository",
        ),
        r(
            "extract, no repository",
            nr,
            &["extract", "--ref", "heads/main", &dest, "--format", "json"],
            "extract",
            "not-a-repository",
        ),
        r(
            "log, absent ref",
            re,
            &["log", "--ref", "heads/nope", "--format", "json"],
            "log",
            "point-not-found",
        ),
        // A well-formed point of the wrong kind (a patch id where a block is wanted) is `point-not-found` in every reader (0.60.0 J-1c; `extract` and `cat` have
        // said it since 0.54.0 and 0.57.0). Before J-1c the four readers below printed `refused`, and this table's `refused` list had them.
        r(
            "log, a patch id as the ref",
            re,
            &["log", "--ref", f.patch.as_str(), "--format", "json"],
            "log",
            "point-not-found",
        ),
        r(
            "worktree-status, a patch id as the ref",
            re,
            &[
                "worktree-status",
                "--ref",
                f.patch.as_str(),
                "--format",
                "json",
            ],
            "worktree-status",
            "point-not-found",
        ),
        r(
            "diff, a patch id as the ref",
            re,
            &["diff", "--from", f.patch.as_str(), "--format", "json"],
            "diff",
            "point-not-found",
        ),
        r(
            "tree, a patch id as the ref",
            re,
            &["tree", "--ref", f.patch.as_str(), "--format", "json"],
            "tree",
            "point-not-found",
        ),
        r(
            "cat, a patch id as the ref",
            re,
            &[
                "cat",
                "--path",
                "a.txt",
                "--ref",
                f.patch.as_str(),
                "--format",
                "json",
            ],
            "cat",
            "point-not-found",
        ),
        r(
            "worktree-status, absent ref",
            re,
            &["worktree-status", "--ref", "heads/nope", "--format", "json"],
            "worktree-status",
            "point-not-found",
        ),
        r(
            "diff, absent ref",
            re,
            &["diff", "--from", "heads/nope", "--format", "json"],
            "diff",
            "point-not-found",
        ),
        r(
            "tree, absent ref",
            re,
            &["tree", "--ref", "heads/nope", "--format", "json"],
            "tree",
            "point-not-found",
        ),
        r(
            "checkout, absent ref",
            re,
            &[
                "checkout",
                "--patch-plan",
                "--format",
                "json",
                "--content-path",
                "a.txt",
                "--ref",
                "heads/nope",
            ],
            "checkout",
            "point-not-found",
        ),
        r(
            "cat, absent ref",
            re,
            &[
                "cat",
                "--path",
                "a.txt",
                "--ref",
                "heads/nope",
                "--format",
                "json",
            ],
            "cat",
            "point-not-found",
        ),
        r(
            "extract, absent ref",
            re,
            &["extract", "--ref", "heads/nope", &dest, "--format", "json"],
            "extract",
            "point-not-found",
        ),
        r(
            "show, absent object",
            re,
            &["show", &zeros, "--format", "json"],
            "show",
            "object-not-found",
        ),
        r(
            "cat, absent path",
            re,
            &["cat", "--path", "nope.txt", "--format", "json"],
            "cat",
            "path-not-found",
        ),
        r(
            "extract, absent claim",
            re,
            &["extract", "--claim", &zeros, &dest, "--format", "json"],
            "extract",
            "claim-not-found",
        ),
        r(
            "archive verify, absent file",
            re,
            &["archive", "verify", &nope, "--format", "json"],
            "archive-verify",
            "input-not-found",
        ),
        r(
            "archive import, absent file",
            re,
            &["archive", "import", &nope, "--format", "json"],
            "archive-import",
            "input-not-found",
        ),
        r(
            "bundle preview, absent file",
            re,
            &["bundle", "preview", "--input", &nope, "--format", "json"],
            "bundle-preview",
            "input-not-found",
        ),
        r(
            "bundle import, absent file",
            re,
            &["bundle", "import", "--input", &nope, "--format", "json"],
            "bundle-import",
            "input-not-found",
        ),
        // A name with a backslash and a quote: the document escapes both (`\\`, `\"`), stderr says them as they are. On Windows every path is such a message;
        // here it is one on every platform, so the comparison of the document's message with stderr is held where the local gates run.
        r(
            "bundle import, absent file named with a backslash and a quote",
            re,
            &["bundle", "import", "--input", &odd, "--format", "json"],
            "bundle-import",
            "input-not-found",
        ),
        r(
            "archive verify, undecodable file",
            re,
            &["archive", "verify", &garbage, "--format", "json"],
            "archive-verify",
            "input-undecodable",
        ),
        r(
            "archive import, undecodable file",
            re,
            &["archive", "import", &garbage, "--format", "json"],
            "archive-import",
            "input-undecodable",
        ),
        r(
            "bundle preview, undecodable file",
            re,
            &["bundle", "preview", "--input", &garbage, "--format", "json"],
            "bundle-preview",
            "input-undecodable",
        ),
        r(
            "bundle import, undecodable file",
            re,
            &["bundle", "import", "--input", &garbage, "--format", "json"],
            "bundle-import",
            "input-undecodable",
        ),
        r(
            "archive export, output exists",
            re,
            &["archive", "export", &archive, "--format", "json"],
            "archive-export",
            "destination-exists",
        ),
        r(
            "log --after, a block of another branch",
            &f.diverged,
            &[
                "log",
                "--ref",
                "heads/main",
                "--after",
                &f.foreign_block,
                "--format",
                "json",
            ],
            "log",
            "not-an-ancestor",
        ),
        r(
            "log --after, a received ref",
            &f.received,
            &[
                "log",
                "--ref",
                "remotes/heads/main",
                "--after",
                &f.block,
                "--format",
                "json",
            ],
            "log",
            "refused",
        ),
        r(
            "log --paths, a received ref",
            &f.received,
            &[
                "log",
                "--ref",
                "remotes/heads/main",
                "--paths",
                "--format",
                "json",
            ],
            "log",
            "refused",
        ),
        r(
            "trust add, malformed key",
            re,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ed25519-zzz",
                "--public-key",
                "nothex",
                "--format",
                "json",
            ],
            "trust-maintainer-add",
            // 0.67.0 Series 3 C9: its own id (it was the fallback `refused`).
            "maintainer-public-key-malformed",
        ),
    ]
}

#[test]
fn every_refusal_of_a_json_form_is_one_refusal_document_with_its_id() {
    let f = fixture();
    nothing_installed(&f.not_a_repo);
    let cases = refusal_cases(&f);
    for (name, dir, args, command, id) in &cases {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (stdout, stderr, code) = text(&run(dir, &refs));
        assert_eq!(
            code, 1,
            "{name}: exit {code}; stdout {stdout}; stderr {stderr}"
        );
        let docs = documents(&stdout)
            .unwrap_or_else(|| panic!("{name}: stdout is not documents: {stdout:?}"));
        assert_eq!(docs.len(), 1, "{name}: {stdout}");
        let doc = docs[0];
        assert!(
            doc.starts_with(&format!(
                "{{\"schema_version\": \"refusal-v1\", \"command\": \"{command}\", \"refusal\": \"{id}\", \"reason\": null, \"message\": \""
            )),
            "{name}: the document's shape or id: {doc}"
        );
        // 0.60.0 J-1b: `details` is the last field, always written; `null` for an id that defines no object. The claim ids' objects are checked beside
        // their fixtures (`step3f_claim_chain_report.rs`); here only that the one claim id in this table has the object.
        if *id == "claim-not-found" {
            assert!(
                doc.ends_with(&format!(
                    "\"details\": {{\"claim_id\": \"{}\"}}}}",
                    "0".repeat(64)
                )),
                "{name}: claim-not-found names the claim given: {doc}"
            );
        } else {
            assert!(
                doc.ends_with(", \"details\": null}"),
                "{name}: details is null for an id that defines no object: {doc}"
            );
        }
        // The prose stays on stderr beside it, and the document's message is exactly that line.
        let message = string_field(doc, "message").unwrap();
        assert!(
            stderr.contains(&format!("error: {message}")),
            "{name}: stderr {stderr:?} does not carry the document's message {message:?}"
        );
    }
}

/// **A report that exits 1 is followed by no second document.** `verify` on a damaged store, `worktree-status` on a dirty tree and `trust maintainer
/// check` of an id that is not adopted print their report and exit 1; the seam prints a `refusal-v1` only when nothing was written to stdout.
/// **Red control:** `due_document` called with `stdout_untouched = true` always: the count below is 2 for each of the three.
#[test]
fn no_second_document_after_a_report() {
    // A dirty worktree.
    let f = fixture();
    std::fs::write(f.repo.join("a.txt"), b"changed\n").unwrap();
    let (stdout, stderr, code) = text(&run(&f.repo, &["worktree-status", "--format", "json"]));
    let docs = documents(&stdout).unwrap();
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(docs.len(), 1, "a report, and nothing after it: {stdout}");
    assert_eq!(
        string_field(docs[0], "schema_version").as_deref(),
        Some("worktree-status-report-v1")
    );
    assert!(
        stderr.contains("error: worktree has changes against the baseline"),
        "{stderr}"
    );

    // An id that is not adopted.
    let (stdout, _stderr, code) = text(&run(
        &f.repo,
        &[
            "trust",
            "maintainer",
            "check",
            "--key-id",
            "ed25519-nobody",
            "--format",
            "json",
        ],
    ));
    let docs = documents(&stdout).unwrap();
    assert_eq!(code, 1);
    assert_eq!(docs.len(), 1, "a report, and nothing after it: {stdout}");
    assert_eq!(
        string_field(docs[0], "schema_version").as_deref(),
        Some("trust-check-v1")
    );

    // A damaged store: two equal-length blobs swapped, so `verify` finds the disagreement.
    let damaged = support::unique_repo("j1a-seam-damaged");
    support::init(&damaged);
    support::generation(&damaged, "heads/main", "a.txt", b"aaaa\n", "a");
    support::generation(&damaged, "heads/main", "b.txt", b"bbbb\n", "b");
    support::swap_two_equal_length_blob_frames(&damaged);
    let (stdout, stderr, code) = text(&run(&damaged, &["verify", "--format", "json"]));
    assert_eq!(code, 1, "{stderr}");
    let docs = documents(&stdout).unwrap();
    assert_eq!(docs.len(), 1, "a verdict, and nothing after it: {stdout}");
    assert_eq!(
        string_field(docs[0], "schema_version").as_deref(),
        Some("verify-report-v1")
    );
}

/// **A usage error is exit 2 with nothing on stdout**, even when `--format json` was given before the error was found.
#[test]
fn a_usage_error_prints_nothing_on_stdout() {
    let f = fixture();
    for args in [
        vec!["status", "--format", "json", "--nosuchflag"],
        vec!["log", "--limit", "x", "--format", "json"],
        // A malformed point is a usage error in every reader (J-1c): `log` and `worktree-status` moved here from exit 1.
        vec!["log", "--ref", "nothex", "--format", "json"],
        vec!["worktree-status", "--ref", "nothex", "--format", "json"],
        vec!["show", "nothex", "--format", "json"],
        vec!["key", "status", "--role", "nobody", "--format", "json"],
        vec!["verify", "--nosuchflag", "--format", "json"],
    ] {
        let (stdout, stderr, code) = text(&run(&f.repo, &args));
        assert_eq!(code, 2, "{args:?}: {stderr}");
        assert_eq!(stdout, "", "{args:?}");
    }
}

/// **Without `--format json` nothing changes:** the same refusals print no document (the prose on stderr, exit 1, stdout empty).
#[test]
fn without_format_json_a_refusal_prints_no_document() {
    let f = fixture();
    for (dir, args) in [
        (&f.not_a_repo, vec!["status"]),
        (&f.repo, vec!["log", "--ref", "heads/nope"]),
        (
            &f.repo,
            vec![
                "show",
                "0000000000000000000000000000000000000000000000000000000000000000",
            ],
        ),
    ] {
        let (stdout, stderr, code) = text(&run(dir, &args));
        assert_eq!(code, 1, "{args:?}: {stderr}");
        assert_eq!(stdout, "", "{args:?}");
        assert!(stderr.starts_with("error: "), "{stderr}");
    }
}

#[cfg(test)]
mod parser_tests {
    use super::{documents, string_field};

    /// **The reader returns the value, not the raw slice.** A message with a backslash and a quote (a Windows path; a name with a quote) is
    /// written with `\\` and `\"`; the raw slice stops at the first `\"` and keeps the doubled backslashes. **Perturb:** return the raw slice: this fails on every platform.
    #[test]
    fn string_field_decodes_the_json_escapes() {
        let document =
            r#"{"message": "no repo at D:\\a\\_temp \"q\" \u00e9\n\/x\ud83d\ude00", "next": "z"}"#;
        assert_eq!(
            string_field(document, "message").as_deref(),
            Some("no repo at D:\\a\\_temp \"q\" \u{e9}\n/x\u{1f600}")
        );
        assert_eq!(string_field(document, "next").as_deref(), Some("z"));
        assert_eq!(string_field(r#"{"a": "unclosed"#, "a"), None);
        assert_eq!(string_field(r#"{"a": "bad \q"}"#, "a"), None);
    }

    #[test]
    fn the_document_counter_counts_documents_not_braces() {
        assert_eq!(documents("{\"a\": \"}{\"}").unwrap().len(), 1);
        assert_eq!(documents("{\"a\": 1}\n{\"b\": 2}\n").unwrap().len(), 2);
        assert!(documents("{\"a\": 1}\nerror: x").is_none());
        assert!(documents("{\"a\": {\"b\": [1, 2]}}").unwrap().len() == 1);
        assert_eq!(documents("").unwrap().len(), 0);
    }
}

/// **A lock held by a live publication, and a publication that was interrupted: two ids, two actions** (`lock-conflict`: wait and retry;
/// `interrupted-publication`: `prikk ref complete` / `prikk unlock`), each by the error's variant. A `tag create` is stopped after its pointer write by
/// `prikk-store`'s `test-support` hook (alive, so the holder is running); `trust maintainer add` then meets it. After the tag's process is killed the
/// publication is interrupted, and the same command meets that. Linux and macOS only (the liveness judge reads `/proc` or `ps`).
#[cfg(unix)]
#[test]
fn a_held_lock_and_an_interrupted_publication_have_their_own_ids() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let f = fixture();
    support::trust_maintainer(&f.repo);
    let go = std::env::temp_dir().join(format!("j1a-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let mut tag = support::prikk(&f.repo);
    tag.env("PRIKK_TEST_PAUSE_AFTER_POINTER", &go)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["tag", "create", "tags/held", "--target", "heads/main"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = tag.spawn().unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the tag never reached its pause"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let args = [
        "trust",
        "maintainer",
        "add",
        "--key-id",
        "ed25519-extra",
        "--public-key",
        "0000000000000000000000000000000000000000000000000000000000000002",
        "--format",
        "json",
    ];
    let (stdout, stderr, code) = text(&run(&f.repo, &args));
    let held = documents(&stdout).unwrap();
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(held.len(), 1, "{stdout}");
    assert_eq!(
        string_field(held[0], "refusal").as_deref(),
        Some("lock-conflict"),
        "{stdout}\n{stderr}"
    );
    // 0.60.0 J-1b: the publisher is alive and its lock names it, so the judge read its pid and the refusal carries it.
    assert!(
        held[0].ends_with(&format!(
            "\"details\": {{\"holder_pid\": {}}}}}",
            child.id()
        )),
        "{stdout}"
    );

    // The publication's process dies after its pointer write: interrupted.
    child.kill().unwrap();
    let _ = child.wait();
    let before = crate::j1b_details_and_the_store::snapshot(&f.repo);
    let (stdout, stderr, code) = text(&run(&f.repo, &args));
    let interrupted = documents(&stdout).unwrap();
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(interrupted.len(), 1, "{stdout}");
    assert_eq!(
        string_field(interrupted[0], "refusal").as_deref(),
        Some("interrupted-publication"),
        "{stdout}\n{stderr}"
    );
    // 0.60.0 J-1b: `details` names the ref the publication was for (typed, not read from the sentence), and the refusal changed nothing.
    assert!(
        interrupted[0].ends_with("\"details\": {\"ref_name\": \"tags/held\"}}"),
        "{stdout}"
    );
    let after = crate::j1b_details_and_the_store::snapshot(&f.repo);
    assert_eq!(
        before,
        after,
        "{}",
        crate::j1b_details_and_the_store::difference(&before, &after)
    );
    let _ = std::fs::remove_file(&waiting);
    let _ = std::fs::remove_file(&go);
}
