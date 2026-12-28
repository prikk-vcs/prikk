//! The paths of three trust files (split out of `layout.rs`, which the 1,200-line limit holds): `trust import`'s journal and the chain's witness (0.61.0 release prep P6), and the
//! chain's anchor (0.63.0, RFC 172 §11).

use std::path::PathBuf;

use super::RepositoryLayout;

/// The three files only a format-9 or format-10 writer puts a record in -- the chain, its witness and its anchor -- relative to `.prikk` (0.64.0, A1). `init` at 10 and
/// `format upgrade` make the witness and the anchor **empty**, which is no record. Held to the three path methods by `the_record_files_are_the_three_paths`.
pub(super) const TRUST_RECORD_FILES: [&str; 3] = [
    "trust/transitions.container",
    "trust/witness.container",
    "anchor/trust.container",
];

impl RepositoryLayout {
    /// **The log of work taken back** (0.72.0, format 12; `prikk sync unaccept`): one append-only file of framed records, *unaccepted* and *accepted*, in one order, the last record about a
    /// claim deciding. Directly under `.prikk`, as the format marker is. Made empty by `format upgrade --to 12` before the marker moves; read only in a repository of format 12.
    #[must_use]
    pub fn unaccepted_log_path(&self) -> PathBuf {
        self.prikk_dir().join("unaccepted.container")
    }

    /// `trust import`'s own journal (0.61.0 release prep P6): written atomically before the import's first write and removed after its last, naming the hash of the
    /// trust-record file it imports. **Only `trust import` reads or writes it**; it is how a rerun tells an interrupted import of the same file from a repository that
    /// merely holds a record that is a prefix of the file's.
    #[must_use]
    pub fn trust_import_journal_path(&self) -> PathBuf {
        self.trust_dir().join("import.journal")
    }

    /// The chain's witness (0.61.0 release prep P6): an append-only file, outside the chain's, that records the chain's length and trust tip after each append, so that a chain
    /// file that is lost or cut while the witness survives is never silent (the pair lost together is silent at format 9; at format 10 the anchor, `trust_anchor_container_path`, finds it). Created by the first chain append (at format 10, by `init` and `format upgrade`); read only in a format-9 or format-10 repository.
    #[must_use]
    pub fn trust_witness_container_path(&self) -> PathBuf {
        self.trust_dir().join("witness.container")
    }

    /// The directory of the chain's anchor (0.63.0, RFC 172 §11.3): **outside `trust/`**, so that a restore of `trust/` from an older copy, or a tool that skips the files it does not
    /// know, does not take the anchor with the chain and its witness. Format 10 only.
    #[must_use]
    pub fn trust_anchor_dir(&self) -> PathBuf {
        self.prikk_dir().join("anchor")
    }

    /// The chain's anchor (0.63.0, RFC 172 §11.3): a second witness, in the witness's own frames (`PTRUANC1`), one record per chain length, written by the one chain append
    /// after the chain and the witness. **Written at format 10 only**; at 9 a file that is there is held as a prefix of the chain (0.64.0). At 10 it exists from `init` or `format upgrade`, and an absent one is a
    /// refusal, not an empty anchor.
    #[must_use]
    pub fn trust_anchor_container_path(&self) -> PathBuf {
        self.trust_anchor_dir().join("trust.container")
    }
}
