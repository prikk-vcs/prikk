//! RFC 154 §6, 0.70.0 Part 1, through the compiled binary: `bundle export --with-ref-log`, what `bundle verify`, `bundle preview` and a **plain**
//! `bundle import` say about a bundle that carries the sender's signed ref-log records, and that the plain import moves nothing.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;

fn stdout_of(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr_of(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// A sender repository whose `heads/main` holds two states.
fn sender(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    for (index, content) in ["one\n", "two\n"].into_iter().enumerate() {
        std::fs::write(repo.join("f.txt"), content).unwrap();
        support::ok(&support::commit(&repo, "heads/main", "c"), "commit");
        support::ok(
            &support::seal(&repo, "heads/main"),
            &format!("seal {index}"),
        );
    }
    repo
}

fn export(repo: &std::path::Path, out: &std::path::Path, flag: bool) -> std::process::Output {
    let mut args = vec![
        "bundle",
        "export",
        "--ref",
        "heads/main",
        "--output",
        out.to_str().unwrap(),
    ];
    if flag {
        args.push("--with-ref-log");
    }
    support::prikk(repo).args(args).output().unwrap()
}

#[test]
fn export_verify_preview_and_a_plain_import_say_how_many_records_the_bundle_carries() {
    // Perturbation: print nothing about the records (every assertion on "ref-log records" turns red).
    let source = sender("r154p1-cli-sender");
    let dir = support::unique_repo("r154p1-cli-files");
    let with = dir.join("with.bundle");
    let plain = dir.join("plain.bundle");

    let exported = export(&source, &with, true);
    support::ok(&exported, "export --with-ref-log");
    assert!(
        stdout_of(&exported).contains("ref-log records: 2 carried"),
        "{}",
        stdout_of(&exported)
    );
    let unflagged = export(&source, &plain, false);
    support::ok(&unflagged, "export");
    assert!(
        !stdout_of(&unflagged).contains("ref-log"),
        "an export without the flag prints what it always printed: {}",
        stdout_of(&unflagged)
    );

    // verify: text and JSON, with no repository.
    let verify = |path: &std::path::Path, json: bool| {
        let mut command = std::process::Command::new(support::prikk_bin_path());
        command.args(["bundle", "verify", "--input", path.to_str().unwrap()]);
        if json {
            command.args(["--format", "json"]);
        }
        command.output().unwrap()
    };
    let text = verify(&with, false);
    support::ok(&text, "verify records");
    assert!(stdout_of(&text).contains("ref-log records: 2 carried"));
    assert!(stdout_of(&text).contains("prikk 0.69.0 and older refuse it outright"));
    let none = verify(&plain, false);
    assert!(stdout_of(&none).contains("ref-log records: none carried"));
    let json = stdout_of(&verify(&with, true));
    assert!(json.contains("\"ref_log_record_count\": 2"), "{json}");
    assert!(
        json.contains("\"scope\": \"single-ref-with-ref-log\""),
        "{json}"
    );
    let json_plain = stdout_of(&verify(&plain, true));
    assert!(
        json_plain.contains("\"ref_log_record_count\": 0"),
        "{json_plain}"
    );
    assert!(
        json_plain.contains("\"scope\": \"single-ref\""),
        "{json_plain}"
    );

    // preview and a plain import against a fresh repository.
    let target = support::unique_repo("r154p1-cli-target");
    support::init(&target);
    let preview = support::prikk(&target)
        .args(["bundle", "preview", "--input", with.to_str().unwrap()])
        .output()
        .unwrap();
    support::ok(&preview, "preview");
    assert!(stdout_of(&preview).contains("ref-log records: 2 carried"));
    let preview_json = support::prikk(&target)
        .args([
            "bundle",
            "preview",
            "--input",
            with.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    let preview_json = stdout_of(&preview_json);
    assert!(
        preview_json.contains("\"ref_log_record_count\": 2"),
        "{preview_json}"
    );
    assert!(
        preview_json.contains("\"scope\": \"single-ref-with-ref-log\""),
        "{preview_json}"
    );

    let imported = support::prikk(&target)
        .args(["bundle", "import", "--input", with.to_str().unwrap()])
        .output()
        .unwrap();
    support::ok(&imported, "plain import");
    let said = stdout_of(&imported);
    assert!(said.contains("received remotes/heads/main"), "{said}");
    assert!(said.contains("ref-log records: 2 carried"), "{said}");
    assert!(said.contains("none stored"), "{said}");
    // Nothing local moved: the branch list holds the received pointer and no `heads/main` of its own.
    let list = support::prikk(&target)
        .args(["branch", "list", "--all"])
        .output()
        .unwrap();
    let listed = stdout_of(&list);
    assert!(listed.contains("remotes/heads/main"), "{listed}");
    assert!(
        !listed.lines().any(|line| line.starts_with("heads/main ")),
        "{listed}"
    );

    let import_json = support::prikk(&target)
        .args([
            "bundle",
            "import",
            "--input",
            with.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(stdout_of(&import_json).contains("\"ref_log_record_count\": 2"));
}

#[test]
fn the_flag_given_twice_is_refused_and_nothing_is_written() {
    // Perturbation: drop the duplicate-flag check (`mark_seen`).
    let source = sender("r154p1-cli-refusals");
    let dir = support::unique_repo("r154p1-cli-refusals-files");
    let out = dir.join("x.bundle");
    let twice = support::prikk(&source)
        .args([
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            out.to_str().unwrap(),
            "--with-ref-log",
            "--with-ref-log",
        ])
        .output()
        .unwrap();
    assert!(!twice.status.success());
    assert!(
        stderr_of(&twice).contains("--with-ref-log"),
        "{}",
        stderr_of(&twice)
    );
    assert!(!out.exists());
}
