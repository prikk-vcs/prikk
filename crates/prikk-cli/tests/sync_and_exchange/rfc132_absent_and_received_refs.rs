//! RFC 132 refusal sweep (`rfcs/handoffs/132-error-taxonomy-structure/absent-and-received-ref-refusals-handoff-v1.md`,
//! Addendum 2), through the compiled binary.
//!
//! Fixture `src`: a set-up repository with two sealed blocks on `heads/main` (the tip is not a checkpoint),
//! which imported its own bundle, so it holds both `heads/main` and `remotes/heads/main`. Fixture `dst`: a
//! fresh `init` that imported `src`'s bundle, so it holds `remotes/heads/main` and no `heads/main`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

const ABSENT: &str = "precondition not met: ref heads/nope does not exist in this repository";
/// In `src`, which holds `heads/main`: the readers, and the merge into it (0.67.0 Series 3 A4).
const RECEIVED: &str = "precondition not met: remotes/heads/main is a received ref, and this command does \
     not accept received refs; received refs are read by `prikk log`, `prikk tree`, `prikk cat`, `prikk diff`, \
     `prikk extract`, `prikk merge-evidence`, `prikk merge-plan` and `prikk bundle preview`, and taken into heads/main \
     by `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` (it finds the baseline itself: the newest block that \
     both heads/main and remotes/heads/main reach)";

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn ok(repo: &Path, args: &[&str]) -> String {
    let output = run(repo, args);
    support::ok(&output, &args.join(" "));
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn tip_block(repo: &Path, reference: &str) -> String {
    ok(repo, &["log", "--ref", reference, "--limit", "1"])
        .lines()
        .find_map(|line| line.strip_prefix("block "))
        .expect("log names a block")
        .trim()
        .to_string()
}

struct Fixture {
    src: PathBuf,
    dst: PathBuf,
    bundle: PathBuf,
    base: String,
}

fn fixture(tag: &str) -> Fixture {
    let src = support::unique_repo(&format!("{tag}-src"));
    ok(&src, &["setup", "."]);
    std::fs::write(src.join("a.txt"), "a\n").unwrap();
    ok(&src, &["commit", "-m", "a"]);
    ok(&src, &["seal", "--allow-no-audit"]);
    let base = tip_block(&src, "heads/main");
    std::fs::write(src.join("b.txt"), "b\n").unwrap();
    ok(&src, &["commit", "-m", "b"]);
    ok(&src, &["seal", "--allow-no-audit"]);
    let bundle = src.join("main.bundle");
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
    ok(
        &src,
        &["bundle", "import", "--input", bundle.to_str().unwrap()],
    );
    let dst = support::unique_repo(&format!("{tag}-dst"));
    ok(&dst, &["init"]);
    ok(
        &dst,
        &["bundle", "import", "--input", bundle.to_str().unwrap()],
    );
    Fixture {
        src,
        dst,
        bundle,
        base,
    }
}

fn assert_refusal(repo: &Path, args: &[&str], expected: &str) {
    let output = run(repo, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}: {}", text(&output));
    assert!(
        text(&output).contains(expected),
        "{args:?} must say {expected:?}, said: {}",
        text(&output)
    );
}

/// Control 1: every consumer × {absent, received}: class prefix, exit code and wording from the one resolver.
#[test]
fn control1_every_consumer_refuses_an_absent_ref_and_where_ruled_a_received_ref() {
    let f = fixture("refusals-c1");
    let out = f.src.join("out.bundle");
    let out = out.to_str().unwrap();
    let base = f.base.as_str();
    let absent: Vec<Vec<&str>> = vec![
        vec!["log", "--ref", "heads/nope"],
        vec!["log", "--ref", "heads/nope", "--format", "json"],
        vec!["worktree-status", "--ref", "heads/nope"],
        vec!["worktree-status", "--ref", "heads/nope", "--format", "json"],
        vec!["checkout", "--plan-only", "--ref", "heads/nope"],
        vec!["checkout", "--snapshot-plan", "--ref", "heads/nope"],
        vec!["checkout", "--snapshot-materialize", "--ref", "heads/nope"],
        vec!["checkout", "--patch-plan", "--ref", "heads/nope"],
        vec!["checkout", "--patch-materialize", "--ref", "heads/nope"],
        vec!["checkout", "--patch-delete-plan", "--ref", "heads/nope"],
        vec!["inverse-plan", "--ref", "heads/nope"],
        vec!["rollback-preview", "--ref", "heads/nope"],
        vec![
            "rollback-draft",
            "--append-inverse",
            "--ref",
            "heads/nope",
            "-m",
            "x",
        ],
        vec!["rollback-draft-verify", "--ref", "heads/nope"],
        vec![
            "merge-evidence",
            "--baseline-block",
            base,
            "--left-ref",
            "heads/nope",
            "--right-ref",
            "heads/main",
        ],
        vec![
            "merge-plan",
            "--baseline-block",
            base,
            "--left-ref",
            "heads/main",
            "--right-ref",
            "heads/nope",
        ],
        vec![
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            base,
            "--into",
            "heads/nope",
            "--from",
            "heads/main",
        ],
        vec![
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            base,
            "--into",
            "heads/main",
            "--from",
            "heads/nope",
        ],
        vec!["bundle", "export", "--ref", "heads/nope", "--output", out],
        vec!["branch", "create", "heads/x", "--from", "heads/nope"],
        vec!["tag", "create", "tags/x", "--target", "heads/nope"],
        vec!["branch", "close", "heads/nope"],
    ];
    for args in &absent {
        assert_refusal(&f.src, args, ABSENT);
    }
    let received: Vec<Vec<&str>> = vec![
        vec!["checkout", "--plan-only", "--ref", "remotes/heads/main"],
        vec!["checkout", "--snapshot-plan", "--ref", "remotes/heads/main"],
        vec![
            "checkout",
            "--snapshot-materialize",
            "--ref",
            "remotes/heads/main",
        ],
        vec!["checkout", "--patch-plan", "--ref", "remotes/heads/main"],
        vec![
            "checkout",
            "--patch-materialize",
            "--ref",
            "remotes/heads/main",
        ],
        vec![
            "checkout",
            "--patch-delete-plan",
            "--ref",
            "remotes/heads/main",
        ],
        vec!["inverse-plan", "--ref", "remotes/heads/main"],
        vec!["rollback-preview", "--ref", "remotes/heads/main"],
        vec![
            "bundle",
            "export",
            "--ref",
            "remotes/heads/main",
            "--output",
            out,
        ],
        vec![
            "branch",
            "create",
            "heads/y",
            "--from",
            "remotes/heads/main",
        ],
        vec!["tag", "create", "tags/y", "--target", "remotes/heads/main"],
    ];
    for args in &received {
        assert_refusal(&f.src, args, RECEIVED);
    }
    // Received names left to name validation keep their true `invalid name` refusal (ruling 3).
    for args in [
        vec!["worktree-status", "--ref", "remotes/heads/main"],
        vec![
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            base,
            "--into",
            "remotes/heads/main",
            "--from",
            "heads/main",
        ],
        vec!["branch", "close", "remotes/heads/main"],
    ] {
        assert_refusal(
            &f.src,
            &args,
            "invalid name: ref namespace is reserved: remotes/heads/main",
        );
    }
}

/// Control 2: the commands a refusal names are run from the refusing state, and succeed. The named set is
/// read from the refusal itself, so a sentence naming a command that does not read a received ref fails here.
#[test]
fn control2_every_command_a_refusal_names_runs() {
    let f = fixture("refusals-c2");
    // An absent local name whose `remotes/` twin exists says so, with the same factual list.
    let refused = run(&f.dst, &["checkout", "--patch-plan", "--ref", "heads/main"]);
    let message = text(&refused);
    assert!(
        message.contains("ref heads/main does not exist in this repository; remotes/heads/main exists: received refs are read by"),
        "{message}"
    );
    let named: Vec<String> = message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    // 0.67.0 Series 3 A4 (F-2d-1): `dst` has no `heads/main`, so `merge --from` (which needs a branch to merge into, and
    // refuses with this same sentence) is not named; the `--adopt` imports are.
    assert_eq!(
        named,
        [
            "prikk log",
            "prikk tree",
            "prikk cat",
            "prikk diff",
            "prikk extract",
            "prikk merge-evidence",
            "prikk merge-plan",
            "prikk bundle preview",
            "prikk received adopt remotes/heads/main",
            "prikk bundle import --input <the bundle that carried it> --adopt",
            "prikk archive import <the archive that carried it> --adopt",
        ],
        "{message}"
    );
    // `received adopt` is said to need no file, which is not to be read as *writes no files*: the adoption writes the worktree.
    assert!(
        message.contains("makes it a local branch without the bundle or archive file"),
        "{message}"
    );
    let tip = tip_block(&f.dst, "remotes/heads/main");
    ok(&f.dst, &["log", "--ref", "remotes/heads/main"]);
    ok(&f.dst, &["tree", "--ref", "remotes/heads/main"]);
    ok(
        &f.dst,
        &["cat", "--path", "a.txt", "--ref", "remotes/heads/main"],
    );
    ok(
        &f.dst,
        &[
            "diff",
            "--from",
            "remotes/heads/main",
            "--to",
            "remotes/heads/main",
        ],
    );
    // Beside the repository, not in its worktree, which the `--adopt` import below writes.
    let extracted = f.dst.with_file_name(format!(
        "{}-extracted",
        f.dst.file_name().unwrap().to_string_lossy()
    ));
    ok(
        &f.dst,
        &[
            "extract",
            "--ref",
            "remotes/heads/main",
            extracted.to_str().unwrap(),
        ],
    );
    ok(
        &f.dst,
        &[
            "merge-evidence",
            "--baseline-block",
            &tip,
            "--left-block",
            &tip,
            "--right-ref",
            "remotes/heads/main",
        ],
    );
    ok(
        &f.dst,
        &[
            "merge-plan",
            "--baseline-block",
            &tip,
            "--left-block",
            &tip,
            "--right-ref",
            "remotes/heads/main",
        ],
    );
    ok(
        &f.dst,
        &[
            "bundle",
            "preview",
            "--input",
            f.bundle.to_str().unwrap(),
            "--ref",
            "remotes/heads/main",
        ],
    );
    // The `--adopt` import, followed to the end: it needs a maintainer key adopted here (its refusal names
    // `trust maintainer add`), then lands `heads/main` as a local branch, and `verify` passes.
    let adopt = [
        "bundle",
        "import",
        "--input",
        f.bundle.to_str().unwrap(),
        "--adopt",
    ];
    // The adopting import signs with this repository's own maintainer key: the harness's fixed one (each run here has its own
    // config home, so `src`'s `setup` key is not found from `dst`).
    let adopting = || {
        support::prikk(&f.dst)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(adopt)
            .output()
            .unwrap()
    };
    let refused = adopting();
    assert!(
        text(&refused)
            .contains("run `prikk trust maintainer add --key-id <id> --public-key <hex>`"),
        "{}",
        text(&refused)
    );
    let key = support::json::parse(&ok(
        &f.src,
        &["trust", "maintainer", "list", "--format", "json"],
    ));
    let key = &key.get("keys").as_array()[0];
    ok(
        &f.dst,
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
    support::trust_maintainer(&f.dst);
    let adopted = adopting();
    support::ok(&adopted, "bundle import --adopt");
    assert!(
        String::from_utf8_lossy(&adopted.stdout).contains("heads/main: adopted as a local branch"),
        "the --adopt import must land heads/main: {}",
        text(&adopted)
    );
    ok(&f.dst, &["log", "--ref", "heads/main"]);
    ok(&f.dst, &["verify"]);
    // 0.70.0 (RFC 154 E1): the adoption removed the received pointer, whose state the branch now holds; a plain import of the same
    // bundle brings it back, which is what the refusal below is about.
    assert!(
        String::from_utf8_lossy(&adopted.stdout)
            .contains("removed the received pointer remotes/heads/main"),
        "{}",
        text(&adopted)
    );
    assert_ne!(
        run(&f.dst, &["log", "--ref", "remotes/heads/main"])
            .status
            .code(),
        Some(0),
        "the pointer is gone"
    );
    ok(
        &f.dst,
        &["bundle", "import", "--input", f.bundle.to_str().unwrap()],
    );
    // With `heads/main` here, the refusal names the merge into it instead.
    assert_refusal(
        &f.dst,
        &["checkout", "--plan-only", "--ref", "remotes/heads/main"],
        "and taken into heads/main by `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` (it finds the baseline itself: the newest block",
    );
    // `merge --from`: into a local branch at the base, taking the received history.
    ok(&f.src, &["tag", "create", "tags/base", "--target", &f.base]);
    ok(
        &f.src,
        &["branch", "create", "heads/topic", "--from", "tags/base"],
    );
    ok(
        &f.src,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &f.base,
            "--into",
            "heads/topic",
            "--from",
            "remotes/heads/main",
        ],
    );
    // `branch switch` keeps its own route sentence, and that route runs.
    let switch = run(&f.src, &["branch", "switch", "heads/nope"]);
    assert!(
        text(&switch).contains("run `prikk branch create heads/nope` first"),
        "{}",
        text(&switch)
    );
    ok(
        &f.src,
        &["branch", "create", "heads/nope", "--from", "heads/main"],
    );
    ok(&f.src, &["branch", "switch", "heads/nope"]);
}

/// Control 3: `checkout --snapshot-plan` decides absent and received before "not a checkpoint"; a local
/// non-checkpoint target still gets the checkpoint message.
#[test]
fn control3_snapshot_checkout_decides_existence_before_kind() {
    let f = fixture("refusals-c3");
    assert_refusal(
        &f.src,
        &["checkout", "--snapshot-plan", "--ref", "heads/nope"],
        ABSENT,
    );
    assert_refusal(
        &f.src,
        &["checkout", "--snapshot-plan", "--ref", "remotes/heads/main"],
        RECEIVED,
    );
    assert_refusal(
        &f.src,
        &["checkout", "--snapshot-plan", "--ref", "heads/main"],
        "precondition not met: checkout target for heads/main is not a checkpoint",
    );
}

/// Control 4: an explicit absent ref refuses in `log` and `worktree-status`; a fresh repository with no
/// `--ref` keeps today's answers byte for byte.
#[test]
fn control4_an_explicit_absent_ref_refuses_and_the_implicit_fresh_branch_does_not() {
    let f = fixture("refusals-c4");
    for args in [
        vec!["log", "--ref", "heads/nope"],
        vec!["log", "--ref", "heads/nope", "--format", "json"],
        vec!["worktree-status", "--ref", "heads/nope"],
        vec!["worktree-status", "--ref", "heads/nope", "--format", "json"],
    ] {
        assert_refusal(&f.src, &args, ABSENT);
    }
    let fresh = support::unique_repo("refusals-c4-fresh");
    ok(&fresh, &["init"]);
    let prikk_dir = fresh.join(".prikk");
    // Addendum 4: the printed repository path is compared by identity; everything else byte for byte.
    let (log, printed) = support::split_line_path(&ok(&fresh, &["log"]), "history repository: ");
    support::assert_same_path(&printed, &prikk_dir);
    assert_eq!(
        log,
        "history repository: <PATH>\nref: heads/main\ncurrent branch: heads/main\nhistory: <empty>\n"
    );
    let report = support::json::parse(&ok(&fresh, &["log", "--format", "json"]));
    let support::json::Value::Object(fields) = &report else {
        panic!("log --format json is an object: {report:?}");
    };
    assert_eq!(
        fields.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "blocks",
            "current_branch",
            // 0.73.0: where the ref stands, `null` for a branch with no block.
            "position",
            "ref",
            "repository",
            "schema_version",
            // 0.60.0 J-2c: always written.
            "truncated"
        ]
    );
    assert_eq!(report.get("schema_version").as_str(), "log-report-v2");
    assert!(report.get("position").is_null());
    assert_eq!(report.get("ref").as_str(), "heads/main");
    assert_eq!(report.get("current_branch").as_str(), "heads/main");
    assert!(report.get("blocks").as_array().is_empty());
    support::assert_same_path(report.get("repository").as_str(), &prikk_dir);
    let (status, printed) = support::split_line_path(
        &ok(&fresh, &["worktree-status"]),
        "worktree-status repository: ",
    );
    support::assert_same_path(&printed, &prikk_dir);
    assert!(
        status.starts_with("worktree-status repository: <PATH>\nref: heads/main\n")
            && status.contains("worktree: clean against baseline\n"),
        "{status}"
    );
    let json = ok(&fresh, &["worktree-status", "--format", "json"]);
    assert!(
        json.contains("\"clean\": true") && json.contains("\"changes\": []"),
        "{json}"
    );
}

