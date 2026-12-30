//! 0.60.0 J-1d (RFC 174 §2.7; J2a ruling 5): **the conformance test that keeps `docs/src/reference/json.md` true.**
//!
//! A corpus runs every `--format json` form of the binary on real repositories (the states of J1's capture, `.git-exclude/logs/0.59.0-J1/capture.sh`:
//! a sealed history with a rename, a branch, a closed branch, a tag, a queued commit, a dirty worktree, a received bundle and archive, a sync
//! delivery, an untrusted key, a publication in flight and a stopped one). Every document is flattened to **paths** (`blocks[].block_id`), and the page's
//! tables are read. Then, for every schema:
//!
//! * **every emitted path is on the page** with its class;
//! * **every P path is present** (and not `null`) in every object that can hold it; an **N** path is present and may be `null`; an **A** path is never
//!   `null` when present, and its rule is in the row's notes (the A rules are proved by their own tests at the end of this file);
//! * **the type a row says is the type emitted**, and **a closed set** (`closed: a, b, c` in the notes) holds every value emitted;
//! * **every number is an unsigned integer at most 2^53 − 1, and nesting is at most 12**;
//! * **every schema on the page is emitted by a case, and every case's schema is on the page.**
//!
//! **Red controls** (`.git-exclude/logs/0.60.0-J-1d/red-control-*.txt`): a path emitted and not on the page; a P path missing from a document; a number past
//! the bound; a closed set that lacks a value emitted; a row's type that is not the type emitted.
//!
//! `PRIKK_J1D_DUMP=<file>` writes the measured inventory (schema, path, types, presence counts) for the page's author.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;
use crate::support::json::{Value, parse};

/// One document of the corpus: the case that made it, and the document.
pub(crate) struct Doc {
    /// The directory the command ran in (a repository), so a test can copy the state the document describes.
    pub(crate) dir: PathBuf,
    pub(crate) case: String,
    /// For a `verify` case: the text form, run at the same moment on the same state: `(exit code, stdout)`.
    pub(crate) plain: Option<(i32, String)>,
    pub(crate) schema: String,
    pub(crate) value: Value,
    /// `true` for a `verify-report-v1` read out of a `doctor-report-v1` (0.60.0 J-3b: `doctor` embeds a whole one): it has no text form of its own.
    pub(crate) embedded: bool,
}

fn p(repo: &Path) -> Command {
    support::prikk(repo)
}

