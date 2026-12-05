//! The rule's tests: the permission `commit` records, who may set a mode, and what the filesystem under a root keeps (0.64.0 Series 2h, 2i).

use crate::file_mode::{EXECUTABLE_FILE_MODE, REGULAR_FILE_MODE, mode_differs, mode_may_be_set};

/// Only the executable bit counts, and where there is no mode nothing differs. Perturb: compare the permission bits exactly, and the
/// `0o100664` and `0o100600` rows go red.
#[test]
fn only_what_commit_records_differs() {
    for observed in [0o100_644, 0o100_664, 0o100_600] {
        assert!(
            !mode_differs(Some(observed), REGULAR_FILE_MODE),
            "{observed:o}"
        );
        assert!(
            mode_differs(Some(observed), EXECUTABLE_FILE_MODE),
            "{observed:o}"
        );
    }
    for observed in [0o100_755, 0o100_700, 0o100_654] {
        assert!(
            mode_differs(Some(observed), REGULAR_FILE_MODE),
            "{observed:o}"
        );
        assert!(
            !mode_differs(Some(observed), EXECUTABLE_FILE_MODE),
            "{observed:o}"
        );
    }
    assert!(!mode_differs(None, REGULAR_FILE_MODE));
    assert!(!mode_differs(None, EXECUTABLE_FILE_MODE));
}

/// A stopped write leaves a file not yet executable; it never leaves one executable that should not be.
#[test]
fn a_writer_sets_a_mode_only_where_nothing_of_the_users_is_lost() {
    let (plain, executable) = (Some(0o100_644), Some(0o100_755));
    assert!(!mode_may_be_set(executable, REGULAR_FILE_MODE, [], false));
    assert!(!mode_may_be_set(executable, REGULAR_FILE_MODE, [], true));
    assert!(!mode_may_be_set(plain, EXECUTABLE_FILE_MODE, [], false));
    assert!(mode_may_be_set(plain, EXECUTABLE_FILE_MODE, [], true));
    assert!(mode_may_be_set(
        executable,
        REGULAR_FILE_MODE,
        [EXECUTABLE_FILE_MODE],
        false
    ));
    assert!(mode_may_be_set(None, EXECUTABLE_FILE_MODE, [], false));
}

#[cfg(unix)]
mod filesystem {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use crate::commit_boundary::worktree_patch::commit_worktree_changes_signed;
    use crate::foundation::fsutil::{MutationRoot, keeps_modes_test::with_modes_kept};
    use crate::test_gates::test_support::unique_temp_dir;
    use crate::{
        Ed25519AuthorSigner, Ed25519MaintainerSigner, MaintainerSigner, RepositoryLayout,
        WorktreePatchCommitOptions, worktree_status,
    };