/// Control 5: a path with no repository is `no prikk repository at <path>`, in every command tried; a real
/// I/O failure inside an existing repository stays `Io`.
#[test]
fn control5_a_path_with_no_repository_is_a_precondition() {
    // Addendum 4: the message is compared up to the path, and the path by identity.
    const NO_REPOSITORY: &str = "error: precondition not met: no prikk repository at ";
    let empty = support::unique_repo("refusals-c5-empty");
    for args in [
        vec!["verify"],
        vec!["format", "upgrade"],
        vec!["status"],
        vec!["log"],
        vec!["doctor"],
        vec!["worktree-status"],
    ] {
        let output = run(&empty, &args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {}", text(&output));
        let (_, printed) = support::split_line_path(&text(&output), NO_REPOSITORY);
        support::assert_same_path(&printed, &empty);
    }
    let parent = support::unique_repo("refusals-c5-parent");
    let missing = parent.join("missing");
    let output = run(&parent, &["verify", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    let (_, printed) = support::split_line_path(&text(&output), NO_REPOSITORY);
    support::assert_same_path(&printed, &missing);
}

/// Control 5, the other half (Unix: the fixture needs a permission bit): an I/O failure inside a real
/// repository is still `Io`, not "no repository".
#[cfg(unix)]
#[test]
fn control5_an_io_failure_inside_a_repository_stays_io() {
    use std::os::unix::fs::PermissionsExt;

    let repo = support::unique_repo("refusals-c5-io");
    ok(&repo, &["init"]);
    let prikk = repo.join(".prikk");
    std::fs::set_permissions(&prikk, std::fs::Permissions::from_mode(0o000)).unwrap();
    let output = run(&repo, &["verify"]);
    std::fs::set_permissions(&prikk, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(
        text(&output).contains("error: i/o error:"),
        "{}",
        text(&output)
    );
    assert!(
        !text(&output).contains("no prikk repository"),
        "{}",
        text(&output)
    );
}

/// Control 6: the five received-ref consumers that worked keep working, and the non-consumers keep
/// answering an absent ref as a state.
#[test]
fn control6_received_readers_and_non_consumers_are_unchanged() {
    let f = fixture("refusals-c6");
    ok(&f.src, &["log", "--ref", "remotes/heads/main"]);
    ok(
        &f.src,
        &[
            "merge-evidence",
            "--baseline-block",
            &f.base,
            "--left-ref",
            "heads/main",
            "--right-ref",
            "remotes/heads/main",
        ],
    );
    ok(
        &f.src,
        &[
            "merge-plan",
            "--baseline-block",
            &f.base,
            "--left-ref",
            "remotes/heads/main",
            "--right-ref",
            "heads/main",
        ],
    );
    ok(
        &f.src,
        &[
            "bundle",
            "preview",
            "--input",
            f.bundle.to_str().unwrap(),
            "--ref",
            "remotes/heads/main",
        ],
    );
    ok(&f.src, &["tag", "create", "tags/base", "--target", &f.base]);
    ok(
        &f.src,
        &["branch", "create", "heads/topic", "--from", "tags/base"],
    );
    ok(
        &f.src,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &f.base,
            "--into",
            "heads/topic",
            "--from",
            "remotes/heads/main",
        ],
    );

    let have = f.src.join("have.bin");
    let written = ok(
        &f.src,
        &[
            "sync",
            "have",
            "heads/nope",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    assert!(
        written.contains("have-list for heads/nope") && have.exists(),
        "{written}"
    );
    let preview = ok(
        &f.src,
        &[
            "bundle",
            "preview",
            "--input",
            f.bundle.to_str().unwrap(),
            "--ref",
            "heads/nope",
        ],
    );
    assert!(
        preview.contains("connectivity: no-local-history"),
        "{preview}"
    );
}

/// Addendum 3: `checkout --plan-only` on the implicit current branch of a fresh repository keeps its
/// pre-sweep answer byte for byte, exit 0 (the expected text was captured from the `63d0dcee` binary), while
/// an explicit absent `--ref` refuses and every other implicit mode gets the rule-1 wording.
#[test]
fn addendum3_implicit_plan_only_keeps_its_answer_in_a_fresh_repository() {
    let fresh = support::unique_repo("refusals-a3-fresh");
    ok(&fresh, &["init"]);
    // Addendum 4: byte for byte except the printed repository path, which is compared by identity.
    let (plan, printed) = support::split_line_path(
        &ok(&fresh, &["checkout", "--plan-only"]),
        "checkout plan repository: ",
    );
    support::assert_same_path(&printed, &fresh.join(".prikk"));
    assert_eq!(
        plan,
        "checkout plan repository: <PATH>\nref: heads/main\nref-state: <not published>\ntarget block: <none>\nblock kind: <none>\nparents: 0\npatches: 0\nsnapshot blob: <none>\nmaterialization: unpublished-ref\nnote: `prikk seal` publishes a ref before checkout can target a block\n"
    );
    assert_refusal(
        &fresh,
        &["checkout", "--plan-only", "--ref", "heads/nope"],
        ABSENT,
    );
    for mode in [
        "--snapshot-plan",
        "--snapshot-materialize",
        "--patch-plan",
        "--patch-materialize",
        "--patch-delete-plan",
        "--patch-materialize-delete",
    ] {
        assert_refusal(
            &fresh,
            &["checkout", mode],
            "precondition not met: ref heads/main does not exist in this repository",
        );
    }
}

/// 0.56.0 step 0: `log --ref <block id>` used to exit 0 with an empty history (`"blocks": []`) instead of a refusal: the hex string was read as a literal, never-found ref name.
/// Routed through `resolve_point`, a block id that resolves is a point of the history: **since 0.73.0 `log` lists the history behind it** (its first block is the id), never an
/// empty success. `log --positions` of it is refused: a block is not a ref and has no positions.
#[test]
fn step0_log_ref_block_id_lists_its_history_and_positions_refuse() {
    let f = fixture("refusals-step0-block-id-src");
    let block_id = f.base.as_str();

    let output = run(&f.src, &["log", "--ref", block_id, "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("\"blocks\": []"),
        "must never silently answer an empty success: {stdout}"
    );
    let report = support::json::parse(&stdout);
    assert_eq!(report.get("ref").as_str(), block_id);
    assert!(report.get("position").is_null(), "a block is no ref");
    assert_eq!(
        report.get("blocks").as_array()[0].get("block_id").as_str(),
        block_id
    );

    let refused = run(&f.src, &["log", "--positions", "--ref", block_id]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused).contains("is a block id, and a block is not a ref"));
}

/// 0.56.0 step 0: an unknown 64-hex id (syntactically a block id, but naming nothing this
/// repository holds) refuses by the point resolver's own "not in this repository" wording, not
/// an empty success either.
#[test]
fn step0_log_ref_unknown_block_id_refuses_by_name() {
    let f = fixture("refusals-step0-unknown-block-id");
    let unknown = "0".repeat(63) + "1";
    assert_refusal(
        &f.src,
        &["log", "--ref", &unknown, "--format", "json"],
        &format!("precondition not met: block {unknown} is not in this repository"),
    );
}

/// 0.56.0 step 0: an existing ref is completely unaffected by routing resolution through
/// `resolve_point` instead of `require_existing_ref` — same output, same exit code.
#[test]
fn step0_log_ref_existing_ref_still_works() {
    let f = fixture("refusals-step0-existing-ref-unaffected");
    let out = ok(&f.src, &["log", "--ref", "heads/main", "--format", "json"]);
    assert!(out.contains(f.base.as_str()), "{out}");
}
