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

/// 0.63.0 Series 3e: the worktree temporary's shape, exactly.
#[test]
fn a_worktree_temporary_is_that_shape_to_the_end_of_the_name() {
    let random = "0123456789abcdef0123456789abcdef";
    for (path, target) in [
        (format!("a.txt.tmp.1.{random}"), "a.txt"),
        (format!("dir/sub/b.tmp.4294967296.{random}"), "dir/sub/b"),
        (
            format!("c.tmp.9.{random}.tmp.10.{random}"),
            "c.tmp.9.0123456789abcdef0123456789abcdef",
        ),
        // 0.71.0 Series 3e: the name a worktree writer gives now carries the writer token (16 lowercase hex digits).
        (format!("a.txt.tmp.1.00ff00ff00ff00ff.{random}"), "a.txt"),
        (format!("dir/b.tmp.77.0123456789abcdef.{random}"), "dir/b"),
    ] {
        assert_eq!(
            super::worktree_temporary_target(&path),
            Some(target),
            "{path}"
        );
    }
    for path in [
        format!("a.tmp.1.{}", &random[..31]),
        format!("a.tmp.1.{random}0"),
        format!("a.tmp.1.{}", random.to_uppercase()),
        format!("a.tmp.1.{random}.bak"),
        format!("a.tmp.1.{random}/b"),
        format!("a.tmp.x.{random}"),
        format!("a.tmp..{random}"),
        format!("a.tmp.{random}"),
        format!(".tmp.1.{random}"),
        format!("dir/.tmp.1.{random}"),
        format!("a.tmp.1.0123456789abcde.{random}"),
        format!("a.tmp.1.0123456789ABCDEF.{random}"),
        format!("a.tmp.1.0123456789abcdef0.{random}"),
        format!("a.tmp.1.0123456789abcdef.{random}.bak"),
        format!("a.tmp.1.0123456789abcdef.{}", &random[..31]),
        format!("a.tmp-1-{random}"),
    ] {
        assert_eq!(super::worktree_temporary_target(&path), None, "{path}");
    }
}

/// 0.71.0 Series 3e: **a worktree writer names its temporary as a `.prikk` writer does** (`<file>.tmp.<pid>.<writer token>.<random>`), so a leftover can be judged. A write stopped before
/// its rename (the failpoint) leaves the file; its name carries this process's pid and this machine's token. **Red control:** a worktree root without the token (the line in
/// `RepositoryLayout::open` removed) leaves `<file>.tmp.<pid>.<random>`, and the assertion on the token fails.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_stopped_worktree_write_leaves_a_temporary_named_with_the_writer_token() {
    use crate::foundation::fsutil::{
        TestFailPoint, fail_once_for_test, write_worktree_file_atomically,
    };
    let root = unique_temp_dir("temp-files-worktree-name");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    fail_once_for_test(TestFailPoint::MutableRename);
    assert!(
        write_worktree_file_atomically(
            layout.worktree_mutation_root(),
            std::path::Path::new("a.txt"),
            b"bytes"
        )
        .is_err()
    );
    let left: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("a.txt.tmp."))
        .collect();
    assert_eq!(left.len(), 1, "one temporary: {left:?}");
    let parsed = parse_temp_name(&left[0]).expect("a temporary's name");
    assert_eq!(parsed.stem, "a.txt");
    assert_eq!(parsed.pid, std::process::id());
    assert_eq!(
        parsed.token,
        crate::lock_holder::writer_token(),
        "the name carries this machine's writer token"
    );
    assert_eq!(super::worktree_temporary_target(&left[0]), Some("a.txt"));
    let _ = std::fs::remove_dir_all(root);
}

/// 0.71.0 Series 3e: the worktree scan lists a temporary **beside a tracked file** and judges its writer as the `.prikk` scan does: a gone writer on this machine is `stale`; an old-style
/// name (a 0.63.0 through 0.70.0 leftover) and another machine's are `unjudgeable`; a live writer's is in neither. A temporary beside a file nothing tracks, and a name the repository itself
/// tracks, are not listed. **Red control:** the tracked-target test removed lists the one beside `loose.txt`; the tracked-name test removed lists `kept.tmp...`.
#[test]
fn the_worktree_scan_lists_a_leftover_beside_a_tracked_file_and_judges_its_writer() {
    use std::collections::BTreeSet;
    let root = unique_temp_dir("temp-files-worktree-scan");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let token = crate::lock_holder::writer_token().expect("this machine has an identity");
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
    std::fs::create_dir_all(root.join("d")).unwrap();
    let write = |name: String| std::fs::write(root.join(name), b"x").unwrap();
    write(format!("a.txt.tmp.{gone_pid}.{token}.{RANDOM}"));
    write(format!("d/b.txt.tmp.{gone_pid}.{token}.{RANDOM}"));
    write(format!("a.txt.tmp.{own}.{token}.{RANDOM}"));
    write(format!("c.txt.tmp.{gone_pid}.{RANDOM}"));
    write(format!("c.txt.tmp.{gone_pid}.ffffffffffffffff.{RANDOM}"));
    write(format!("loose.txt.tmp.{gone_pid}.{token}.{RANDOM}"));
    let tracked_temp = format!("kept.txt.tmp.{gone_pid}.{token}.{RANDOM}");
    write(tracked_temp.clone());
    let tracked: BTreeSet<String> = [
        "a.txt".to_string(),
        "d/b.txt".to_string(),
        "c.txt".to_string(),
        "kept.txt".to_string(),
        tracked_temp,
    ]
    .into_iter()
    .collect();
    let findings = super::scan_worktree_temp_files(&layout, &tracked);
    let stale: Vec<&str> = findings.stale.iter().map(|f| f.relative.as_str()).collect();
    assert_eq!(
        stale,
        vec![
            format!("a.txt.tmp.{gone_pid}.{token}.{RANDOM}").as_str(),
            format!("d/b.txt.tmp.{gone_pid}.{token}.{RANDOM}").as_str()
        ],
        "a gone writer on this machine, beside a tracked file, in path order"
    );
    let cannot: Vec<(&str, &str)> = findings
        .unjudgeable
        .iter()
        .map(|f| (f.stem.as_str(), f.unjudgeable.unwrap().id()))
        .collect();
    assert_eq!(
        cannot,
        vec![
            ("c.txt", "old-style-name"),
            ("c.txt", "other-machine-or-namespace")
        ]
    );
    assert!(
        findings
            .stale
            .iter()
            .chain(&findings.unjudgeable)
            .all(|f| f.in_worktree)
    );
    let _ = std::fs::remove_dir_all(root);
}
