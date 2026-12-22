//! 0.70.0 Series 4, Part 4b, 4.5: **what a lost creation of the archive import's journal means** (RFC 168 §6; `archive/import.rs` creates `import/journal` with `create_new_file_required`).
//!
//! **0.70.0 Series 4d:** `init` creates the journal empty and the import writes into it, so in a repository 0.70.0 makes there is no creation to lose. **This state is now that of a repository an older prikk
//! made without the file, whose first write command was the import** (`ensure_write_state` creates the name empty, then the import appends its journal): residual (d) in `platform-support.md`.
//!
//! On Windows a new name is not durably confirmed (RFC 168 §6, residuals (b) and (c), and `platform-support.md`): a power loss shortly after the journal was created can bring the repository back **without
//! the journal's name**, while the bytes the import then appended to the object containers (appends to names that already existed) are durable. In RFC 168 §6's terms this is residual (c)'s kind: **a lost
//! creation falls back to the classification the repository would have had if the journal had never been made.** Here that is *no import is in progress*, with objects in the containers that no ref names.
//!
//! **What follows from it, run here on the state a real `SIGKILL` leaves with the journal removed** (the one thing a platform that lost the name would add; the platform lets this be made on Unix, so the test is run
//! there, not skipped):
//! - **`doctor`** does not report an interrupted import, and **`doctor --cancel-import <id>`** refuses (*no archive import journal is present -- nothing to cancel*): there is no journal to cancel from. **What is lost is
//!   the cancel**, the return of the containers to their length before the import; nothing else is.
//! - **`verify`** is 0: objects no ref names are not damage.
//! - **The same import again** is a fresh import: every object it carries is already stored and is not written again, the journal is created and emptied as an import's is, the refs land, and `verify` is 0.
//!   **A way on exists from the state**, so no mechanism is added: a user who has this state runs the import again.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
#![cfg(unix)]

use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::support;

#[test]
fn an_import_whose_journal_creation_was_lost_is_finished_by_the_same_import() {
    let source = support::unique_repo("s4b-journal-source");
    support::init(&source);
    for (path, body) in [("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n")] {
        support::generation(&source, "heads/main", path, body.as_bytes(), path);
    }
    let archive =
        std::env::temp_dir().join(format!("s4b-journal-{}.prepo", support::unique_suffix()));
    support::ok(
        &support::prikk(&source)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let repo = support::unique_repo("s4b-journal-dest");
    support::init(&repo);
    support::trust_maintainer(&repo);
    let marker =
        std::env::temp_dir().join(format!("s4b-journal-marker-{}", support::unique_suffix()));
    let _ = std::fs::remove_file(&marker);
    let mut child = support::prikk(&repo)
        .env("PRIKK_ARCHIVE_IMPORT_BLOCK_AFTER_N_FOR_TEST", "2")
        .env("PRIKK_ARCHIVE_IMPORT_BLOCKED_MARKER_FOR_TEST", &marker)
        .args(["archive", "import"])
        .arg(&archive)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn prikk archive import");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "the import never reached the seam"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().expect("SIGKILL");
    let _ = child.wait();

    // The journal exists now, and the kill left its locks: as a power loss that kept the appends and lost the journal's name would leave them, minus the name.
    let journal = repo.join(".prikk/import/journal");
    assert!(
        std::fs::metadata(&journal)
            .map(|m| m.len() > 0)
            .unwrap_or(false),
        "the fixture: a journal was created and is not empty"
    );
    std::fs::remove_file(&journal).expect("remove the journal: its creation is lost");
    let listing = support::prikk(&repo).arg("unlock").output().unwrap();
    for lock in String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter(|line| line.starts_with('/'))
    {
        support::ok(
            &support::prikk(&repo)
                .args(["unlock", "--lock", lock, "--yes"])
                .output()
                .unwrap(),
            "unlock",
        );
    }

    // `doctor` does not name an interrupted import: there is no journal to name.
    let doctor = support::prikk(&repo).arg("doctor").output().unwrap();
    assert!(
        !String::from_utf8_lossy(&doctor.stdout).contains("PRIKK-DOCTOR-INTERRUPTED-IMPORT"),
        "no journal, no interrupted import to name: {}",
        String::from_utf8_lossy(&doctor.stdout)
    );
    // A cancel has nothing to cancel from, and says so.
    let cancel = support::prikk(&repo)
        .args(["doctor", "--cancel-import", "0000000000000000"])
        .output()
        .unwrap();
    assert_eq!(cancel.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&cancel.stderr).contains("no archive import journal is present"),
        "{}",
        String::from_utf8_lossy(&cancel.stderr)
    );
    // Objects no ref names are not damage.
    let verified = support::verify(&repo);
    assert_eq!(
        verified.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&verified.stdout),
        String::from_utf8_lossy(&verified.stderr)
    );

    // The same import again finishes it, as a fresh import does.
    let again = support::prikk(&repo)
        .args(["archive", "import"])
        .arg(&archive)
        .output()
        .unwrap();
    support::ok(&again, "the same import again");
    let branches = support::prikk(&repo).arg("branch").output().unwrap();
    assert!(
        String::from_utf8_lossy(&branches.stdout).contains("remotes/heads/main"),
        "the branch landed: {}",
        String::from_utf8_lossy(&branches.stdout)
    );
    let verified = support::verify(&repo);
    assert_eq!(
        verified.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&verified.stdout),
        String::from_utf8_lossy(&verified.stderr)
    );
    let doctor = support::prikk(&repo).arg("doctor").output().unwrap();
    assert!(!String::from_utf8_lossy(&doctor.stdout).contains("INTERRUPTED"));
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_file(&marker);
}
