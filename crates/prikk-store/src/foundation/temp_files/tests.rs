//! The temporary-file names and the scan (0.61.0 Series 1 part 4).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::{parse_temp_name, scan_temp_files};
use crate::foundation::layout::RepositoryLayout;
use crate::test_gates::test_support::unique_temp_dir;

const RANDOM: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn a_name_is_taken_apart_in_both_shapes_and_nothing_else_is_a_temporary() {
    let new = parse_temp_name(&format!(
        "commit-index.v1.tmp.4242.00ff00ff00ff00ff.{RANDOM}"
    ))
    .expect("the new shape");
    assert_eq!(new.stem, "commit-index.v1");
    assert_eq!(new.pid, 4242);
    assert_eq!(new.token.as_deref(), Some("00ff00ff00ff00ff"));
    let old = parse_temp_name(&format!("FORMAT.tmp.17.{RANDOM}")).expect("the old shape");
    assert_eq!(
        (old.stem.as_str(), old.pid, old.token),
        ("FORMAT", 17, None)
    );
    for not_a_temp in [
        "FORMAT",
        "commit-index.v1",
        ".tmp.1.0123456789abcdef0123456789abcdef",
        "x.tmp.abc.0123456789abcdef0123456789abcdef",
        "x.tmp..0123456789abcdef0123456789abcdef",
        "x.tmp.1.0123456789abcdef0123456789abcde",
        "x.tmp.1.0123456789ABCDEF0123456789ABCDEF",
        "x.tmp.1.00ff00ff00ff00f.0123456789abcdef0123456789abcdef",
        "x.tmp.1.00ff00ff00ff00ff.0123456789abcdef0123456789abcdef.extra",
        "x.tmp.99999999999.0123456789abcdef0123456789abcdef",
        "a.pobj.tmp.5",
        "refs.tmp",
    ] {
        assert!(parse_temp_name(not_a_temp).is_none(), "{not_a_temp}");
    }
}

/// The scan reads the three directories, judges each writer, and **never lists a live writer's temporary**: this process's own pid is running, with this machine's token.
#[test]
fn the_scan_lists_a_gone_writer_and_an_old_style_name_and_never_a_live_one() {
    let root = unique_temp_dir("temp-files-scan");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let prikk = layout.prikk_dir().to_path_buf();
    std::fs::create_dir_all(prikk.join("cache")).unwrap();
    let token = crate::lock_holder::writer_token().expect("this machine has an identity");
    // A pid that is not running (a child that has exited and been waited for).
    let gone_pid = {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    };
    let own = std::process::id();
    let write = |name: String| std::fs::write(prikk.join(name), b"x").unwrap();
    write(format!(
        "cache/commit-index.v1.tmp.{gone_pid}.{token}.{RANDOM}"
    ));
    write(format!("FORMAT.tmp.{gone_pid}.{token}.{RANDOM}"));
    write(format!("cache/live.tmp.{own}.{token}.{RANDOM}"));
    write(format!("cache/old.tmp.{gone_pid}.{RANDOM}"));
    write(format!(
        "cache/elsewhere.tmp.{gone_pid}.ffffffffffffffff.{RANDOM}"
    ));
    let findings = scan_temp_files(&layout).unwrap();
    let stale: Vec<&str> = findings.stale.iter().map(|f| f.relative.as_str()).collect();
    assert_eq!(
        stale.len(),
        2,
        "a gone writer on this machine, in the two directories: {stale:?}"
    );
    assert!(stale.iter().any(|p| p.starts_with("FORMAT.tmp.")));
    assert!(
        stale
            .iter()
            .any(|p| p.starts_with("cache/commit-index.v1.tmp."))
    );
    let cannot: Vec<(&str, &str)> = findings
        .unjudgeable
        .iter()
        .map(|f| (f.stem.as_str(), f.unjudgeable.unwrap().id()))
        .collect();
    assert_eq!(
        cannot,
        vec![
            ("elsewhere", "other-machine-or-namespace"),
            ("old", "old-style-name")
        ],
        "sorted by name"
    );
    assert!(
        !findings
            .stale
            .iter()
            .chain(&findings.unjudgeable)
            .any(|f| f.stem == "live"),
        "a live writer's temporary is in neither list"
    );
    let _ = std::fs::remove_dir_all(root);
}
