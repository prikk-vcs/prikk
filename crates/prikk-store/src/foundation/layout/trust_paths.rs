//! The paths of two trust files that 0.61.0 release prep P6 added (split out of `layout.rs`, which the 1,200-line limit holds): `trust import`'s journal and the chain's witness.

use std::path::PathBuf;

use super::RepositoryLayout;

impl RepositoryLayout {
    /// `trust import`'s own journal (0.61.0 release prep P6): written atomically before the import's first write and removed after its last, naming the hash of the
    /// trust-record file it imports. **Only `trust import` reads or writes it**; it is how a rerun tells an interrupted import of the same file from a repository that
    /// merely holds a record that is a prefix of the file's.
    #[must_use]
    pub fn trust_import_journal_path(&self) -> PathBuf {
        self.trust_dir().join("import.journal")
    }

    /// The chain's witness (0.61.0 release prep P6): an append-only file, outside the chain's, that records the chain's length and trust tip after each append, so that a chain
    /// file that is lost or cut is never silent. Created by the first chain append; read only in a format-9 repository.
    #[must_use]
    pub fn trust_witness_container_path(&self) -> PathBuf {
        self.trust_dir().join("witness.container")
    }
}