    fn chmod(root: &Path, path: &str, mode: u32) {
        std::fs::set_permissions(root.join(path), std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn author() -> Ed25519AuthorSigner {
        Ed25519AuthorSigner::from_seed("file-mode-author", &[0x31; 32]).unwrap()
    }

    fn maintainer() -> Ed25519MaintainerSigner {
        Ed25519MaintainerSigner::from_seed("file-mode-maintainer", &[0x32; 32]).unwrap()
    }

    /// A sealed repository holding `a.txt` (`0644`) and `run.sh` (`0755`).
    fn repository(name: &str) -> RepositoryLayout {
        let layout = RepositoryLayout::init(unique_temp_dir(name)).unwrap();
        crate::trust::add_trusted_maintainer(
            &layout,
            maintainer().key_id(),
            &prikk_hash::to_hex(&maintainer().public_key_bytes()),
        )
        .unwrap();
        std::fs::write(layout.root().join("a.txt"), b"a\n").unwrap();
        std::fs::write(layout.root().join("run.sh"), b"#!/bin/sh\n").unwrap();
        chmod(layout.root(), "a.txt", 0o644);
        chmod(layout.root(), "run.sh", 0o755);
        commit(&layout, "base").unwrap();
        crate::rfc111_seal_simulation::simulate_one_seal(&layout, "heads/main", &maintainer())
            .unwrap();
        layout
    }

    fn commit(
        layout: &RepositoryLayout,
        message: &str,
    ) -> prikk_error::Result<crate::WorktreePatchCommitReport> {
        commit_worktree_changes_signed(
            layout,
            "heads/main",
            message,
            WorktreePatchCommitOptions::default(),
            &author(),
        )
    }

    fn status_is_clean(layout: &RepositoryLayout) -> bool {
        worktree_status(layout, "heads/main").unwrap().is_clean()
    }

    fn entries(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Where the filesystem keeps a mode, a `chmod +x` is a change, as 2h has it. Where it does not (injected here), the same `chmod` is not:
    /// status says clean and `commit` records nothing. Perturb: observe the mode whatever the filesystem says (the stat ignores the answer):
    /// the injected-`false` rows go red.
    #[test]
    fn a_mode_is_a_change_only_where_the_filesystem_keeps_one() {
        let layout = repository("file-mode-kept");
        assert!(layout.worktree_mutation_root().keeps_modes());
        chmod(layout.root(), "a.txt", 0o755);
        chmod(layout.root(), "run.sh", 0o644);

        with_modes_kept(false, || {
            assert!(
                status_is_clean(&layout),
                "an unobserved mode is not a change"
            );
            let refused = commit(&layout, "nothing").expect_err("nothing to author");
            assert!(
                refused.to_string().contains("no node-addressed changes"),
                "{refused}"
            );
        });
        with_modes_kept(true, || {
            assert!(!status_is_clean(&layout));
            let report = commit(&layout, "modes").unwrap();
            assert_eq!(report.operation_count, 2, "{:?}", report.changes);
        });
    }

    /// A real edit is still seen where modes are unobserved, and a new file is recorded as Windows records one: not executable, whatever
    /// the mount reports. Perturb: the same as above.
    #[test]
    fn content_is_seen_and_a_new_file_is_plain_where_modes_are_unobserved() {
        let layout = repository("file-mode-unobserved-content");
        std::fs::write(layout.root().join("a.txt"), b"changed\n").unwrap();
        std::fs::write(layout.root().join("new.sh"), b"#!/bin/sh\n").unwrap();
        chmod(layout.root(), "new.sh", 0o755);
        with_modes_kept(false, || {
            assert!(!status_is_clean(&layout));
            let report = commit(&layout, "edit").unwrap();
            assert_eq!(report.operation_count, 2, "{:?}", report.changes);
        });
        crate::rfc111_seal_simulation::simulate_one_seal(&layout, "heads/main", &maintainer())
            .unwrap();
        // The new file was recorded `100644`: where modes are kept, its `0755` is a change.
        with_modes_kept(true, || {
            let report = worktree_status(&layout, "heads/main").unwrap();
            let changed: Vec<_> = report.changes.iter().map(|c| c.path.as_str()).collect();
            assert_eq!(changed, ["new.sh"], "{report:?}");
        });
    }

    /// A writer sets no mode where none is kept (it would be ignored or refused), and sets it where one is. Perturb: write the mode
    /// whatever the answer: the `false` half goes red.
    #[test]
    fn a_writer_sets_a_mode_only_where_the_filesystem_keeps_one() {
        let layout = repository("file-mode-writer");
        let root = layout.worktree_mutation_root();
        with_modes_kept(false, || {
            crate::foundation::fsutil::set_regular_file_mode_required(
                root,
                Path::new("a.txt"),
                0o100_755,
            )
            .unwrap();
        });
        let bits = |path: &str| {
            std::fs::metadata(layout.root().join(path))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(bits("a.txt"), 0o644);
        with_modes_kept(true, || {
            crate::foundation::fsutil::set_regular_file_mode_required(
                root,
                Path::new("a.txt"),
                0o100_755,
            )
            .unwrap();
        });
        assert_eq!(bits("a.txt"), 0o755);
    }

    /// The real probe on this machine's filesystem asks without writing: the directory lists the same before and after, and a directory
    /// nobody may write to still answers. (As root the second cannot be seen.)
    #[test]
    fn asking_writes_nothing() {
        let directory = unique_temp_dir("file-mode-asks");
        std::fs::write(directory.join("kept.txt"), b"x").unwrap();
        let before = entries(&directory);
        let root = MutationRoot::open(&directory).unwrap().observing_modes();
        assert!(root.keeps_modes(), "this test filesystem keeps a mode");
        assert_eq!(entries(&directory), before);

        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o555)).unwrap();
        let read_only = MutationRoot::open(&directory).unwrap().observing_modes();
        assert!(read_only.keeps_modes(), "no evidence: modes are observed");
        assert_eq!(entries(&directory), before);
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Where the anonymous file cannot be made (here: a directory nobody may write to; on FAT and exFAT, the filesystem does not offer one),
    /// the file prikk made itself answers: `FORMAT` is created `0600`, read back as anything else, the filesystem did not keep it. Perturb:
    /// answer `true` without reading it: the `0644` row goes red. (As root the directory can be written, and the flip answers instead.)
    #[test]
    fn what_prikk_made_answers_where_nothing_can_be_flipped() {
        if rustix::process::geteuid().is_root() {
            eprintln!("skipped: this process can write to a read-only directory (it is root)");
            return;
        }
        for (mode, keeps) in [
            (0o600, true),
            (0o644, false),
            (0o755, false),
            (0o700, false),
        ] {
            let directory = unique_temp_dir("file-mode-evidence");
            std::fs::create_dir(directory.join(".prikk")).unwrap();
            std::fs::write(directory.join(".prikk/FORMAT"), b"1\n").unwrap();
            std::fs::set_permissions(
                directory.join(".prikk/FORMAT"),
                std::fs::Permissions::from_mode(mode),
            )
            .unwrap();
            std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o555)).unwrap();
            let answer = MutationRoot::open(&directory)
                .unwrap()
                .observing_modes()
                .keeps_modes();
            std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(answer, keeps, "FORMAT read back as {mode:o}");
        }
    }
}

/// What a writer gives a file: the recorded mode's own bits where there is no file, and otherwise the file's own bits with `x` added only where it can
/// read (or removed from all three). No bit the user removed comes back. Perturb: return `wanted & 0o7777` whatever the file had: every row but the
/// first goes red.
#[test]
fn a_writer_gives_a_file_the_bits_it_had_but_the_executable_bit() {
    use crate::file_mode::bits_to_write;

    let (plain, executable) = (REGULAR_FILE_MODE, EXECUTABLE_FILE_MODE);
    assert_eq!(bits_to_write(executable, None), 0o755);
    assert_eq!(bits_to_write(plain, None), 0o644);
    for (prior, wanted, gives) in [
        (0o600, executable, 0o700),
        (0o640, executable, 0o750),
        (0o644, executable, 0o755),
        (0o604, executable, 0o705),
        (0o200, executable, 0o200),
        (0o000, executable, 0o000),
        (0o700, plain, 0o600),
        (0o750, plain, 0o640),
        (0o755, plain, 0o644),
        (0o600, plain, 0o600),
        (0o4755, plain, 0o4644),
    ] {
        assert_eq!(
            bits_to_write(wanted, Some(prior | 0o100_000)),
            gives,
            "{prior:o} for {wanted:o}"
        );
    }
}
