//! 0.61.0 Series 1 part 4: the temporary files of an atomic replace -- `verify` counts only a gone writer's, `doctor --remove-stale-temps` removes them and saves
//! nothing, `key status` lists a key's, and no live writer's is ever touched.
//!
//! * **`verify`:** a temporary made on this machine by a pid that is not running is a `warning:` line (and `temp_files.stale`, `warning_counts.stale_temp_files`, a
//!   `stale-temps` way out whose repair is `doctor --remove-stale-temps`, planned first); **a live writer's temporary is never counted**; an old-style name, another
//!   machine's and another pid namespace's are listed as *cannot judge* (`temp_files.unjudgeable`, with the reason), and their way out is manual.
//! * **`doctor --remove-stale-temps`:** `--plan-only` first; it removes the gone writer's temporaries only, **saves nothing** (the recovery log is unchanged and the
//!   destination's bytes are untouched), and removes the unjudgeable ones only with `--force`; it is run alone.
//! * **The key directory:** no prikk command deletes key material, and `key status` lists a key temporary as the user's to remove.
//! * **The race:** a removal beside a live writer of the same destination never removes its temporary (sampled, with `verify`, a writer of the replay-verified record,
//!   running beside it).
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-1/red-control-part4-*.log`): the judgement removed (every temporary counts and is removed, a live one included);
//! the token ignored; `--force` ignored.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

use crate::support;
use crate::support::json::{Value, parse};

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

/// A pid that is not running: a child that has exited and been waited for.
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

fn temp(repo: &Path, relative_dir: &str, stem: &str, pid: u32, token: Option<&str>) -> PathBuf {
    let name = match token {
        Some(token) => format!("{stem}.tmp.{pid}.{token}.{RANDOM}"),
        None => format!("{stem}.tmp.{pid}.{RANDOM}"),
    };
    let dir = repo.join(".prikk").join(relative_dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"a copy written beside its destination\n").unwrap();
    path
}

fn verify_json(repo: &Path) -> Value {
    let output = run(repo, &["verify", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    parse(&out(&output))
}

fn paths(list: &Value) -> Vec<String> {
    list.as_array()
        .iter()
        .map(|item| item.get("path").as_str().to_string())
        .collect()
}

#[test]
fn verify_counts_a_gone_writers_temporary_and_never_a_live_ones() {
    let repo = repo("s1p4-verify");
    let token = token();
    let gone = gone_pid();
    let mut live = live_child();
    let stale = temp(&repo, "cache", "commit-index.v1", gone, Some(&token));
    let alive = temp(
        &repo,
        "cache",
        "replay-verified-blocks.v1",
        live.id(),
        Some(&token),
    );
    let old = temp(&repo, "cache", "lifecycle-state.v1", gone, None);
    let elsewhere = temp(&repo, "", "FORMAT", gone, Some("ffffffffffffffff"));
    let doc = verify_json(&repo);
    let found = doc.get("temp_files");
    let stale_paths = paths(found.get("stale"));
    assert_eq!(stale_paths.len(), 1, "{stale_paths:?}");
    assert!(stale_paths[0].starts_with(".prikk/cache/commit-index.v1.tmp."));
    let unjudged = found.get("unjudgeable").as_array();
    let reasons: Vec<(String, String)> = unjudged
        .iter()
        .map(|f| {
            (
                f.get("path").as_str().to_string(),
                f.get("reason").as_str().to_string(),
            )
        })
        .collect();
    assert_eq!(reasons.len(), 2, "{reasons:?}");
    assert!(reasons.iter().any(
        |(p, r)| p.starts_with(".prikk/cache/lifecycle-state.v1.tmp.") && r == "old-style-name"
    ));
    assert!(
        reasons
            .iter()
            .any(|(p, r)| p.starts_with(".prikk/FORMAT.tmp.") && r == "other-machine-or-namespace")
    );
    assert!(
        !found
            .get("stale")
            .as_array()
            .iter()
            .chain(unjudged)
            .any(|f| f.get("pid").clone() == Value::Number(live.id().to_string())),
        "a live writer's temporary is in neither list"
    );
    // The counts, the text, and the way out.
    let counts = doc.get("warning_counts");
    assert_eq!(counts.get("stale_temp_files"), &Value::Number("1".into()));
    assert_eq!(
        counts.get("unjudgeable_temp_files"),
        &Value::Number("2".into())
    );
    assert_eq!(counts.get("object_temp_files"), &Value::Number("0".into()));
    let ways = doc.get("ways_out").as_array();
    let kind = |id: &str| {
        ways.iter()
            .find(|w| w.get("kind").as_str() == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let repair = kind("stale-temps").get("repair");
    assert_eq!(repair.get("action").as_str(), "command");
    assert_eq!(
        repair
            .get("argv")
            .as_array()
            .iter()
            .map(|a| a.as_str())
            .collect::<Vec<_>>(),
        ["doctor", "--remove-stale-temps"]
    );
    assert!(repair.get("plan_first").as_bool(), "planned first");
    assert_eq!(
        kind("unjudgeable-temps")
            .get("repair")
            .get("action")
            .as_str(),
        "manual"
    );
    let text = out(&run(&repo, &["verify"]));
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with("warning: stale temporary file"))
            .count(),
        1,
        "{text}"
    );
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with("warning: temporary file"))
            .count(),
        2,
        "{text}"
    );
    assert!(
        !text.contains("object temp warnings"),
        "the retired counter is gone"
    );
    assert!(
        !text.contains(&alive.file_name().unwrap().to_string_lossy().to_string()),
        "a live writer's temporary raises no warning"
    );
    let _ = (stale, old, elsewhere);
    live.kill().unwrap();
    live.wait().unwrap();
}

/// A repository with no temporary reads what it read: no warning line and the counts at zero.
#[test]
fn a_repository_with_no_temporary_prints_nothing_about_them() {
    let repo = repo("s1p4-clean");
    let text = out(&run(&repo, &["verify"]));
    assert!(!text.contains("temporary file"), "{text}");
    assert!(!text.contains("object temp warnings"), "{text}");
    let doc = verify_json(&repo);
    assert!(doc.get("temp_files").get("stale").as_array().is_empty());
    assert!(
        doc.get("temp_files")
            .get("unjudgeable")
            .as_array()
            .is_empty()
    );
}

#[test]
fn doctor_removes_a_gone_writers_temporaries_saves_nothing_and_keeps_the_rest() {
    let repo = repo("s1p4-doctor");
    let token = token();
    let gone = gone_pid();
    let mut live = live_child();
    let stale = temp(&repo, "cache", "commit-index.v1", gone, Some(&token));
    let alive = temp(
        &repo,
        "cache",
        "lifecycle-state.v1",
        live.id(),
        Some(&token),
    );
    let old = temp(&repo, "", "FORMAT", gone, None);
    let destination = std::fs::read(repo.join(".prikk/FORMAT")).unwrap();
    let recovery_before: Vec<_> = std::fs::read_dir(repo.join(".prikk/recovery"))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();

    // The plan: names what it would do, writes nothing.
    let plan = run(&repo, &["doctor", "--remove-stale-temps", "--plan-only"]);
    assert_eq!(plan.status.code(), Some(0), "{}", out(&plan));
    let plan_text = out(&plan);
    assert!(plan_text.contains("would be removed"), "{plan_text}");
    assert!(
        plan_text.contains("plan only -- nothing written"),
        "{plan_text}"
    );
    assert!(stale.exists() && alive.exists() && old.exists());

    // The run: the gone writer's temporary only.
    let real = run(&repo, &["doctor", "--remove-stale-temps"]);
    assert_eq!(real.status.code(), Some(0), "{}", out(&real));
    assert!(!stale.exists(), "a gone writer's temporary is removed");
    assert!(alive.exists(), "a live writer's temporary is never removed");
    assert!(
        old.exists(),
        "one that cannot be judged stays without --force"
    );
    let text = out(&real);
    assert!(text.contains("could not be judged and were kept"), "{text}");
    // It saved nothing: the recovery log is as it was, and the destination's bytes are untouched.
    let recovery_after: Vec<_> = std::fs::read_dir(repo.join(".prikk/recovery"))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert_eq!(recovery_before, recovery_after, "nothing is saved");
    assert_eq!(
        std::fs::read(repo.join(".prikk/FORMAT")).unwrap(),
        destination
    );

    // `--force` removes the one that cannot be judged, and still never a live writer's.
    let forced = run(&repo, &["doctor", "--remove-stale-temps", "--force"]);
    assert_eq!(forced.status.code(), Some(0), "{}", out(&forced));
    assert!(!old.exists());
    assert!(alive.exists());
    // 0.67.0 Series 3 E: the line says what `--force` did; it said "its writer is gone", which nothing had established.
    let forced_text = out(&forced);
    assert!(
        forced_text.contains("by --force; its writer could not be judged: its name does not say which machine wrote it"),
        "{forced_text}"
    );
    assert!(!forced_text.contains("its writer is gone"), "{forced_text}");
    // Afterwards `verify` has nothing to say about them.
    let doc = verify_json(&repo);
    assert!(doc.get("temp_files").get("stale").as_array().is_empty());
    assert!(
        doc.get("temp_files")
            .get("unjudgeable")
            .as_array()
            .is_empty()
    );
    live.kill().unwrap();
    live.wait().unwrap();
}

#[test]
fn the_flags_are_run_alone_and_force_goes_with_nothing_else() {
    let repo = repo("s1p4-flags");
    for args in [
        vec!["doctor", "--force"],
        vec!["doctor", "--remove-stale-temps", "--rebuild-caches"],
        vec!["doctor", "--remove-stale-temps", "--format", "json"],
        vec!["doctor", "--remove-stale-temps", "--remove-ref-candidates"],
    ] {
        let output = run(&repo, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {}", out(&output));
        assert!(
            out(&output).is_empty(),
            "nothing on stdout for a usage error"
        );
    }
}

#[test]
fn plain_doctor_reports_each_kind_once_with_its_own_way_out() {
    let repo = repo("s1p4-issues");
    let token = token();
    temp(&repo, "cache", "commit-index.v1", gone_pid(), Some(&token));
    temp(&repo, "cache", "lifecycle-state.v1", gone_pid(), None);
    let doc = parse(&out(&run(&repo, &["doctor", "--format", "json"])));
    let issues = doc.get("issues").as_array();
    let by_code = |code: &str| {
        issues
            .iter()
            .find(|i| i.get("code").as_str() == code)
            .unwrap_or_else(|| panic!("{code}"))
    };
    let stale = by_code("PRIKK-DOCTOR-STALE-TEMP-FILES");
    assert_eq!(stale.get("repair").get("action").as_str(), "command");
    assert_eq!(
        by_code("PRIKK-DOCTOR-UNJUDGEABLE-TEMP-FILES")
            .get("repair")
            .get("action")
            .as_str(),
        "manual"
    );
    assert!(
        issues
            .iter()
            .all(|i| i.get("code").as_str() != "PRIKK-DOCTOR-OBJECT-TEMP-DEBRIS")
    );
}

/// **No prikk command deletes key material:** `key status` lists a key temporary with its path and why it is the user's, and `doctor --remove-stale-temps --force`
/// does not touch it.
#[test]
fn key_status_lists_a_key_temporary_and_nothing_removes_it() {
    let home = support::unique_repo("s1p4-keys-home");
    let work = support::unique_repo("s1p4-keys-work");
    let isolated = |args: &[&str]| -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_prikk"));
        command
            .current_dir(&work)
            .env("XDG_CONFIG_HOME", &home)
            .env("HOME", &home)
            .env("APPDATA", &home);
        for var in [
            "PRIKK_AUTHOR_SEED",
            "PRIKK_MAINTAINER_SEED",
            "PRIKK_AUTHOR_SEED_FILE",
            "PRIKK_MAINTAINER_SEED_FILE",
            "PRIKK_AUTHOR_KEY_ID",
            "PRIKK_MAINTAINER_KEY_ID",
        ] {
            command.env_remove(var);
        }
        command.args(args).output().unwrap()
    };
    support::ok(&isolated(&["setup", "."]), "setup");
    let key_dir = home.join("prikk");
    let left = key_dir.join("maintainer.seed.tmp.4242.1234567890");
    std::fs::write(&left, b"half a seed").unwrap();
    let text = out(&isolated(&["key", "status", "--role", "maintainer"]));
    assert!(
        text.lines().any(|l| l.starts_with("temporary file: ")
            && l.contains(&left.display().to_string())
            && l.contains("no prikk command deletes key material")),
        "{text}"
    );
    let doc = parse(&out(&isolated(&["key", "status", "--format", "json"])));
    let roles = doc.get("roles").as_array();
    let maintainer = roles
        .iter()
        .find(|r| r.get("role").as_str() == "maintainer")
        .unwrap();
    assert_eq!(
        maintainer
            .get("temporary_files")
            .as_array()
            .iter()
            .map(|t| t.as_str().to_string())
            .collect::<Vec<_>>(),
        vec![left.display().to_string()]
    );
    let author = roles
        .iter()
        .find(|r| r.get("role").as_str() == "author")
        .unwrap();
    assert!(author.get("temporary_files").as_array().is_empty());
    // Nothing removes it, `--force` included.
    let forced = isolated(&["doctor", "--remove-stale-temps", "--force"]);
    let _ = forced;
    assert!(left.exists(), "no prikk command deletes key material");
}

/// **The race, sampled** (the repair-verb rule: a repair verb is a writer, so race it against the ordinary writers). A live writer holds a temporary of its own while
/// `doctor --remove-stale-temps --force` runs over and over beside `verify` loops, which write the replay-verified record through their own temporaries with no
/// writer lock: the live writer's temporary is never removed, and no `verify` fails for a temporary that vanished under it.
#[test]
fn a_removal_beside_live_writers_never_removes_their_temporary() {
    let repo = repo("s1p4-race");
    let token = token();
    let mut live = live_child();
    let alive = temp(
        &repo,
        "cache",
        "replay-verified-blocks.v1",
        live.id(),
        Some(&token),
    );
    let verifiers: Vec<_> = (0..3)
        .map(|_| {
            let repo = repo.clone();
            std::thread::spawn(move || {
                let mut failures = Vec::new();
                for _ in 0..25 {
                    let output = run(&repo, &["verify"]);
                    if output.status.code() != Some(0) {
                        failures.push(String::from_utf8_lossy(&output.stderr).to_string());
                    }
                }
                failures
            })
        })
        .collect();
    for round in 0..25 {
        let output = run(&repo, &["doctor", "--remove-stale-temps", "--force"]);
        // The active lock may be held by a writer at that moment: the only acceptable refusal.
        assert!(
            output.status.code() == Some(0)
                || String::from_utf8_lossy(&output.stderr).contains("run this command again"),
            "round {round}: {}{}",
            out(&output),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            alive.exists(),
            "round {round}: a live writer's temporary was removed"
        );
    }
    for verifier in verifiers {
        let failures = verifier.join().unwrap();
        assert!(failures.is_empty(), "{failures:?}");
    }
    live.kill().unwrap();
    live.wait().unwrap();
}
