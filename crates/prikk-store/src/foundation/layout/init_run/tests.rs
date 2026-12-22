//! 0.62.0 Series 1 part 0: `init` at an asked format, and what it does over a repository that has one.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, RefusalKind};

use crate::foundation::layout::{RepositoryFormat, RepositoryLayout};
use crate::test_gates::test_support::unique_temp_dir;

/// Every file under `.prikk`, by path, with its bytes.
fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn marker(root: &Path) -> Vec<u8> {
    std::fs::read(root.join(".prikk/FORMAT")).unwrap()
}

fn is_the_mismatch(error: &PrikkError) -> bool {
    matches!(
        error,
        PrikkError::Refusal {
            kind: RefusalKind::Named {
                id: "repository-format-mismatch"
            },
            ..
        }
    )
}

/// **`init` at 8, 9 and 10: each marker's bytes, and `open` reads each back as its format.** Without a format, 10.
#[test]
fn init_writes_the_asked_marker_and_open_reads_it_back() {
    for (asked, bytes, format) in [
        (8_u32, &b"8\n"[..], RepositoryFormat::V8),
        (9, b"9\n", RepositoryFormat::V9),
        (10, b"10\n", RepositoryFormat::V10),
    ] {
        let root = unique_temp_dir(&format!("p0-init-at-{asked}"));
        let made = RepositoryLayout::init_at_format(root.clone(), asked).unwrap();
        assert_eq!(made.format(), format);
        assert_eq!(marker(&root), bytes);
        assert_eq!(
            RepositoryLayout::open(root.clone()).unwrap().format(),
            format
        );
        let _ = std::fs::remove_dir_all(root);
    }
    let root = unique_temp_dir("p0-init-default");
    let made = RepositoryLayout::init(root.clone()).unwrap();
    assert_eq!(made.format(), RepositoryFormat::V10);
    assert_eq!(marker(&root), b"10\n");
    let _ = std::fs::remove_dir_all(root);
}

/// **Format 10 adds three entries to format 9's, and the marker**: the witness and the anchor, both empty, and the anchor's directory (RFC 172 §11.3 item 3).
#[test]
fn format_10_adds_the_witness_and_the_anchor_to_format_9() {
    let (nine, ten) = (unique_temp_dir("p0-ten-9"), unique_temp_dir("p0-ten-10"));
    RepositoryLayout::init_at_format(nine.clone(), 9).unwrap();
    RepositoryLayout::init_at_format(ten.clone(), 10).unwrap();
    let relative = |root: &Path| -> BTreeMap<PathBuf, Vec<u8>> {
        tree(root)
            .into_iter()
            .map(|(path, bytes)| (path.strip_prefix(root).unwrap().to_path_buf(), bytes))
            .filter(|(path, _)| path != Path::new(".prikk/FORMAT"))
            .collect()
    };
    let (nine_files, ten_files) = (relative(&nine), relative(&ten));
    let added: Vec<&PathBuf> = ten_files
        .keys()
        .filter(|path| !nine_files.contains_key(*path))
        .collect();
    assert_eq!(
        added,
        [
            Path::new(".prikk/anchor/trust.container"),
            Path::new(".prikk/trust/witness.container")
        ]
    );
    for path in added {
        assert_eq!(ten_files[path], Vec::<u8>::new(), "{path:?} is empty");
    }
    assert!(
        nine_files
            .iter()
            .all(|(path, bytes)| ten_files.get(path) == Some(bytes)),
        "everything format 9 holds, format 10 holds the same"
    );
    let _ = std::fs::remove_dir_all(nine);
    let _ = std::fs::remove_dir_all(ten);
}

/// **The same entries at either format**: format 9's difference at `init` is the marker alone.
#[test]
fn the_two_formats_differ_by_the_marker_alone() {
    let (eight, nine) = (unique_temp_dir("p0-same-8"), unique_temp_dir("p0-same-9"));
    RepositoryLayout::init_at_format(eight.clone(), 8).unwrap();
    RepositoryLayout::init_at_format(nine.clone(), 9).unwrap();
    let relative = |root: &Path| -> BTreeMap<PathBuf, Vec<u8>> {
        tree(root)
            .into_iter()
            .map(|(path, bytes)| (path.strip_prefix(root).unwrap().to_path_buf(), bytes))
            .filter(|(path, _)| path != Path::new(".prikk/FORMAT"))
            .collect()
    };
    assert!(relative(&eight) == relative(&nine));
    let _ = std::fs::remove_dir_all(eight);
    let _ = std::fs::remove_dir_all(nine);
}