fn must(output: &Output, what: &str) {
    support::ok(output, what);
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

struct Corpus {
    docs: Vec<Doc>,
}

impl Corpus {
    /// Run `command` and keep its one JSON document, whatever the exit code is among `codes`.
    fn keep(&mut self, case: &str, mut command: Command, codes: &[i32]) {
        let output = command.output().unwrap();
        let code = output.status.code().unwrap_or(-1);
        assert!(
            codes.contains(&code),
            "{case}: exit {code}, expected one of {codes:?}\nstdout: {}\nstderr: {}",
            stdout_of(&output),
            String::from_utf8_lossy(&output.stderr)
        );
        let text = stdout_of(&output);
        let value = parse(&text);
        let schema = value.get("schema_version").as_str().to_string();
        let dir = command
            .get_current_dir()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        // A `verify` is also run as text, at the same moment: the warning counts and the trailing partial bytes are checked against it.
        let args: Vec<String> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let plain = (args.first().map(String::as_str) == Some("verify")).then(|| {
            let mut plain = p(&dir);
            let mut skip_json = false;
            for arg in &args {
                if arg == "--format" {
                    skip_json = true;
                } else if skip_json && arg == "json" {
                    skip_json = false;
                } else {
                    plain.arg(arg);
                }
            }
            let out = plain.output().unwrap();
            (out.status.code().unwrap_or(-1), stdout_of(&out))
        });
        // 0.60.0 J-3b: `doctor-report-v1` embeds a whole `verify-report-v1` (`verify`, N). The embedded document is read as a `verify-report-v1` of its own, so its rows
        // are that section's, and `verify` is a leaf of the `doctor-report-v1` (an empty object here, so the walk does not count its rows twice).
        let mut value = value;
        if schema == "doctor-report-v1" {
            if let Value::Object(map) = &mut value {
                if let Some(Value::Object(inner)) = map.get("verify").cloned() {
                    map.insert("verify".to_string(), Value::Object(BTreeMap::new()));
                    self.docs.push(Doc {
                        dir: dir.clone(),
                        plain: None,
                        case: format!("{case} (embedded in doctor)"),
                        schema: "verify-report-v1".to_string(),
                        value: Value::Object(inner),
                        embedded: true,
                    });
                }
            }
        }
        self.docs.push(Doc {
            dir,
            plain,
            case: case.to_string(),
            schema,
            value,
            embedded: false,
        });
    }

    fn cmd(repo: &Path, args: &[&str]) -> Command {
        let mut command = p(repo);
        command.args(args);
        command
    }
}

fn setup_repo(parent: &Path, name: &str) -> PathBuf {
    let repo = parent.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    must(&p(&repo).args(["setup", "."]).output().unwrap(), "setup");
    repo
}

fn commit_seal(repo: &Path, message: &str) {
    must(
        &p(repo).args(["commit", "-m", message]).output().unwrap(),
        "commit",
    );
    must(
        &p(repo).args(["seal", "--allow-no-audit"]).output().unwrap(),
        "seal",
    );
}

/// A copy of a repository's tree (its worktree and `.prikk`), so a command can run against a state the first copy has already changed.
fn copy_tree_for_corpus(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree_for_corpus(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn field(value: &Value, key: &str) -> String {
    value.get(key).as_str().to_string()
}

/// The corpus. Built once per test process.
pub(crate) fn corpus() -> &'static Vec<Doc> {
    use std::sync::OnceLock;
    static CORPUS: OnceLock<Vec<Doc>> = OnceLock::new();
    CORPUS.get_or_init(|| build_corpus().docs)
}

#[allow(clippy::too_many_lines)]
fn build_corpus() -> Corpus {
    let mut c = Corpus { docs: Vec::new() };
    let w = support::unique_repo("j1d-corpus");
    let r = setup_repo(&w, "r");
    std::fs::create_dir_all(r.join("sub")).unwrap();
    std::fs::write(r.join("a.txt"), b"one\nline two\n").unwrap();
    std::fs::write(r.join("sub/c.txt"), b"deep\n").unwrap();
    let binary: Vec<u8> = (0..300u32).map(|i| (i * 7 % 251) as u8 | 0x80).collect();
    std::fs::write(r.join("bin.dat"), &binary).unwrap();
    commit_seal(&r, "g1");
    std::fs::write(r.join("a.txt"), b"one\nline two\nthree\n").unwrap();
    commit_seal(&r, "g2");
    must(
        &p(&r).args(["mv", "a.txt", "a2.txt"]).output().unwrap(),
        "mv",
    );
    commit_seal(&r, "g3-rename");
    must(
        &p(&r)
            .args(["branch", "create", "heads/b", "--from", "heads/main"])
            .output()
            .unwrap(),
        "branch b",
    );
    must(
        &p(&r)
            .args(["branch", "create", "heads/old", "--from", "heads/main"])
            .output()
            .unwrap(),
        "branch old",
    );
    must(
        &p(&r)
            .args(["branch", "close", "heads/old"])
            .output()
            .unwrap(),
        "branch close",
    );
    must(
        &p(&r)
            .args(["tag", "create", "tags/v1", "--target", "heads/main"])
            .output()
            .unwrap(),
        "tag",
    );
    let log = parse(&stdout_of(
        &p(&r).args(["log", "--format", "json"]).output().unwrap(),
    ));
    let blocks = log.get("blocks").as_array();
    let bl = field(&blocks[0], "block_id");
    let bl2 = field(&blocks[1], "block_id");
    let ps = field(&blocks[0].get("patch_messages").as_array()[0], "patch_id");
    let w_str = w.to_str().unwrap().to_string();

    // ---- clean-state captures
    c.keep(
        "key-status",
        Corpus::cmd(&r, &["key", "status", "--format", "json"]),
        &[0],
    );
    c.keep(
        "key-status-role",
        Corpus::cmd(
            &r,
            &["key", "status", "--role", "maintainer", "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "status-clean",
        Corpus::cmd(&r, &["status", "--format", "json"]),
        &[0],
    );
    c.keep("log", Corpus::cmd(&r, &["log", "--format", "json"]), &[0]);
    // 0.73.0: the list of positions, `log-report-v1`, is what `--positions` prints.
    c.keep(
        "log-positions",
        Corpus::cmd(&r, &["log", "--positions", "--format", "json"]),
        &[0],
    );
    c.keep(
        "log-limit",
        Corpus::cmd(&r, &["log", "--limit", "1", "--format", "json"]),
        &[0],
    );
    c.keep(
        "log-paths",
        Corpus::cmd(&r, &["log", "--paths", "--format", "json"]),
        &[0],
    );
    // 0.61.0 Series 1 part 3: a patch id is `point-not-found` for `--after`, as in every other reader (so the generated list of `refused` stays true).
    c.keep(
        "log-after-a-patch-id",
        Corpus::cmd(&r, &["log", "--after", &ps, "--format", "json"]),
        &[1],
    );
    c.keep(
        "log-ref-b",
        Corpus::cmd(&r, &["log", "--ref", "heads/b", "--format", "json"]),
        &[0],
    );
    c.keep(
        "show-block",
        Corpus::cmd(&r, &["show", &bl, "--format", "json"]),
        &[0],
    );
    c.keep(
        "show-block-root",
        Corpus::cmd(&r, &["show", &bl2, "--format", "json"]),
        &[0],
    );
    c.keep(
        "show-patch",
        Corpus::cmd(&r, &["show", &ps, "--format", "json"]),
        &[0],
    );
    c.keep(
        "diff-blocks",
        Corpus::cmd(
            &r,
            &["diff", "--from", &bl2, "--to", &bl, "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "diff-path",
        Corpus::cmd(
            &r,
            &[
                "diff", "--from", &bl2, "--to", &bl, "--path", "a2.txt", "--format", "json",
            ],
        ),
        &[0],
    );
    c.keep(
        "diff-bare",
        Corpus::cmd(&r, &["diff", "--format", "json"]),
        &[0],
    );
    c.keep("tree", Corpus::cmd(&r, &["tree", "--format", "json"]), &[0]);
    c.keep(
        "tree-prefix",
        Corpus::cmd(&r, &["tree", "--prefix", "sub", "--format", "json"]),
        &[0],
    );
    c.keep(
        "cat-text",
        Corpus::cmd(&r, &["cat", "--path", "a2.txt", "--format", "json"]),
        &[0],
    );
    c.keep(
        "cat-bin",
        Corpus::cmd(&r, &["cat", "--path", "bin.dat", "--format", "json"]),
        &[0],
    );
    let ex_plan = format!("{w_str}/ex-plan");
    c.keep(
        "extract-plan",
        Corpus::cmd(
            &r,
            &[
                "extract",
                "--ref",
                "heads/main",
                &ex_plan,
                "--plan-only",
                "--format",
                "json",
            ],
        ),
        &[0],
    );
    let ex_real = format!("{w_str}/ex-real");
    c.keep(
        "extract-real",
        Corpus::cmd(
            &r,
            &[
                "extract",
                "--ref",
                "heads/main",
                &ex_real,
                "--format",
                "json",
            ],
        ),
        &[0],
    );
    c.keep(
        "checkout-patchplan",
        Corpus::cmd(
            &r,
            &[
                "checkout",
                "--patch-plan",
                "--format",
                "json",
                "--content-path",
                "a2.txt",
            ],
        ),
        &[0],
    );
    c.keep(
        "branch-list",
        Corpus::cmd(&r, &["branch", "--format", "json"]),
        &[0],
    );
    c.keep(
        "branch-all",
        Corpus::cmd(&r, &["branch", "--all", "--format", "json"]),
        &[0],
    );
    c.keep(
        "tag-list",
        Corpus::cmd(&r, &["tag", "--format", "json"]),
        &[0],
    );
    c.keep(
        "trust-list",
        Corpus::cmd(&r, &["trust", "maintainer", "list", "--format", "json"]),
        &[0],
    );
    // 0.70.0 K1: the author keys this repository has recorded (`r` has authored: one id, one key).
    c.keep(
        "trust-author-list",
        Corpus::cmd(&r, &["trust", "author", "list", "--format", "json"]),
        &[0],
    );
    let key_status = parse(&stdout_of(
        &p(&r)
            .args(["key", "status", "--format", "json"])
            .output()
            .unwrap(),
    ));
    let maintainer_id = key_status
        .get("roles")
        .as_array()
        .iter()
        .find(|role| role.get("role").as_str() == "maintainer")
        .map(|role| field(role, "key_id"))
        .unwrap();
    c.keep(
        "trust-check-yes",
        Corpus::cmd(
            &r,
            &[
                "trust",
                "maintainer",
                "check",
                "--key-id",
                &maintainer_id,
                "--format",
                "json",
            ],
        ),
        &[0],
    );
    c.keep(
        "trust-check-no",
        Corpus::cmd(
            &r,
            &[
                "trust",
                "maintainer",
                "check",
                "--key-id",
                "ed25519-nobody",
                "--format",
                "json",
            ],
        ),
        &[1],
    );
    let archive = format!("{w_str}/a.archive");
    c.keep(
        "archive-export",
        Corpus::cmd(&r, &["archive", "export", &archive, "--format", "json"]),
        &[0],
    );
    c.keep(
        "archive-verify",
        Corpus::cmd(&r, &["archive", "verify", &archive, "--format", "json"]),
        &[0],
    );
    let bundle = format!("{w_str}/b.bundle");
    must(
        &p(&r)
            .args([
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                &bundle,
            ])
            .output()
            .unwrap(),
        "bundle export",
    );
    c.keep(
        "bundle-preview",
        Corpus::cmd(
            &r,
            &["bundle", "preview", "--input", &bundle, "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "bundle-verify",
        Corpus::cmd(
            &r,
            &["bundle", "verify", "--input", &bundle, "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "verify-clean",
        Corpus::cmd(&r, &["verify", "--format", "json"]),
        &[0, 1],
    );
    c.keep(
        "sync-pending-empty",
        Corpus::cmd(&r, &["sync", "pending", "--format", "json"]),
        &[0],
    );

    // ---- a deleted file: `diff` of a point with a path gone, `checkout --patch-plan` of a path that is not there
    let rd = setup_repo(&w, "rd");
    std::fs::write(rd.join("gone.txt"), b"x\n").unwrap();
    std::fs::write(rd.join("stay.txt"), b"y\n").unwrap();
    commit_seal(&rd, "d1");
    std::fs::remove_file(rd.join("gone.txt")).unwrap();
    commit_seal(&rd, "d2");
    let dlog = parse(&stdout_of(
        &p(&rd).args(["log", "--format", "json"]).output().unwrap(),
    ));
    let d_tip = field(&dlog.get("blocks").as_array()[0], "block_id");
    let d_old = field(&dlog.get("blocks").as_array()[1], "block_id");
    c.keep(
        "diff-deleted",
        Corpus::cmd(
            &rd,
            &["diff", "--from", &d_old, "--to", &d_tip, "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "checkout-patchplan-notfound",
        Corpus::cmd(
            &rd,
            &[
                "checkout",
                "--patch-plan",
                "--format",
                "json",
                "--content-path",
                "gone.txt",
            ],
        ),
        &[0],
    );

    // ---- queued / worktree states
    std::fs::write(r.join("q.txt"), b"queued\n").unwrap();
    must(
        &p(&r).args(["commit", "-m", "queued"]).output().unwrap(),
        "commit queued",
    );
    std::fs::write(r.join("wt.txt"), b"x\n").unwrap();
    // A symlink in the worktree: `commit` does not author one, so `worktree-status` and `diff` report it as unsupported.
    #[cfg(unix)]
    std::os::unix::fs::symlink("a2.txt", r.join("lnk")).unwrap();
    must(
        &p(&r)
            .args(["mv", "sub/c.txt", "sub/d.txt"])
            .output()
            .unwrap(),
        "mv sub",
    );
    c.keep(
        "status-queued",
        Corpus::cmd(&r, &["status", "--format", "json"]),
        &[0, 1],
    );
    // A nested repository (0.70.0 Series 4c, 4.4): `worktree-status` names it in `skipped`; it is taken away again, so no other document sees it.
    std::fs::create_dir_all(r.join("nested").join(".prikk")).unwrap();
    std::fs::write(r.join("nested").join(".prikk").join("FORMAT"), b"10\n").unwrap();
    c.keep(
        "worktree-status",
        Corpus::cmd(&r, &["worktree-status", "--format", "json"]),
        &[0, 1],
    );
    std::fs::remove_dir_all(r.join("nested")).unwrap();
    let st = parse(&stdout_of(
        &p(&r).args(["status", "--format", "json"]).output().unwrap(),
    ));
    let qp = field(&st.get("queue").get("patches").as_array()[0], "patch_id");
    c.keep(
        "show-queued-patch",
        Corpus::cmd(&r, &["show", &qp, "--format", "json"]),
        &[0],
    );
    c.keep(
        "verify-queued",
        Corpus::cmd(&r, &["verify", "--format", "json"]),
        &[0, 1],
    );

    // ---- a receiver: bundle import, archive import
    let recv = setup_repo(&w, "recv");
    c.keep(
        "bundle-import",
        Corpus::cmd(
            &recv,
            &["bundle", "import", "--input", &bundle, "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "bundle-import-adopt",
        Corpus::cmd(
            &recv,
            &[
                "bundle", "import", "--input", &bundle, "--adopt", "--format", "json",
            ],
        ),
        &[0],
    );
    let recv2 = setup_repo(&w, "recv2");
    c.keep(
        "archive-import",
        Corpus::cmd(&recv2, &["archive", "import", &archive, "--format", "json"]),
        &[0],
    );
    let recv3 = setup_repo(&w, "recv3");
    c.keep(
        "archive-import-adopt",
        Corpus::cmd(
            &recv3,
            &["archive", "import", &archive, "--adopt", "--format", "json"],
        ),
        &[0],
    );
    c.keep(
        "verify-received",
        Corpus::cmd(&recv, &["verify", "--format", "json"]),
        &[0, 1],
    );
    c.keep(
        "bundle-preview-effects",
        Corpus::cmd(
            &recv2,
            &["bundle", "preview", "--input", &bundle, "--format", "json"],
        ),
        &[0],
    );

    // ---- a sync delivery
    let other = setup_repo(&w, "other");
    let have = format!("{w_str}/have.bin");
    must(
        &p(&other)
            .args(["sync", "have", "heads/main", "--output", &have])
            .output()
            .unwrap(),
        "sync have",
    );
    let xfile = format!("{w_str}/x.bin");
    must(
        &p(&r)
            .args([
                "sync",
                "build",
                "heads/main",
                "--have",
                &have,
                "--output",
                &xfile,
            ])
            .output()
            .unwrap(),
        "sync build",
    );
    let cl = format!("{w_str}/cl.txt");
    c.keep(
        "sync-accept",
        Corpus::cmd(
            &other,
            &[
                "sync",
                "accept",
                &xfile,
                "--claims-out",
                &cl,
                "--format",
                "json",
            ],
        ),
        &[0],
    );
    // The same delivery again: nothing is written, and no claims file is asked for (`claims_file` is `null`).
    c.keep(
        "sync-accept-replay",
        Corpus::cmd(&other, &["sync", "accept", &xfile, "--format", "json"]),
        &[0],
    );
    c.keep(
        "sync-pending",
        Corpus::cmd(&other, &["sync", "pending", "--format", "json"]),
        &[0],
    );
    // 0.72.0 (format 12): the work taken back (`sync unaccept`), listed beside what is pending, taken back again (already taken back), and accepted again.
    let twelve = setup_repo(&w, "twelve");
    must(
        &p(&twelve)
            .args(["format", "upgrade", "--to", "12"])
            .output()
            .unwrap(),
        "format upgrade --to 12",
    );
    must(
        &p(&twelve)
            .args(["sync", "accept", &xfile])
            .output()
            .unwrap(),
        "sync accept at format 12",
    );
    let pending_output = p(&twelve).args(["sync", "pending"]).output().unwrap();
    must(&pending_output, "sync pending at format 12");
    let ids: Vec<String> = stdout_of(&pending_output)
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .map(str::to_string)
        .collect();
    assert!(!ids.is_empty(), "the corpus delivery holds pending patches");
    let mut unaccept: Vec<&str> = vec!["sync", "unaccept"];
    unaccept.extend(ids.iter().map(String::as_str));
    unaccept.extend(["--format", "json"]);
    c.keep("sync-unaccept", Corpus::cmd(&twelve, &unaccept), &[0]);
    c.keep(
        "sync-unaccept-replay",
        Corpus::cmd(&twelve, &unaccept),
        &[0],
    );
    c.keep(
        "sync-pending-taken-back",
        Corpus::cmd(&twelve, &["sync", "pending", "--format", "json"]),
        &[0],
    );
    c.keep(
        "sync-accept-again",
        Corpus::cmd(&twelve, &["sync", "accept", &xfile, "--format", "json"]),
        &[0],
    );
    c.keep(
        "trust-add",
        Corpus::cmd(
            &other,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ed25519-extra",
                "--public-key",
                "0000000000000000000000000000000000000000000000000000000000000002",
                "--format",
                "json",
            ],
        ),
        &[0],
    );
    c.keep(
        "verify-pending",
        Corpus::cmd(&other, &["verify", "--format", "json"]),
        &[0, 1],
    );

    // ---- verify with findings: a removed key
    let rk = setup_repo(&w, "rk");
    std::fs::write(rk.join("a.txt"), b"a\n").unwrap();
    commit_seal(&rk, "a");
    let k1 = {
        let s = parse(&stdout_of(
            &p(&rk)
                .args(["key", "status", "--format", "json"])
                .output()
                .unwrap(),
        ));
        s.get("roles")
            .as_array()
            .iter()
            .find(|role| role.get("role").as_str() == "maintainer")
            .map(|role| field(role, "key_id"))
            .unwrap()
    };
    let other_status = parse(&stdout_of(
        &p(&other)
            .args(["key", "status", "--format", "json"])
            .output()
            .unwrap(),
    ));
    let other_m = other_status
        .get("roles")
        .as_array()
        .iter()
        .find(|role| role.get("role").as_str() == "maintainer")
        .cloned()
        .unwrap();
    let (k2, p2) = (field(&other_m, "key_id"), field(&other_m, "public_key"));
    must(
        &p(&rk)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &k2,
                "--public-key",
                &p2,
            ])
            .output()
            .unwrap(),
        "trust add k2",
    );
    must(
        &p(&rk)
            .args(["trust", "maintainer", "remove", "--key-id", &k1])
            .output()
            .unwrap(),
        "trust remove k1",
    );
    c.keep(
        "verify-untrusted",
        Corpus::cmd(&rk, &["verify", "--format", "json"]),
        &[1],
    );

    // ---- 0.60.0 J-2b: received history signed by a key this repository has not adopted: information, exit 0
    c.keep(
        "verify-received-unadopted",
        Corpus::cmd(&recv, &["verify", "--format", "json"]),
        &[0],
    );

    // ---- 0.66.0: records only a closed branch reaches, signed by a removed key: a note, exit 0. The close is a second key's: the removed key's
    // own close would set nothing aside.
    let rc = setup_repo(&w, "rclosed");
    std::fs::write(rc.join("a.txt"), b"a\n").unwrap();
    commit_seal(&rc, "a");
    must(
        &p(&rc)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "closer",
                "--public-key",
                "a09aa5f47a6759802ff955f8dc2d2a14a5c99d23be97f864127ff9383455a4f0",
            ])
            .output()
            .unwrap(),
        "trust add closer",
    );
    must(
        &p(&rc)
            .env("PRIKK_MAINTAINER_KEY_ID", "closer")
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(
                    "2222222222222222222222222222222222222222222222222222222222222222",
                ),
            )
            .args(["branch", "close", "heads/main"])
            .output()
            .unwrap(),
        "branch close",
    );
    let kc = parse(&stdout_of(
        &p(&rc)
            .args(["key", "status", "--format", "json"])
            .output()
            .unwrap(),
    ))
    .get("roles")
    .as_array()
    .iter()
    .find(|role| role.get("role").as_str() == "maintainer")
    .map(|role| field(role, "key_id"))
    .unwrap();
    must(
        &p(&rc)
            .args(["trust", "maintainer", "remove", "--key-id", &kc])
            .output()
            .unwrap(),
        "trust remove the sealer",
    );
    c.keep(
        "verify-closed-set-aside",
        Corpus::cmd(&rc, &["verify", "--format", "json"]),
        &[0],
    );

    // ---- 0.60.0 J-3b: `doctor`, on a clean repository and on one with a torn WAL tail and a torn pointer-index tail
    let dclean = setup_repo(&w, "dclean");
    std::fs::write(dclean.join("a.txt"), b"a\n").unwrap();
    commit_seal(&dclean, "a");
    c.keep(
        "doctor-clean",
        Corpus::cmd(&dclean, &["doctor", "--format", "json"]),
        &[0, 1],
    );
    let ddamaged = setup_repo(&w, "ddamaged");
    std::fs::write(ddamaged.join("a.txt"), b"a\n").unwrap();
    commit_seal(&ddamaged, "a");
    std::fs::write(ddamaged.join("b.txt"), b"b\n").unwrap();
    must(
        &p(&ddamaged)
            .args(["commit", "-m", "queued"])
            .output()
            .unwrap(),
        "queued commit",
    );
    for (file, bytes) in [
        (".prikk/active/default/queue.wal", 100usize),
        (".prikk/refs/containers/pointer-index-a.container", 50),
        (".prikk/containers/index.container", 40),
    ] {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(ddamaged.join(file))
            .unwrap()
            .write_all(&vec![0xA5u8; bytes])
            .unwrap();
    }
    c.keep(
        "doctor-damaged",
        Corpus::cmd(&ddamaged, &["doctor", "--format", "json"]),
        &[0, 1],
    );

    // ---- 0.60.0 J-3c: `unlock`'s listing: a lock whose holder is gone, and a held lock with no pid
    let locked = setup_repo(&w, "locked");
    {
        let layout = prikk_store::RepositoryLayout::open(&locked).unwrap();
        std::fs::write(
            layout.lockable_container_lock_path(prikk_store::LockableContainer::RefLog),
            prikk_store::lock_body_naming_pid_for_test("container:ref-log", 2_000_000_000),
        )
        .unwrap();
        std::fs::write(
            layout.lockable_container_lock_path(prikk_store::LockableContainer::ReceivedIndex),
            "prikk-lock-v2\n",
        )
        .unwrap();
    }
    c.keep(
        "unlock-listing",
        Corpus::cmd(&locked, &["unlock", "--format", "json"]),
        &[0],
    );
    c.keep(
        "unlock-listing-empty",
        Corpus::cmd(&dclean, &["unlock", "--format", "json"]),
        &[0],
    );

    // ---- merge-plan (0.60.0 J-4a): a confluent plan and a conflicting one
    {
        use crate::merge_evidence_support as m;
        let conf = w.join("mp-confluent");
        std::fs::create_dir_all(&conf).unwrap();
        let baseline = m::init_with_sealed_genesis(&conf).unwrap();
        c.keep(
            "merge-plan-confluent",
            Corpus::cmd(
                &conf,
                &[
                    "merge-plan",
                    "--baseline-block",
                    &baseline,
                    "--left-ref",
                    "heads/main",
                    "--right-ref",
                    "heads/main",
                    "--format",
                    "json",
                ],
            ),
            &[0],
        );
        let confl = w.join("mp-conflict");
        std::fs::create_dir_all(&confl).unwrap();
        let (baseline, left, right) = m::write_conflict_fixture(&confl).unwrap();
        c.keep(
            "merge-plan-conflict",
            Corpus::cmd(
                &confl,
                &[
                    "merge-plan",
                    "--baseline-block",
                    &baseline,
                    "--left-block",
                    &left,
                    "--right-block",
                    &right,
                    "--format",
                    "json",
                ],
            ),
            &[0],
        );
    }

    // ---- 0.61.0 Series 1 part 4: temporary files of an atomic replace (a gone writer's, and one whose writer cannot be judged)
    {
        let temps = setup_repo(&w, "temps");
        let gone = {
            let mut child = Command::new(env!("CARGO_BIN_EXE_prikk"))
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let pid = child.id();
            child.wait().unwrap();
            pid
        };
        let token = prikk_store::writer_token_for_test_support().unwrap();
        let random = "0123456789abcdef0123456789abcdef";
        std::fs::create_dir_all(temps.join(".prikk/cache")).unwrap();
        std::fs::write(
            temps.join(format!(
                ".prikk/cache/commit-index.v1.tmp.{gone}.{token}.{random}"
            )),
            b"x",
        )
        .unwrap();
        std::fs::write(
            temps.join(format!(
                ".prikk/cache/lifecycle-state.v1.tmp.{gone}.{random}"
            )),
            b"x",
        )
        .unwrap();
        c.keep(
            "verify-temp-files",
            Corpus::cmd(&temps, &["verify", "--format", "json"]),
            &[0],
        );
        // 0.64.0 Series 2d W2a: the third warning that has a way out, a leftover ref candidate file.
        let candidate = setup_repo(&w, "candidate");
        std::fs::create_dir_all(candidate.join(".prikk/refs/tmp")).unwrap();
        std::fs::write(candidate.join(".prikk/refs/tmp/left"), b"x").unwrap();
        c.keep(
            "verify-ref-candidate",
            Corpus::cmd(&candidate, &["verify", "--format", "json"]),
            &[0],
        );
    }

    // ---- 0.61.0 Series 2 part 4: the trust chain (a list with a chain, and a chain with a damaged record)
    {
        let key = |seed: u8| {
            support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
        };
        let build = |name: &str| {
            let repo = setup_repo(&w, name);
            std::fs::write(repo.join("a.txt"), b"x\n").unwrap();
            commit_seal(&repo, "g");
            for (verb, id, seed) in [
                ("add", "second", 41u8),
                ("add", "third", 42),
                ("remove", "second", 41),
            ] {
                let mut args = vec!["trust", "maintainer", verb, "--key-id", id];
                let hex = key(seed);
                if verb == "add" {
                    args.extend(["--public-key", &hex]);
                }
                must(&p(&repo).args(&args).output().unwrap(), verb);
            }
            repo
        };
        let chained = build("chained");
        c.keep(
            "trust-list-chain",
            Corpus::cmd(
                &chained,
                &["trust", "maintainer", "list", "--format", "json"],
            ),
            &[0],
        );
        c.keep(
            "verify-chain-whole",
            Corpus::cmd(&chained, &["verify", "--format", "json"]),
            &[0],
        );
        let broken = build("chain-broken");
        let container = broken.join(".prikk/trust/transitions.container");
        let mut bytes = std::fs::read(&container).unwrap();
        bytes[60] ^= 0xFF;
        std::fs::write(&container, bytes).unwrap();
        c.keep(
            "verify-chain-broken",
            Corpus::cmd(&broken, &["verify", "--format", "json"]),
            &[1],
        );
        c.keep(
            "doctor-chain-broken",
            Corpus::cmd(&broken, &["doctor", "--format", "json"]),
            &[1],
        );
    }

    // ---- 0.61.0 Series 4 part 3: a chain with a signed record (a statement made by an adopted maintainer, applied)
    {
        let signed = setup_repo(&w, "signed-chain");
        std::fs::write(signed.join("a.txt"), b"x\n").unwrap();
        commit_seal(&signed, "g");
        let listed = p(&signed)
            .args(["trust", "maintainer", "list", "--format", "json"])
            .output()
            .unwrap();
        must(&listed, "list");
        let doc = parse(&String::from_utf8_lossy(&listed.stdout));
        let (tip, block) = (
            doc.get("for_a_statement")
                .get("trust_tip")
                .as_str()
                .to_string(),
            doc.get("for_a_statement")
                .get("in_history")
                .as_str()
                .to_string(),
        );
        let file = w.join("signed-chain.statement");
        let newcomer =
            support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[43; 32]).public_key_bytes());
        // Made by the repository's own maintainer key, with no repository read (the command runs where the keys are, and opens nothing).
        must(
            &p(&signed)
                .args([
                    "trust",
                    "statement",
                    "add",
                    "--key-id",
                    "newcomer",
                    "--public-key",
                    &newcomer,
                    "--trust-tip",
                    &tip,
                    "--in-history",
                    &block,
                    "--out",
                    file.to_str().unwrap(),
                ])
                .output()
                .unwrap(),
            "statement",
        );
        must(
            &p(&signed)
                .args(["trust", "apply", file.to_str().unwrap()])
                .output()
                .unwrap(),
            "apply",
        );
        c.keep(
            "trust-list-signed-chain",
            Corpus::cmd(
                &signed,
                &["trust", "maintainer", "list", "--format", "json"],
            ),
            &[0],
        );
        // `trust-apply-v1`: applied, then the repeat (nothing written).
        let again = w.join("signed-chain-again");
        copy_tree_for_corpus(&signed, &again);
        c.keep(
            "trust-apply-repeat",
            Corpus::cmd(
                &again,
                &["trust", "apply", file.to_str().unwrap(), "--format", "json"],
            ),
            &[0],
        );
    }

    // ---- 0.61.0 Series 5: `trust export` and `trust import` (a fresh stage given a source's trust record)
    {
        let record = w.join("signed-chain.trust");
        let signed = w.join("signed-chain");
        must(
            &p(&signed)
                .args(["trust", "export", record.to_str().unwrap()])
                .output()
                .unwrap(),
            "trust export",
        );
        let stage = w.join("import-stage");
        std::fs::create_dir_all(&stage).unwrap();
        must(&p(&stage).args(["init"]).output().unwrap(), "init");
        c.keep(
            "trust-import",
            Corpus::cmd(
                &stage,
                &[
                    "trust",
                    "import",
                    record.to_str().unwrap(),
                    "--format",
                    "json",
                ],
            ),
            &[0],
        );
    }

    // ---- 0.62.0 Series 1: `init --repository-format 8 --format json` and `format show --format json`
    {
        let fresh = w.join("init-at-8");
        std::fs::create_dir_all(&fresh).unwrap();
        c.keep(
            "init",
            Corpus::cmd(
                &fresh,
                &["init", "--repository-format", "8", "--format", "json"],
            ),
            &[0],
        );
        c.keep(
            "format-show",
            Corpus::cmd(&fresh, &["format", "show", "--format", "json"]),
            &[0],
        );
    }

    // ---- no keys at all
    let nokeys = w.join("nokeys");
    std::fs::create_dir_all(&nokeys).unwrap();
    c.keep(
        "key-status-nokeys",
        Corpus::cmd(&nokeys, &["key", "status", "--format", "json"]),
        &[0],
    );

    // ---- a receiver lists what it received; a claim the sync delivery left, extracted
    c.keep(
        "branch-received",
        Corpus::cmd(&recv, &["branch", "--all", "--format", "json"]),
        &[0],
    );
    let claims = std::fs::read_to_string(&cl).unwrap();
    let ex_claim = format!("{w_str}/ex-claim");
    let mut extracted = 0;
    for (index, claim) in claims
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        let target = format!("{ex_claim}-{index}");
        let mut command = Corpus::cmd(
            &other,
            &["extract", "--claim", claim, &target, "--format", "json"],
        );
        let output = command.output().unwrap();
        if output.status.code() == Some(0) {
            let text = stdout_of(&output);
            let value = parse(&text);
            c.docs.push(Doc {
                dir: other.clone(),
                plain: None,
                case: format!("extract-claim-{index}"),
                schema: value.get("schema_version").as_str().to_string(),
                value,
                embedded: false,
            });
            extracted += 1;
        }
    }
    assert!(extracted > 0, "a claim of the delivery extracts");
    let pending = parse(&stdout_of(
        &p(&other)
            .args(["sync", "pending", "--format", "json"])
            .output()
            .unwrap(),
    ));
    let pending_patch = field(&pending.get("patches").as_array()[0], "patch_id");
    c.keep(
        "show-pending-patch",
        Corpus::cmd(&other, &["show", &pending_patch, "--format", "json"]),
        &[0],
    );

    // ---- the dirty worktree against the tip: an added file, a declared rename
    c.keep(
        "diff-worktree",
        Corpus::cmd(&r, &["diff", "--format", "json"]),
        &[0],
    );

    // ---- every kind of operation `show` lists
    let rs = setup_repo(&w, "rs");
    std::fs::write(rs.join("bin.dat"), &binary).unwrap();
    std::fs::write(rs.join("text.txt"), b"text\n").unwrap();
    std::fs::write(rs.join("perm.sh"), b"#!/bin/sh\n").unwrap();
    commit_seal(&rs, "o1");
    let other_binary: Vec<u8> = binary.iter().map(|b| b ^ 0x55).collect();
    std::fs::write(rs.join("bin.dat"), &other_binary).unwrap();
    std::fs::remove_file(rs.join("text.txt")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(rs.join("perm.sh"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }
    commit_seal(&rs, "o2");
    let rs_log = parse(&stdout_of(
        &p(&rs).args(["log", "--format", "json"]).output().unwrap(),
    ));
    for (index, block) in rs_log.get("blocks").as_array().iter().enumerate() {
        let id = field(block, "block_id");
        c.keep(
            &format!("show-operations-{index}"),
            Corpus::cmd(&rs, &["show", &id, "--format", "json"]),
            &[0],
        );
    }
    c.keep(
        "checkout-patchplan-binary",
        Corpus::cmd(
            &rs,
            &[
                "checkout",
                "--patch-plan",
                "--format",
                "json",
                "--content-path",
                "bin.dat",
            ],
        ),
        &[0],
    );

    // ---- an edit and then the deletion of the same file in one queue: the edit's node no longer resolves
    {
        let ru = setup_repo(&w, "ru");
        std::fs::write(ru.join("a.txt"), b"hello\n").unwrap();
        commit_seal(&ru, "genesis");
        std::fs::write(ru.join("a.txt"), b"hello, edited\n").unwrap();
        must(
            &p(&ru).args(["commit", "-m", "edit a"]).output().unwrap(),
            "commit edit",
        );
        std::fs::remove_file(ru.join("a.txt")).unwrap();
        must(
            &p(&ru).args(["commit", "-m", "delete a"]).output().unwrap(),
            "commit delete",
        );
        c.keep(
            "status-unresolved",
            Corpus::cmd(&ru, &["status", "--format", "json"]),
            &[0],
        );
        let st = parse(&stdout_of(
            &p(&ru)
                .args(["status", "--format", "json"])
                .output()
                .unwrap(),
        ));
        let edit_patch = field(&st.get("queue").get("patches").as_array()[0], "patch_id");
        c.keep(
            "show-unresolved",
            Corpus::cmd(&ru, &["show", &edit_patch, "--format", "json"]),
            &[0],
        );
    }

    // ---- verify with a failed stage, and a halted one
    {
        use prikk_object::{ObjectEnvelope, ObjectType};
        use prikk_store::{FileObjectStore, ObjectWriter, RepositoryLayout};
        let rv = setup_repo(&w, "rv");
        let layout = RepositoryLayout::open(&rv).unwrap();
        let mut objects = FileObjectStore::new(layout.clone());
        let stray_id = objects
            .write_object(&ObjectEnvelope::unsigned(
                ObjectType::Blob,
                1,
                b"payload".to_vec(),
            ))
            .unwrap();
        let prefix_dir = layout
            .object_path(ObjectType::Blob, stray_id)
            .parent()
            .unwrap()
            .to_path_buf();
        std::fs::create_dir_all(prefix_dir.join("stray-directory")).unwrap();
        c.keep(
            "verify-stage-failed",
            Corpus::cmd(&rv, &["verify", "--format", "json"]),
            &[1],
        );
        c.keep(
            "verify-stage-halted",
            Corpus::cmd(
                &rv,
                &["verify", "--format", "json", "--stop-on-first-error"],
            ),
            &[1],
        );
    }

    // ---- refusals: the one-document table's cases, and the two `over-max-bytes` objects
    {
        let f = crate::j1a_one_json_document::fixture();
        for (name, dir, args, _command, _id) in crate::j1a_one_json_document::refusal_cases(&f) {
            let mut command = p(&dir);
            command.args(&args);
            c.keep(&format!("refusal: {name}"), command, &[1]);
        }
        c.keep(
            "refusal: cat over-max-bytes",
            Corpus::cmd(
                &f.repo,
                &[
                    "cat",
                    "--path",
                    "a.txt",
                    "--max-bytes",
                    "3",
                    "--format",
                    "json",
                ],
            ),
            &[1],
        );
        let out = format!("{w_str}/ex-over");
        c.keep(
            "refusal: extract over-max-bytes",
            Corpus::cmd(
                &f.repo,
                &[
                    "extract",
                    "--ref",
                    "heads/main",
                    &out,
                    "--max-bytes",
                    "3",
                    "--format",
                    "json",
                ],
            ),
            &[1],
        );
    }

    // ---- warnings: a torn tail on the active WAL, on the ref log and on a blob container
    {
        use prikk_store::{ContainerSlot, RepositoryLayout};
        use std::io::Write as _;
        let rw = setup_repo(&w, "rw");
        std::fs::write(rw.join("a.txt"), b"a\n").unwrap();
        commit_seal(&rw, "a");
        std::fs::write(rw.join("b.txt"), b"b\n").unwrap();
        must(
            &p(&rw).args(["commit", "-m", "queued"]).output().unwrap(),
            "commit queued",
        );
        let layout = RepositoryLayout::open(&rw).unwrap();
        support::append_torn_ref_log_tail(&layout.ref_log_container_slot_path(ContainerSlot::A));
        for tail in [
            rw.join(".prikk/active/default/queue.wal"),
            rw.join(".prikk/containers/blob/a.container"),
        ] {
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&tail)
                .unwrap();
            file.write_all(&[1, 2, 3]).unwrap();
        }
        c.keep(
            "verify-warnings",
            Corpus::cmd(&rw, &["verify", "--format", "json"]),
            &[0, 1],
        );
    }

    // ---- a publication in flight, then stopped
    #[cfg(unix)]
    {
        use std::process::Stdio;
        use std::time::{Duration, Instant};
        let rl = setup_repo(&w, "rl");
        std::fs::write(rl.join("a.txt"), b"a\n").unwrap();
        commit_seal(&rl, "a");
        let go = w.join("go");
        let mut waiting = go.clone().into_os_string();
        waiting.push(".waiting");
        let waiting = PathBuf::from(waiting);
        let mut tag = p(&rl);
        tag.env("PRIKK_TEST_PAUSE_AFTER_POINTER", &go)
            .args(["tag", "create", "tags/lead", "--target", "heads/main"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = tag.spawn().unwrap();
        let started = Instant::now();
        while !waiting.exists() {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "the tag never paused"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        c.keep(
            "verify-inflight",
            Corpus::cmd(&rl, &["verify", "--format", "json"]),
            &[0, 1],
        );
        child.kill().unwrap();
        let _ = child.wait();
        remove_lock_files(&rl.join(".prikk"));
        c.keep(
            "verify-lead",
            Corpus::cmd(&rl, &["verify", "--format", "json"]),
            &[0, 1],
        );
        c.keep(
            "status-lead",
            Corpus::cmd(&rl, &["status", "--format", "json"]),
            &[0],
        );
    }
    c
}

#[cfg(unix)]
fn remove_lock_files(dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            remove_lock_files(&path);
        } else if path.extension().is_some_and(|e| e == "lock") {
            let _ = std::fs::remove_file(&path);
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------------------------
// Flattening

/// The paths of one document, `[]` for an array's elements: path → (type names seen, number of objects/elements holding it, number of those that were null).
#[derive(Default, Clone)]
pub(crate) struct PathStats {
    pub(crate) types: BTreeSet<&'static str>,
    pub(crate) values: BTreeSet<String>,
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Walk `value` at `path`, recording every path's types and string values, the deepest nesting, and any number outside the bound.
fn walk(
    value: &Value,
    path: &str,
    depth: usize,
    paths: &mut BTreeMap<String, PathStats>,
    max_depth: &mut usize,
    bad_numbers: &mut Vec<String>,
) {
    *max_depth = (*max_depth).max(depth);
    let stats = paths.entry(path.to_string()).or_default();
    stats.types.insert(type_name(value));
    match value {
        Value::Number(text) => {
            let ok = !text.is_empty()
                && text.bytes().all(|b| b.is_ascii_digit())
                && text.parse::<u64>().is_ok_and(|n| n < (1u64 << 53)); // at most 2^53 - 1
            if !ok {
                bad_numbers.push(format!("{path} = {text}"));
            }
        }
        Value::String(text) => {
            if stats.values.len() < 200 {
                stats.values.insert(text.clone());
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(
                    item,
                    &format!("{path}[]"),
                    depth + 1,
                    paths,
                    max_depth,
                    bad_numbers,
                );
            }
        }
        Value::Object(map) => {
            for (key, child) in map {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                walk(child, &child_path, depth + 1, paths, max_depth, bad_numbers);
            }
        }
        _ => {}
    }
}

/// Every object path that appears in `value` (`""` for the root, `blocks[]` for an element of `blocks`), with each occurrence's key set and null keys.
fn object_occurrences(
    value: &Value,
    path: &str,
    out: &mut Vec<(String, BTreeSet<String>, BTreeSet<String>)>,
) {
    match value {
        Value::Object(map) => {
            let keys: BTreeSet<String> = map.keys().cloned().collect();
            let nulls: BTreeSet<String> = map
                .iter()
                .filter(|(_, v)| v.is_null())
                .map(|(k, _)| k.clone())
                .collect();
            out.push((path.to_string(), keys, nulls));
            for (key, child) in map {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                object_occurrences(child, &child_path, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                object_occurrences(item, &format!("{path}[]"), out);
            }
        }
        _ => {}
    }
}

/// What the corpus emitted for one schema: the paths, and, per path, in how many occurrences of its parent object it was present, absent or null.
pub(crate) struct SchemaFacts {
    pub(crate) paths: BTreeMap<String, PathStats>,
    /// path → (present, absent, null) over every occurrence of its parent object.
    pub(crate) presence: BTreeMap<String, (usize, usize, usize)>,
    pub(crate) max_depth: usize,
    pub(crate) bad_numbers: Vec<String>,
    pub(crate) cases: Vec<String>,
}

pub(crate) fn facts() -> BTreeMap<String, SchemaFacts> {
    let mut by_schema: BTreeMap<String, SchemaFacts> = BTreeMap::new();
    for doc in corpus() {
        let facts = by_schema
            .entry(doc.schema.clone())
            .or_insert_with(|| SchemaFacts {
                paths: BTreeMap::new(),
                presence: BTreeMap::new(),
                max_depth: 0,
                bad_numbers: Vec::new(),
                cases: Vec::new(),
            });
        facts.cases.push(doc.case.clone());
        let mut max_depth = facts.max_depth;
        let mut bad = Vec::new();
        walk(
            &doc.value,
            "",
            0,
            &mut facts.paths,
            &mut max_depth,
            &mut bad,
        );
        facts.max_depth = max_depth;
        facts
            .bad_numbers
            .extend(bad.into_iter().map(|b| format!("{}: {b}", doc.case)));
    }
    // Presence needs every key any occurrence of an object path holds.
    for (schema, facts) in &mut by_schema {
        let mut occurrences = Vec::new();
        let mut keys_of: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for doc in corpus().iter().filter(|d| &d.schema == schema) {
            let mut here = Vec::new();
            object_occurrences(&doc.value, "", &mut here);
            for (path, keys, _) in &here {
                keys_of
                    .entry(path.clone())
                    .or_default()
                    .extend(keys.iter().cloned());
            }
            occurrences.extend(here);
        }
        for (path, keys, nulls) in &occurrences {
            for key in keys_of.get(path).into_iter().flatten() {
                let child = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                let entry = facts.presence.entry(child).or_insert((0, 0, 0));
                if keys.contains(key) {
                    entry.0 += 1;
                    if nulls.contains(key) {
                        entry.2 += 1;
                    }
                } else {
                    entry.1 += 1;
                }
            }
        }
    }
    by_schema
}

/// `PRIKK_J1D_DUMP=<file>`: the measured inventory, for the page's author.
#[test]
fn dump_the_inventory_when_asked() {
    let Ok(file) = std::env::var("PRIKK_J1D_DUMP") else {
        return;
    };
    let mut out = String::new();
    for (schema, facts) in facts() {
        out.push_str(&format!(
            "## {schema} (cases: {})\n",
            facts.cases.join(", ")
        ));
        for (path, stats) in &facts.paths {
            if path.is_empty() {
                continue;
            }
            let (present, absent, null) = facts.presence.get(path).copied().unwrap_or((0, 0, 0));
            let types: Vec<&str> = stats.types.iter().copied().collect();
            let values: Vec<&String> = stats.values.iter().take(14).collect();
            out.push_str(&format!(
                "{path} | {} | present {present} absent {absent} null {null}",
                types.join("/")
            ));
            if !values.is_empty() && stats.values.len() <= 14 {
                out.push_str(&format!(" | values {values:?}"));
            }
            out.push('\n');
        }
        out.push_str(&format!(
            "   depth {} bad_numbers {:?}\n",
            facts.max_depth, facts.bad_numbers
        ));
    }
    std::fs::write(file, out).unwrap();
}

// ------------------------------------------------------------------------------------------------------------------------------------------
// The page

const PAGE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/src/reference/json.md"
);

/// One row of a schema's table.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) types: BTreeSet<String>,
    pub(crate) class: String,
    pub(crate) since: String,
    pub(crate) notes: String,
}

/// schema name → path → row; and the two generated lists (store-unchanged ids, `refused` cases), as the page writes them.
pub(crate) struct Page {
    pub(crate) schemas: BTreeMap<String, BTreeMap<String, Row>>,
    pub(crate) store_unchanged: BTreeSet<String>,
    pub(crate) refused: BTreeSet<String>,
    /// The page's marked list of closed sets, as `` `schema`: `path` `` lines.
    pub(crate) closed_block: BTreeSet<String>,
}

pub(crate) fn parse_page(text: &str) -> Page {
    let mut schemas: BTreeMap<String, BTreeMap<String, Row>> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut store_unchanged = BTreeSet::new();
    let mut refused = BTreeSet::new();
    let mut closed_block = BTreeSet::new();
    let mut in_list: Option<&str> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## `") {
            let name = rest.trim_end_matches('`');
            // A schema section is `<name>-v<N>` (0.73.0: `log-report-v2` stands beside `log-report-v1`, which `log --positions` still prints).
            current = name
                .rsplit_once("-v")
                .is_some_and(|(_, number)| {
                    !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
                })
                .then(|| name.to_string());
            if let Some(name) = &current {
                schemas.entry(name.clone()).or_default();
            }
            continue;
        }
        if line.starts_with("## ") || line.starts_with("### ") {
            if line.starts_with("## ") {
                current = None;
            }
            continue;
        }
        match line {
            "<!-- store-unchanged -->" => in_list = Some("store"),
            "<!-- refused-list -->" => in_list = Some("refused"),
            "<!-- closed-sets -->" => in_list = Some("closed"),
            "<!-- /store-unchanged -->" | "<!-- /refused-list -->" | "<!-- /closed-sets -->" => {
                in_list = None;
            }
            _ => {}
        }
        if let (Some(which), Some(item)) = (in_list, line.strip_prefix("- ")) {
            match which {
                "store" => {
                    store_unchanged.insert(item.trim_matches('`').to_string());
                }
                "closed" => {
                    closed_block.insert(item.to_string());
                }
                _ => {
                    refused.insert(item.to_string());
                }
            }
            continue;
        }
        let (Some(name), Some(body)) = (&current, line.strip_prefix("| `")) else {
            continue;
        };
        let Some((path, rest)) = body.split_once("` | ") else {
            continue;
        };
        let rest = rest.trim_end_matches(" |").trim_end_matches('|');
        let cells: Vec<&str> = rest.splitn(4, " | ").collect();
        assert!(cells.len() >= 3, "a row with too few cells: {line}");
        let notes = cells.get(3).copied().unwrap_or("").replace("\\|", "|");
        schemas.get_mut(name).unwrap().insert(
            path.to_string(),
            Row {
                types: cells[0].split(" or ").map(str::to_string).collect(),
                class: cells[1].to_string(),
                since: cells[2].to_string(),
                notes,
            },
        );
    }
    Page {
        schemas,
        store_unchanged,
        refused,
        closed_block,
    }
}

/// The values of a `closed: a, b, c` set in a row's notes (up to the first `;`), if it has one.
fn closed_set(notes: &str) -> Option<BTreeSet<String>> {
    let rest = notes.split("closed: ").nth(1)?;
    let list = rest.split(';').next().unwrap_or(rest);
    Some(
        list.split(", ")
            .map(|v| v.trim().trim_end_matches('.').to_string())
            .collect(),
    )
}

/// The release a field not yet released ships in: **the next minor of the workspace version** (in v0 a new field is a runtime change, and every runtime
/// change is a minor).
fn next_minor() -> (u64, u64, u64) {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml")).unwrap();
    let version = manifest
        .lines()
        .find_map(|line| {
            let rest = line
                .strip_prefix("version")?
                .trim_start()
                .strip_prefix('=')?
                .trim();
            rest.strip_prefix('"')?
                .strip_suffix('"')
                .map(str::to_string)
        })
        .expect("the workspace version");
    let parts: Vec<u64> = version.split('.').map(|p| p.parse().unwrap()).collect();
    (parts[0], parts[1] + 1, 0)
}

fn release_tuple(text: &str) -> Option<(u64, u64, u64)> {
    if !is_release(text) {
        return None;
    }
    let parts: Vec<u64> = text.split('.').map(|p| p.parse().unwrap()).collect();
    Some((parts[0], parts[1], parts[2]))
}

/// The path of the row that holds `path`: an element's holder is its array, a field's holder is its object (`a[].b` is held by `a[]`).
fn parent_path(path: &str) -> Option<String> {
    if let Some(array) = path.strip_suffix("[]") {
        return Some(array.to_string()).filter(|p| !p.is_empty());
    }
    path.rsplit_once('.').map(|(parent, _)| parent.to_string())
}

fn is_release(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// **The conformance check.** Every problem is a line; none is the pass.
pub(crate) fn check(page: &Page, facts: &BTreeMap<String, SchemaFacts>) -> Vec<String> {
    let mut problems = Vec::new();
    for schema in facts.keys() {
        if !page.schemas.contains_key(schema) {
            problems.push(format!("{schema}: emitted, and has no section on the page"));
        }
    }
    for schema in page.schemas.keys() {
        if !facts.contains_key(schema) {
            problems.push(format!(
                "{schema}: on the page, and no case of the corpus emits it"
            ));
        }
    }
    for (schema, rows) in &page.schemas {
        let Some(f) = facts.get(schema) else { continue };
        for (path, stats) in &f.paths {
            if path.is_empty() {
                continue;
            }
            let Some(row) = rows.get(path) else {
                problems.push(format!(
                    "{schema}: `{path}` is emitted and is not on the page"
                ));
                continue;
            };
            // The type.
            for t in stats.types.iter().filter(|t| **t != "null") {
                if !row.types.contains(*t) {
                    problems.push(format!(
                        "{schema}: `{path}` emits {t}, the page says {:?}",
                        row.types
                    ));
                }
            }
            // The presence class, over every occurrence of the parent object (an array container or element has none of its own).
            if !path.ends_with("[]") {
                let (present, absent, null) = f.presence.get(path).copied().unwrap_or((0, 0, 0));
                match row.class.as_str() {
                    "P" if absent > 0 || null > 0 => problems.push(format!(
                        "{schema}: `{path}` is P and is absent {absent} times and null {null} times (of {})",
                        present + absent
                    )),
                    "N" if absent > 0 => problems.push(format!("{schema}: `{path}` is N and is absent {absent} times")),
                    "A" if null > 0 => problems.push(format!("{schema}: `{path}` is A and is null {null} times")),
                    "P" | "N" | "A" => {}
                    other => problems.push(format!("{schema}: `{path}` has the class {other:?}")),
                }
            }
            // A closed set.
            if let Some(set) = closed_set(&row.notes) {
                for value in &stats.values {
                    if !set.contains(value) {
                        problems.push(format!("{schema}: `{path}` emits {value:?}, which is not in its closed set {set:?}"));
                    }
                }
            }
        }
        for (path, row) in rows {
            let flagged = row.notes.starts_with("[code]");
            let emitted = f.paths.contains_key(path);
            if flagged && emitted {
                problems.push(format!(
                    "{schema}: `{path}` is flagged [code] and a fixture emits it: take the flag off"
                ));
            }
            if !flagged && !emitted {
                problems.push(format!("{schema}: `{path}` is on the page, is not flagged [code], and no fixture emits it"));
            }
            match release_tuple(&row.since) {
                None => problems.push(format!("{schema}: `{path}` has the since {:?}", row.since)),
                Some(since) => {
                    if since > next_minor() {
                        problems.push(format!(
                            "{schema}: `{path}` is since {}, later than the next release",
                            row.since
                        ));
                    }
                    // No row is earlier than the row that holds it (the nearest holder that has a row).
                    let mut holder = parent_path(path);
                    while let Some(held_by) = holder {
                        if let Some(parent_row) = rows.get(&held_by) {
                            if let Some(parent_since) = release_tuple(&parent_row.since) {
                                if since < parent_since {
                                    problems.push(format!(
                                        "{schema}: `{path}` is since {}, earlier than `{held_by}`, which holds it, since {}",
                                        row.since, parent_row.since
                                    ));
                                }
                            }
                            break;
                        }
                        holder = parent_path(&held_by);
                    }
                }
            }
            if !["P", "N", "A"].contains(&row.class.as_str()) {
                problems.push(format!("{schema}: `{path}` has the class {:?}", row.class));
            }
        }
        if f.max_depth > 12 {
            problems.push(format!("{schema}: nesting {} is past 12", f.max_depth));
        }
        for bad in &f.bad_numbers {
            problems.push(format!("{schema}: a number outside 0..=2^53-1: {bad}"));
        }
    }
    problems
}

fn page_text() -> String {
    std::fs::read_to_string(PAGE).unwrap_or_else(|e| panic!("{PAGE}: {e}"))
}

#[test]
fn the_page_is_true_of_every_document_the_binary_emits() {
    let page = parse_page(&page_text());
    let problems = check(&page, &facts());
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The two generated lists on the page are the test's own: the ids that have a store-unchanged row, and the cases that print `refused`.
#[test]
fn the_generated_lists_on_the_page_are_the_tests_own() {
    let page = parse_page(&page_text());
    let mut rows: BTreeSet<String> = crate::j1b_details_and_the_store::STORE_UNCHANGED_ROWS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    // The two with their own tests (`an_ordinary_held_lock_is_lock_conflict_…`, `a_held_lock_and_an_interrupted_publication_…`).
    rows.insert("lock-conflict".to_string());
    rows.insert("interrupted-publication".to_string());
    assert_eq!(page.store_unchanged, rows, "the page's store-unchanged ids");
    let f = crate::j1a_one_json_document::fixture();
    let refused: BTreeSet<String> = crate::j1a_one_json_document::refusal_cases(&f)
        .iter()
        .filter(|case| case.4 == "refused")
        .map(|case| format!("`{}`: {}", case.3, case.0))
        .collect();
    assert_eq!(
        page.refused, refused,
        "the page's list of where `refused` can appear"
    );
}

/// **The closed sets: the block and the rows are one list.** The marked block on the page names every row whose notes say `closed:` (but each
/// `schema_version`, which is closed everywhere), and each `schema_version` row is closed.
#[test]
fn the_closed_sets_block_is_the_rows_closed_sets() {
    let page = parse_page(&page_text());
    assert_eq!(
        page.closed_block,
        closed_rows(&page),
        "the page's list of closed sets against its rows"
    );
    for (schema, rows) in &page.schemas {
        let row = rows
            .get("schema_version")
            .unwrap_or_else(|| panic!("{schema} has no schema_version row"));
        assert!(
            row.notes.contains("closed: "),
            "{schema}: schema_version is closed"
        );
    }
}

/// The block's line for every closed row but `schema_version`: `` - `schema`: `path` ``.
fn closed_rows(page: &Page) -> BTreeSet<String> {
    page.schemas
        .iter()
        .flat_map(|(schema, rows)| {
            rows.iter()
                .filter(|(path, row)| {
                    path.as_str() != "schema_version" && row.notes.contains("closed: ")
                })
                .map(move |(path, _)| format!("`{schema}`: `{path}`"))
        })
        .collect()
}

/// **Red control:** a row that becomes closed without the block saying so, and a block line no row backs, both break the equality.
#[test]
fn control_a_closed_row_the_block_does_not_name_and_a_block_line_no_row_backs_fail() {
    let mut more = parse_page(&page_text());
    more.schemas
        .get_mut("tree-listing-v1")
        .unwrap()
        .get_mut("entries[].encoding")
        .unwrap()
        .notes = "closed: text, binary".to_string();
    assert_ne!(
        more.closed_block,
        closed_rows(&more),
        "a closed row the block does not name"
    );
    let mut extra = parse_page(&page_text());
    extra
        .closed_block
        .insert("`tree-listing-v1`: `entries[].mode`".to_string());
    assert_ne!(
        extra.closed_block,
        closed_rows(&extra),
        "a block line no row backs"
    );
}

// ------------------------------------------------------------------------------------------------------------------------------------------
// The A rules, proved by the fixtures

fn docs_of<'a>(schema: &'a str) -> impl Iterator<Item = &'a Doc> + 'a {
    corpus().iter().filter(move |d| d.schema == schema)
}

fn has(value: &Value, key: &str) -> bool {
    matches!(value, Value::Object(map) if map.contains_key(key))
}

/// `diff`: `from` is absent exactly for `added`, `to` exactly for `deleted`, `from_path` is present exactly for `renamed`; `from.queued_patches` is
/// present exactly on the left side of a bare `diff`. **Red control:** swap one of the conditions below: the corpus has an entry of each status.
#[test]
fn a_rule_diff_entries() {
    let mut seen = BTreeSet::new();
    for doc in docs_of("diff-report-v1") {
        for entry in doc.value.get("entries").as_array() {
            let status = entry.get("status").as_str().to_string();
            assert_eq!(
                has(entry, "from"),
                status != "added",
                "{}: {status}",
                doc.case
            );
            assert_eq!(
                has(entry, "to"),
                status != "deleted",
                "{}: {status}",
                doc.case
            );
            assert_eq!(
                has(entry, "from_path"),
                status == "renamed",
                "{}: {status}",
                doc.case
            );
            seen.insert(status);
        }
        let bare = matches!(doc.case.as_str(), "diff-bare" | "diff-worktree");
        assert_eq!(
            has(doc.value.get("from"), "queued_patches"),
            bare,
            "{}",
            doc.case
        );
        assert!(!has(doc.value.get("to"), "queued_patches"), "{}", doc.case);
    }
    for status in ["added", "deleted", "renamed"] {
        assert!(seen.contains(status), "the corpus has no {status} entry");
    }
}

/// `cat`, `tree` and `diff`: `content_id` is present exactly for a binary file. **Red control:** `encoding` compared the other way.
#[test]
fn a_rule_content_id_is_for_binary_files() {
    let (mut binary, mut text) = (0, 0);
    let mut check = |case: &str, entry: &Value| {
        let is_binary = entry.get("encoding").as_str() == "binary";
        assert_eq!(has(entry, "content_id"), is_binary, "{case}");
        if is_binary { binary += 1 } else { text += 1 }
    };
    for doc in docs_of("path-content-v1") {
        check(&doc.case, &doc.value);
    }
    for doc in docs_of("tree-listing-v1") {
        for entry in doc.value.get("entries").as_array() {
            check(&doc.case, entry);
        }
    }
    assert!(
        binary > 0 && text > 0,
        "the corpus has both: binary {binary}, text {text}"
    );
}

/// `verify`'s stages: `message` exactly when `failed`, `blocked_by` exactly when `not_evaluated`, `after` exactly when `halted`. All four statuses occur.
#[test]
fn a_rule_verify_stages() {
    let mut seen = BTreeSet::new();
    for doc in docs_of("verify-report-v1") {
        for stage in doc.value.get("stages").as_array() {
            let status = stage.get("status").as_str().to_string();
            assert_eq!(
                has(stage, "message"),
                status == "failed",
                "{}: {status}",
                doc.case
            );
            assert_eq!(
                has(stage, "blocked_by"),
                status == "not_evaluated",
                "{}: {status}",
                doc.case
            );
            assert_eq!(
                has(stage, "after"),
                status == "halted",
                "{}: {status}",
                doc.case
            );
            seen.insert(status);
        }
    }
    let want: BTreeSet<String> = ["evaluated", "failed", "not_evaluated", "halted"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(seen, want);
}

/// `verify`: the `ways_out` kinds that stand beside `verdict.ok` `true` are warnings, and the page's `ways_out` row names each (0.64.0
/// Series 2d W2a: it said the array was empty then). **Red control:** the row's old words.
#[test]
fn a_rule_ways_out_beside_an_ok_verdict() {
    let mut seen = BTreeSet::new();
    for doc in docs_of("verify-report-v1") {
        if matches!(doc.value.get("verdict").get("ok"), Value::Bool(true)) {
            for way in doc.value.get("ways_out").as_array() {
                seen.insert(way.get("kind").as_str().to_string());
            }
        }
    }
    let want: BTreeSet<String> = ["ref-publication", "stale-temps", "unjudgeable-temps"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(seen, want);
    let page = page_text();
    let row = page
        .lines()
        .find(|line| line.starts_with("| `ways_out` | array |"))
        .unwrap();
    for kind in &seen {
        assert!(row.contains(&format!("`{kind}`")), "{kind}: {row}");
    }
}

/// `show`'s content union: the keys of `content` depend on `content.kind`, exactly; a blob content object likewise; a path is `{path}` or
/// `{unresolved_node_id, reason}`. **Red control:** drop a key from a kind's list: the fixture that has that kind fails.
#[test]
fn a_rule_show_content_union_and_paths() {
    let blob = |value: &Value, case: &str| {
        let kind = value.get("kind").as_str();
        let keys: BTreeSet<&str> = match value {
            Value::Object(map) => map.keys().map(String::as_str).collect(),
            _ => panic!(),
        };
        let want: BTreeSet<&str> = match kind {
            "text" => ["kind", "text"].into(),
            "binary" => ["kind", "blob_id", "size"].into(),
            "unavailable" => ["kind", "blob_id"].into(),
            other => panic!("{case}: blob kind {other}"),
        };
        assert_eq!(keys, want, "{case}: blob {kind}");
    };
    let mut kinds = BTreeSet::new();
    let (mut resolved, mut unresolved) = (0, 0);
    for doc in docs_of("show-report-v1").chain(docs_of("status-report-v1")) {
        let patches = if doc.schema == "show-report-v1" {
            doc.value.get("patches").as_array().to_vec()
        } else {
            doc.value.get("queue").get("patches").as_array().to_vec()
        };
        for patch in &patches {
            for op in patch.get("operations").as_array() {
                for path in op.get("paths").as_array() {
                    let keys: BTreeSet<&str> = match path {
                        Value::Object(map) => map.keys().map(String::as_str).collect(),
                        _ => panic!(),
                    };
                    if keys.contains("path") {
                        assert_eq!(keys, ["path"].into(), "{}", doc.case);
                        resolved += 1;
                    } else {
                        // `show` says why a node does not resolve; `status` names the node only.
                        let want: BTreeSet<&str> = if doc.schema == "show-report-v1" {
                            ["unresolved_node_id", "reason"].into()
                        } else {
                            ["unresolved_node_id"].into()
                        };
                        assert_eq!(keys, want, "{}", doc.case);
                        unresolved += 1;
                    }
                }
                if doc.schema != "show-report-v1" {
                    continue;
                }
                let content = op.get("content");
                let kind = content.get("kind").as_str().to_string();
                let keys: BTreeSet<&str> = match content {
                    Value::Object(map) => map.keys().map(String::as_str).collect(),
                    _ => panic!(),
                };
                let want: BTreeSet<&str> = match kind.as_str() {
                    "create-file" => ["kind", "content", "mode"].into(),
                    "edit-text" => ["kind", "old_span_text", "replacement_text"].into(),
                    "delete-node" => ["kind", "preimage"].into(),
                    "replace-binary" => ["kind", "old", "new"].into(),
                    "rename-path" => ["kind", "author_key_id", "author_key_ids"].into(),
                    "change-perm" => ["kind", "old_mode", "new_mode"].into(),
                    "create-symlink" => ["kind", "target"].into(),
                    other => panic!("{}: content kind {other}", doc.case),
                };
                assert_eq!(keys, want, "{}: {kind}", doc.case);
                match kind.as_str() {
                    "create-file" => blob(content.get("content"), &doc.case),
                    "replace-binary" => {
                        blob(content.get("old"), &doc.case);
                        blob(content.get("new"), &doc.case);
                    }
                    "delete-node" => {
                        let pre = content.get("preimage");
                        assert_eq!(pre.get("kind").as_str(), "file", "{}", doc.case);
                        blob(pre.get("content"), &doc.case);
                    }
                    _ => {}
                }
                kinds.insert(kind);
            }
        }
    }
    assert!(
        resolved > 0 && unresolved > 0,
        "resolved {resolved}, unresolved {unresolved}"
    );
    for kind in [
        "create-file",
        "edit-text",
        "delete-node",
        "replace-binary",
        "rename-path",
        "change-perm",
    ] {
        assert!(kinds.contains(kind), "the corpus has no {kind} operation");
    }
}

/// `checkout --patch-plan`'s content: `text` carries `text`, `binary` carries `blob_id` and `size`.
#[test]
fn a_rule_patch_plan_content() {
    let mut seen = BTreeSet::new();
    for doc in docs_of("patch-plan-content-v1") {
        for entry in doc.value.get("content").as_array() {
            let content = entry.get("content");
            let kind = content.get("kind").as_str().to_string();
            let keys: BTreeSet<&str> = match content {
                Value::Object(map) => map.keys().map(String::as_str).collect(),
                _ => panic!(),
            };
            let want: BTreeSet<&str> = match kind.as_str() {
                "text" => ["kind", "text"].into(),
                "binary" => ["kind", "blob_id", "size"].into(),
                "opaque" => ["kind", "size"].into(),
                other => panic!("{other}"),
            };
            assert_eq!(keys, want, "{}: {kind}", doc.case);
            seen.insert(kind);
        }
    }
    assert!(seen.contains("text") && seen.contains("binary"));
}

/// `refusal-v1`'s `details`: `null` except for the ids that define an object, with the keys the page names.
#[test]
fn a_rule_refusal_details() {
    for doc in docs_of("refusal-v1") {
        let id = doc.value.get("refusal").as_str().to_string();
        let details = doc.value.get("details");
        let keys: Option<BTreeSet<&str>> = match details {
            Value::Object(map) => Some(map.keys().map(String::as_str).collect()),
            Value::Null => None,
            other => panic!("{}: details is {other:?}", doc.case),
        };
        let want: Option<BTreeSet<&str>> = match (id.as_str(), doc.case.as_str()) {
            ("claim-not-found" | "not-a-claim" | "claim-has-several-parents", _) => {
                Some(["claim_id"].into())
            }
            ("over-max-bytes", case) if case.contains("cat") => Some(["size", "max_bytes"].into()),
            ("over-max-bytes", _) => Some(["total_bytes", "max_bytes"].into()),
            _ => None,
        };
        assert_eq!(keys, want, "{}: {id}", doc.case);
    }
}

// ------------------------------------------------------------------------------------------------------------------------------------------
// Red controls: the check must fail when the page, or the documents, are wrong.

fn page_with(edit: impl Fn(&str) -> String) -> Page {
    parse_page(&edit(&page_text()))
}

/// A path emitted and not on the page. **This is the control the handoff names:** remove one row.
#[test]
fn control_a_path_emitted_and_not_on_the_page_fails() {
    let page = page_with(|text| {
        text.lines()
            .filter(|line| !line.starts_with("| `entries[].minimal` |"))
            .collect::<Vec<_>>()
            .join("\n")
    });
    let problems = check(&page, &facts());
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`entries[].minimal` is emitted and is not on the page")),
        "{problems:?}"
    );
}

/// A P path missing from a document: the facts say an object lacked a field the page calls P.
#[test]
fn control_a_p_path_missing_fails() {
    let page = parse_page(&page_text());
    let mut facts = facts();
    let f = facts.get_mut("status-report-v1").unwrap();
    let entry = f.presence.get_mut("active_wal_records").unwrap();
    entry.1 += 1;
    let problems = check(&page, &facts);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`active_wal_records` is P and is absent")),
        "{problems:?}"
    );
}

/// A number past the bound, and a nesting past 12.
#[test]
fn control_a_number_past_the_bound_and_a_deep_nesting_fail() {
    let page = parse_page(&page_text());
    let mut facts = facts();
    let f = facts.get_mut("status-report-v1").unwrap();
    f.bad_numbers
        .push("case: active_wal_records = 9007199254740992".to_string());
    f.max_depth = 13;
    let problems = check(&page, &facts);
    assert!(
        problems.iter().any(|p| p.contains("outside 0..=2^53-1")),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("past 12")),
        "{problems:?}"
    );
    // And the walk itself measures what it should: 2^53 is past the bound, 2^53 - 1 is not, a minus sign and a fraction are.
    for (text, bad) in [
        ("9007199254740991", false),
        ("9007199254740992", true),
        ("-1", true),
        ("1.5", true),
        ("1e3", true),
    ] {
        let mut paths = BTreeMap::new();
        let (mut depth, mut bads) = (0, Vec::new());
        walk(
            &Value::Number(text.to_string()),
            "n",
            0,
            &mut paths,
            &mut depth,
            &mut bads,
        );
        assert_eq!(!bads.is_empty(), bad, "{text}");
    }
}

/// A closed set that lacks a value emitted, a row whose type is not the type emitted, and a `[code]` row a fixture emits.
#[test]
fn control_a_closed_set_a_type_and_a_flag_fail() {
    let page = page_with(|text| {
        text.replace(
            "closed: evaluated, failed, not_evaluated, halted",
            "closed: evaluated, failed, halted",
        )
    });
    assert!(
        check(&page, &facts())
            .iter()
            .any(|p| p.contains("`stages[].status` emits \"not_evaluated\"")),
        "a closed set without a value emitted"
    );
    let page =
        page_with(|text| text.replace("| `queue.count` | integer |", "| `queue.count` | string |"));
    assert!(
        check(&page, &facts())
            .iter()
            .any(|p| p.contains("`queue.count` emits integer")),
        "a type that is not the type emitted"
    );
    let page = page_with(|text| {
        text.replace(
            "| `queue.hard_limit` | integer | N | 0.35.0 | ",
            "| `queue.hard_limit` | integer | N | 0.35.0 | [code] ",
        )
    });
    assert!(
        check(&page, &facts())
            .iter()
            .any(|p| p.contains("`queue.hard_limit` is flagged [code] and a fixture emits it")),
        "a flag that should come off"
    );
    let page = page_with(|text| {
        text.replace(
            "| `queue.hard_limit` | integer | N |",
            "| `queue.hard_limit` | integer | P |",
        )
    });
    assert!(
        check(&page, &facts())
            .iter()
            .any(|p| p.contains("`queue.hard_limit` is P and is absent 0 times and null")),
        "a null where the page says P"
    );
}

/// **The `since` column has two checks** (J-1d review): no row is later than the next release, and no row is earlier than its parent. **Red control:**
/// `details` at 0.60.0 with `details.holder_pid` at 0.54.0 (the error the first page had), and a row dated after the next release.
#[test]
fn control_a_since_earlier_than_its_parent_or_later_than_the_next_release_fails() {
    let page = page_with(|text| {
        text.replace(
            "| `details.holder_pid` | integer | A | 0.60.0 |",
            "| `details.holder_pid` | integer | A | 0.54.0 |",
        )
    });
    let problems = check(&page, &facts());
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`details.holder_pid` is since 0.54.0, earlier than `details`")),
        "{problems:?}"
    );
    // The row dated after the next release is derived from the workspace version, never typed: the cut moves the workspace to 0.60.0, whose next minor is
    // 0.61.0, and a control that typed 0.61.0 stopped being "later than the next release" at that commit (found by the 0.60.0 prep's gates).
    let (major, minor, patch) = next_minor();
    let later = format!("{major}.{}.{patch}", minor + 1);
    let page = page_with(|text| {
        text.replace(
            "| `details` | object | N | 0.60.0 |",
            &format!("| `details` | object | N | {later} |"),
        )
    });
    let problems = check(&page, &facts());
    assert!(
        problems.iter().any(|p| p.contains(&format!(
            "`details` is since {later}, later than the next release"
        ))),
        "{problems:?}"
    );
    assert!(
        minor >= 60,
        "the next release is 0.60.0 or later: {major}.{minor}.{patch}"
    );
}
