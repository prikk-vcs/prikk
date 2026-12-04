//! What `verify --format json` adds to say what its text says (0.60.0 J-2a; RFC 174 §4.1): the warning counts and the containers with a trailing partial
//! record. **Each is computed from the typed fields of the report the text is printed from**, never from the text.

use crate::block_state::BlockStateStatus;
use crate::verify::RepositoryVerification;

/// `Some(n)` with `n` non-zero.
fn nonzero(bytes: Option<usize>) -> Option<usize> {
    bytes.filter(|n| *n != 0)
}

impl RepositoryVerification {
    /// One count per kind of warning line the text form prints, in a fixed order: **the number of lines of that kind** (a kind the text prints once for several
    /// findings, `non_ascii_paths_in_old_format`, is `0` or `1`). The sum is the number of `warning:` lines plus the `signature-envelope` lines, which a test
    /// checks against the text on every `verify` the conformance corpus runs. **Every kind is always present**; a kind with no warning is `0`.
    #[must_use]
    pub fn warning_counts(&self) -> Vec<(&'static str, usize)> {
        let bool_count = |condition: bool| usize::from(condition);
        let unreached_warnings = if self.unreached_withheld {
            0
        } else {
            self.unreached_objects
                .iter()
                .filter(|object| !crate::UnreachedContent::counts(object.object_type))
                .count()
        };
        vec![
            (
                "block_state_unreached",
                self.block_state_outcomes
                    .iter()
                    .filter(|outcome| {
                        matches!(
                            outcome.status,
                            BlockStateStatus::UnreachedOutsideVersionRule { .. }
                        )
                    })
                    .count(),
            ),
            // Retired in 0.61.0: nothing has written an object publication temporary since format 3, and the text no longer counts them. The key stays at `0` so a
            // `verify-report-v1` reader of 0.60.0 keeps an integer there.
            ("object_temp_files", 0),
            ("stale_temp_files", self.temp_files.stale.len()),
            ("unjudgeable_temp_files", self.temp_files.unjudgeable.len()),
            ("unreferenced_remnants", self.unreferenced_remnants.len()),
            (
                "non_ascii_paths_in_old_format",
                bool_count(!self.non_ascii_paths_in_old_format.is_empty()),
            ),
            ("sealed_path_collisions", self.sealed_path_collisions.len()),
            ("unreached_objects", unreached_warnings),
            ("interrupted_appends", self.object_interrupted_appends.len()),
            (
                "wal_trailing_partial",
                bool_count(self.has_trailing_partial_wal()),
            ),
            (
                "object_index_trailing_partial",
                bool_count(nonzero(self.trailing_partial_object_index_bytes).is_some()),
            ),
            (
                "object_index_interior_damage",
                bool_count(self.object_index_interior_damage == Some(true)),
            ),
            (
                "pointer_index_trailing_partial",
                bool_count(nonzero(self.trailing_partial_pointer_index_bytes).is_some()),
            ),
            (
                "appended_file_tails",
                self.appended_file_tails
                    .iter()
                    .filter(|status| status.trailing_partial_bytes != 0)
                    .count(),
            ),
            (
                "object_container_tails",
                self.object_container_tails
                    .iter()
                    .filter(|status| status.trailing_partial_bytes != 0)
                    .count(),
            ),
            (
                "generation_log_deductions",
                self.generation_log_deductions.len(),
            ),
            ("retired_slot_tails", self.retired_slot_tails.len()),
            (
                "current_branch_unresolved",
                bool_count(self.current_branch_issue.is_some()),
            ),
            ("signature_envelope", self.signature_envelope_issues.len()),
            ("anchor_not_read", bool_count(self.anchor_not_read)),
            (
                "commit_index_stale_entries",
                self.commit_index_stale_entries.len(),
            ),
            (
                "commit_witness_unreadable",
                bool_count(matches!(
                    self.commit_witness_verdict,
                    Some(crate::commit_boundary::classification::Verdict::WitnessDamaged)
                )),
            ),
        ]
    }

    /// The containers that end in a trailing partial record, and how many bytes: `(container, bytes)`, only those with a non-zero count, in this order: the
    /// active WAL, the object index, the pointer index, each appended file, each object container. A container's name is a kebab-case id (`active-wal`,
    /// `object-index`, `pointer-index`, the appended file's label with its spaces as hyphens, `<type>-objects`).
    #[must_use]
    pub fn trailing_partial_containers(&self) -> Vec<(String, usize)> {
        let mut out = Vec::new();
        if let Some(bytes) = nonzero(self.trailing_partial_wal_bytes) {
            out.push(("active-wal".to_string(), bytes));
        }
        if let Some(bytes) = nonzero(self.trailing_partial_object_index_bytes) {
            out.push(("object-index".to_string(), bytes));
        }
        if let Some(bytes) = nonzero(self.trailing_partial_pointer_index_bytes) {
            out.push(("pointer-index".to_string(), bytes));
        }
        for status in &self.appended_file_tails {
            if status.trailing_partial_bytes != 0 {
                out.push((
                    status.label.replace(' ', "-"),
                    status.trailing_partial_bytes,
                ));
            }
        }
        for status in &self.object_container_tails {
            if status.trailing_partial_bytes != 0 {
                out.push((
                    format!("{}-objects", status.object_type),
                    status.trailing_partial_bytes,
                ));
            }
        }
        out
    }
}