/// **An existing repository keeps its format.** The same flag is the no-op; the other is refused, **`.prikk` byte for byte unchanged**, including when an empty container is
/// missing (the check precedes the creation loop, which would have created it).
#[test]
fn an_existing_repository_keeps_its_format_and_a_different_ask_is_refused_before_a_write() {
    for (held, other) in [(8_u32, 9_u32), (9, 8), (8, 10), (10, 8), (9, 10), (10, 9)] {
        let root = unique_temp_dir(&format!("p0-existing-{held}-{other}"));
        RepositoryLayout::init_at_format(root.clone(), held).unwrap();
        let before = tree(&root);
        // The same format: a no-op.
        let again = RepositoryLayout::init_at_format(root.clone(), held).unwrap();
        assert_eq!(again.format().number(), held);
        assert!(tree(&root) == before, "the same flag writes nothing");
        // No flag: the repository's own format.
        let plain = RepositoryLayout::init(root.clone()).unwrap();
        assert_eq!(plain.format().number(), held);
        assert!(tree(&root) == before, "no flag writes nothing");
        // The other format: refused, and nothing is written.
        let refused = RepositoryLayout::init_at_format(root.clone(), other).unwrap_err();
        assert!(is_the_mismatch(&refused), "{refused:?}");
        let said = refused.to_string();
        assert!(said.contains(&format!("is format {held}")), "{said}");
        if held < other {
            assert!(said.contains("prikk format upgrade"), "{said}");
        } else {
            assert!(
                said.contains("no command moves a repository to an older format")
                    || said.contains(&format!("no command moves one to format {other}")),
                "{said}"
            );
        }
        assert!(tree(&root) == before, "a refusal writes nothing");
        // **An empty container removed**: the refusal must not recreate it.
        let victim = root.join(".prikk/trust/author-keys.container");
        assert!(victim.is_file());
        std::fs::remove_file(&victim).unwrap();
        let before_missing = tree(&root);
        let refused = RepositoryLayout::init_at_format(root.clone(), other).unwrap_err();
        assert!(is_the_mismatch(&refused), "{refused:?}");
        assert!(
            tree(&root) == before_missing,
            "a refusal writes nothing, a missing container included"
        );
        assert!(
            !victim.exists(),
            "the refusal did not create the missing file"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// **The library constructor offers 8, 9 and 10 only.**
#[test]
fn the_constructor_refuses_any_other_format() {
    for asked in [0_u32, 6, 7, 11, 99] {
        let root = unique_temp_dir("p0-refuse-format");
        let refused = RepositoryLayout::init_at_format(root.clone(), asked).unwrap_err();
        assert!(
            matches!(refused, PrikkError::Precondition(_)),
            "{asked}: {refused:?}"
        );
        assert!(
            !root.join(".prikk").exists(),
            "{asked}: nothing was created"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// **A killed `init`'s marker temporary is recognised for every format** (ruling 5): a `FORMAT.tmp.*` holding a prefix of `8\n`, `9\n` or `10\n` is what a killed `init` leaves,
/// and the rerun's flag decides the marker; one holding anything else is a lost marker over a populated repository, refused.
#[test]
fn a_killed_inits_temporary_is_recognised_for_both_markers() {
    for first in [8_u32, 9, 10] {
        for held in [
            &b""[..],
            &b"8"[..],
            b"8\n",
            b"9",
            b"9\n",
            b"1",
            b"10",
            b"10\n",
        ] {
            let root = unique_temp_dir("p0-killed-init");
            RepositoryLayout::init_at_format(root.clone(), first).unwrap();
            std::fs::remove_file(root.join(".prikk/FORMAT")).unwrap();
            std::fs::write(root.join(".prikk/FORMAT.tmp.1.abc"), held).unwrap();
            // The rerun, with each flag: nothing was ever labelled, so each completes.
            for rerun in [8_u32, 9, 10] {
                let copy = unique_temp_dir("p0-killed-init-copy");
                let status = std::process::Command::new("cp")
                    .arg("-a")
                    .arg(root.join(".prikk"))
                    .arg(copy.join(".prikk"))
                    .status()
                    .unwrap();
                assert!(status.success());
                let made = RepositoryLayout::init_at_format(copy.clone(), rerun)
                    .unwrap_or_else(|error| panic!("{first}, {held:?}, rerun {rerun}: {error}"));
                assert_eq!(made.format().number(), rerun);
                assert_eq!(marker(&copy), format!("{rerun}\n").into_bytes());
                let _ = std::fs::remove_dir_all(copy);
            }
            let _ = std::fs::remove_dir_all(root);
        }
    }
    // Anything that is no prefix of either marker is not a killed `init`'s temporary.
    let root = unique_temp_dir("p0-killed-init-other");
    RepositoryLayout::init_at_format(root.clone(), 8).unwrap();
    std::fs::remove_file(root.join(".prikk/FORMAT")).unwrap();
    std::fs::write(root.join(".prikk/FORMAT.tmp.1.abc"), b"7\n").unwrap();
    assert!(RepositoryLayout::init_at_format(root.clone(), 8).is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// **One reading of a marker** (0.62.0 prep P0): `init`'s marker list, `init_marker_for` and the refusal's number all agree with `RepositoryFormat::number()`, as `open` reads
/// each marker.
#[test]
fn every_marker_init_writes_reads_as_its_formats_number() {
    use crate::foundation::layout::format_marker::{marker_number, parse_repository_format};
    use crate::foundation::layout::init_set::{INIT_MARKERS, init_marker_for};
    for marker in INIT_MARKERS {
        let format =
            parse_repository_format(marker).expect("`open` reads every marker `init` writes");
        assert_eq!(marker_number(marker), Some(format.number()), "{marker:?}");
        assert_eq!(init_marker_for(format.number()), Some(marker), "{marker:?}");
    }
    // The refusal's numbers are the same reading: each format asked over another held.
    for (held, asked) in [(8, 9), (9, 8), (10, 9), (9, 10)] {
        let marker_of = |n| init_marker_for(n).expect("a marker `init` writes");
        let root = unique_temp_dir("init-refusal-numbers");
        RepositoryLayout::init_at_format(&root, held).unwrap();
        let error = RepositoryLayout::init_at_format(&root, asked).unwrap_err();
        let text = error.to_string();
        assert!(text.contains(&format!("is format {held}")), "{text}");
        assert!(
            text.contains(&format!("--repository-format {asked}")),
            "{text}"
        );
        assert_eq!(marker(&root), marker_of(held), "nothing was written");
    }
}

/// **A two-digit marker is not format 1** (the first-byte reading's answer for `10\n`): the one reading finds ten, in a list that holds it, and finds no marker for 1.
#[test]
fn a_two_digit_marker_is_not_read_as_its_first_digit() {
    use crate::foundation::layout::format_marker::marker_number;
    use crate::foundation::layout::init_set::marker_among;
    let list: [&[u8]; 3] = [b"9\n", b"8\n", b"10\n"];
    assert_eq!(marker_number(b"10\n"), Some(10), "`open` reads format 10");
    assert_eq!(
        marker_number(b"11\n"),
        Some(11),
        "`open` reads format 11 too"
    );
    assert_eq!(marker_number(b"12\n"), None);
    assert_eq!(marker_number(b"19\n"), None);
    assert_eq!(marker_among(&list, 1), None, "format 1 is not `10\\n`");
    assert_eq!(marker_among(&list, 10), Some(&b"10\n"[..]));
    assert_eq!(marker_among(&list, 9), Some(&b"9\n"[..]));
    assert_eq!(marker_among(&list, 8), Some(&b"8\n"[..]));
}

/// **0.70.0 Series 4d: `init` makes the archive import's journal, empty, at every format it writes**, and a run of `init` over a repository whose journal holds an import leaves it
/// as it is (it never writes into a file that exists). The journal is `init`'s own entry, not a file the CLI's first write command creates afterwards.
/// **Red control:** the journal out of `init`'s list is red here at the first assertion.
#[test]
fn init_makes_the_import_journal_empty_at_every_format_and_never_touches_a_journal_that_holds_an_import()
 {
    for asked in [8_u32, 9, 10] {
        let root = unique_temp_dir(&format!("s4d-init-journal-{asked}"));
        let layout = RepositoryLayout::init_at_format(root.clone(), asked).unwrap();
        let journal = layout.import_journal_path();
        assert_eq!(
            std::fs::metadata(&journal)
                .expect("init made the journal")
                .len(),
            0,
            "format {asked}: empty"
        );
        std::fs::write(&journal, b"an import in progress").unwrap();
        RepositoryLayout::init_at_format(root.clone(), asked).unwrap();
        assert_eq!(
            std::fs::read(&journal).unwrap(),
            b"an import in progress",
            "format {asked}: a second init leaves it"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
