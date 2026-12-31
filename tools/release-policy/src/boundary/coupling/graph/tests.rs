#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{
    build, crate_idents_for_tests, production_edge_text_for_tests, reexports_for_tests,
    resolve_target_for_tests, walk_root_for_tests,
};

fn store_src_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root")
        .join("crates/prikk-store/src")
}

/// Write `content` to `relative` (a `.rs` path) under `root`, creating parent directories as
/// needed -- the same helper shape `placement/tests.rs` already uses for its own synthetic trees.
fn write_module(root: &Path, relative: &str, content: &str) {
    let full = root.join(relative);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, content).unwrap();
}

/// 0.58.0 A: a raw string (`r#"…"#`) ends at its own terminator, so a quote inside it does not flip the scan into and out of
/// "string" and a `crate::` path after it is still seen (and one inside it is not). **Red control:** without the raw-string branch in
/// `classify`, the inner quote ends the span early and `crate::inside_raw` is read as code.
#[test]
fn a_raw_string_is_one_span_whatever_quotes_it_holds() {
    let raw = "fn f() { let s = r#\"say \"crate::inside_raw\" now\"#; crate::after_raw::Thing::new(); let b = br\"crate::in_bytes\"; }";
    let text = production_edge_text_for_tests(raw);
    assert!(!text.contains("crate::inside_raw"), "{text}");
    assert!(!text.contains("crate::in_bytes"), "{text}");
    assert!(text.contains("crate::after_raw"), "{text}");
    // An identifier that merely ends in `r` is not a raw-string opener.
    let text =
        production_edge_text_for_tests("fn f() { let o = bar#\"x\"; crate::kept::T::new(); }");
    assert!(text.contains("crate::kept"), "{text}");
}

#[test]
fn production_edge_text_strips_comments_and_strings() {
    let raw = "// crate::commented_out\nfn f() { let s = \"crate::in_a_string\"; crate::real_edge::Thing::new(); }";
    let text = production_edge_text_for_tests(raw);
    assert!(!text.contains("commented_out"));
    assert!(!text.contains("in_a_string"));
    assert!(text.contains("crate::real_edge"));
}

#[test]
fn production_edge_text_excises_inline_test_only_blocks() {
    let raw = "fn f() {}\n#[cfg(test)]\nmod inline_tests {\n    fn g() { crate::should_not_count::X; }\n}\n";
    let text = production_edge_text_for_tests(raw);
    assert!(!text.contains("should_not_count"));
}

#[test]
fn production_edge_text_keeps_inline_non_test_blocks() {
    let raw = "mod ordinary {\n    fn g() { crate::should_count::X; }\n}\n";
    let text = production_edge_text_for_tests(raw);
    assert!(text.contains("crate::should_count"));
}

#[test]
fn production_edge_text_tolerates_an_attribute_between_cfg_and_mod() {
    let raw = "#[cfg(test)]\n#[allow(clippy::foo)]\nmod inline_tests {\n    fn g() { crate::should_not_count::X; }\n}\n";
    let text = production_edge_text_for_tests(raw);
    assert!(!text.contains("should_not_count"));
}

/// A visibility qualifier between `#[cfg(test)]` and its `mod` must not strand the attribute.
/// Regression for a bug found 2026-09-08: the scanner reset `pending_cfg` on any "other code
/// token", and `pub(crate)` is one -- so `#[cfg(test)]\npub(crate) mod tests;` lost its cfg and the
/// module's whole `tests/` subtree was aggregated as production text. `crates/prikk-store/src/
/// patch_replay.rs:570-571` is exactly this shape, so the top hub of the coupling graph was
/// affected. Latent until an implementing round's new test-only import manufactured a spurious
/// `patch_replay -> block_state` production edge.
#[test]
fn production_edge_text_excises_visibility_qualified_test_modules() {
    for vis in ["pub", "pub(crate)", "pub(super)", "pub(in crate::foo)"] {
        let raw = format!(
            "#[cfg(test)]\n{vis} mod inline_tests {{\n    fn g() {{ crate::should_not_count::X; }}\n}}\n"
        );
        let text = production_edge_text_for_tests(&raw);
        assert!(
            !text.contains("should_not_count"),
            "`{vis} mod` under #[cfg(test)] leaked into production text"
        );
    }
}

/// The mirror of the above: a visibility qualifier with **no** pending cfg must still be production.
/// Guards against the fix over-reaching into "skip anything after `pub`".
#[test]
fn production_edge_text_keeps_visibility_qualified_non_test_modules() {
    let raw = "pub(crate) mod ordinary {\n    fn g() { crate::should_count::X; }\n}\n";
    let text = production_edge_text_for_tests(raw);
    assert!(text.contains("crate::should_count"));
}

/// The exact worked example RFC 130 uses to prove a substring check on the word "test" is wrong.
#[test]
fn fsutil_none_module_is_counted_as_production() {
    let modules = walk_root_for_tests(&store_src_root()).expect("walk succeeds");
    // RFC 131 §2.2a grouping: `fsutil` moved under `foundation/fsutil.rs` and is no longer a
    // top-level module in its own right (its text is now collected into the `foundation` node).
    assert!(modules.contains("foundation"));
    let text = std::fs::read_to_string(store_src_root().join("foundation/fsutil/anchored/none.rs"))
        .expect("none.rs exists");
    // If this file were wrongly excluded, the crate::foundation::fsutil self-reference it
    // contains would never reach the edge scan at all -- assert on the file being reachable
    // instead of on the (self-loop, hence invisible) edge itself.
    assert!(text.contains("crate::foundation::fsutil::contract::DurabilityContract"));
}

#[test]
fn walk_finds_the_confirmed_production_module_count() {
    let modules = walk_root_for_tests(&store_src_root()).expect("walk succeeds");
    // RFC 131 §6c (2026-09-10): this count's own MEANING changed, not just its number. Before this
    // amendment `walk` returned one entry per *top-level* module only, with every descendant
    // file's text concatenated into it -- that count was 53. Now `walk` returns one entry per
    // production module at *every depth*, keyed by its qualified path from the crate root
    // (`foundation::layout` distinct from `foundation::fsutil`), each holding only its own file's
    // text -- so this is a count of files, not of top-level names, and grew accordingly: 53 -> 127.
    // (History preserved for the top-level figure this superseded: 61 production modules at the
    // coupling-gate-graph-contradiction round's own count shrank to 51 at RFC 131 §2.2a's grouping
    // 2026-09-08 -- `foundation` 8 -> 1, `author` 2 -> 1, `node` 2 -> 1, `received_index` folding
    // into `received` (-1); RFC 142 added `show` (51 -> 52); RFC 144 §4o.2 added
    // `rename_declaration` (52 -> 53). RFC 131 §6d.2 (2026-09-10) grouped `active` and
    // `worktree_patch` under a new parent `commit_boundary`: two file-backed modules become
    // three (`commit_boundary`, `commit_boundary::active`, `commit_boundary::worktree_patch`) --
    // net +1, 127 -> 128. RFC 131 §6f (2026-09-12) grouped `rollback_{draft,preview,verify}` under a
    // new parent `rollback`: three file-backed modules become four, net +1, 128 -> 129. §6f
    // increment 2 (same day) grouped `merge_{evidence,execute}` under `merge`: two become three,
    // net +1, 129 -> 130. RFC 149 §6b (2026-09-13) briefly made `test_gates::test_support`
    // feature-reachable, which put four fixture modules into the walk (130 -> 134); path B3 returned
    // it to `cfg(test)` once the crate cut was not made, and the count with it: 134 -> 130. RFC 151
    // increment 2 added `branch_switch`, the switch's own upper-layer module: 130 -> 131. The DC-75
    // two-edits fix added `patch_algebra::fold`, per-side net-effect folding for merge evidence:
    // 131 -> 132. RFC 136 increment 2a added `patch_replay::anchor`, anchored replay for read-only
    // reports: 132 -> 133. RFC 136 increment 2b added `verified_blocks`, the replay-verified block
    // record: 133 -> 134.
    // RFC 156 §5b added `format_upgrade`: 135 -> 136. RFC 156 §4 added `signature_admission`: 136 -> 137.
    // The RFC 132 refusal sweep added `ref_resolution`, the one resolver for a consumed ref: 137 -> 138.
    // RFC 153's point resolver added `point`, a point's lower-layer shape: 138 -> 139.
    // RFC 157 added `point_reading`, `tree` and `cat`'s reader: 139 -> 140. RFC 153's `diff` added `diff`
    // (upper) and `line_diff` (lower): 140 -> 142. Its worktree side added `worktree_read`, the read-only view of
    // what `commit` would author, beside `worktree_files`: 142 -> 143. RFC 136 increment 2c added
    // `anchor_fallback` and `lifecycle_cache::anchored_text`: 143 -> 145. RFC 159 added `anchor_trust`, the one
    // anchor-trust function, and `block_state::anchored_parent`, the anchored seal derivation: 145 -> 147.
    // RFC 163 added `foundation::tail_guard`, the one shared write-side tail check every scope-B append site
    // calls: 147 -> 148.
    // RFC 164 Rule C added `doctor::repair_tails`, the consolidated `--repair-tails` verb: 148 -> 149.
    // RFC 164 round 2 Rule E added `verify::reachability`, the committed-state reachability walk: 149 -> 150.
    // RFC 165 R4 added `ref_completion`, `prikk ref complete`'s own rule: 150 -> 151.
    // RFC 165 R5 added `pointer_rebuild`, `prikk doctor --rebuild-pointer-index`'s own rule: 151 -> 152.
    // RFC 166 D2 added `commit_boundary::witness`, the one shared append-and-witness function: 152 -> 153.
    // RFC 166 D3 added `commit_boundary::classification`, the one shared verdict function: 153 -> 154.
    // RFC 166 round 2 §1 added `doctor::discard_damaged_commits` (D5, `--discard-damaged-commits`): 154 -> 155.
    // RFC 166 round 2 §2 added `doctor::restore_queue_target` (D5, `--restore-queue-target`): 155 -> 156.
    // RFC 168 §3.1 added `recovery_log`, the one recovery log and its restore: 156 -> 157.
    // RFC 168 A1 split the restore out of `recovery_log` into `recovery_log::restore`: 157 -> 158.
    // 0.50.0 step 1 (019 §5.2) split the rebuild's ref-log discovery out of `refs` into
    // `refs::rebuild_discovery`, the same size-check reason: 158 -> 159.
    // RFC 155 implementation Part E added `archive`, the whole-repository export module: 159 -> 160.
    // RFC 155 implementation Part V added `archive::verify`, the archive's own streaming reader: 160 -> 161.
    // RFC 155 implementation Part I-A added `archive::import`, the journal and stages 0-2: 161 -> 162.
    // RFC 155 implementation Part I-A added `foundation::import_journal_marker`, the minimal
    // journal-presence read `lock.rs` itself needs without depending on `archive` (the layer rule
    // caught a first version's `archive -> lock` cycle): 162 -> 163.
    // 0.52.0 step 2 Part 2A added `foundation::frame_source`, the one `FrameSource` primitive the
    // store's container decode now runs through (RFC 155 §9.4): 163 -> 164.
    // 0.54.0 step 3 Part 2 added `extract` (upper layer) and `patch_replay::extract` (lower,
    // `prikk extract`'s own streamed replay): 164 -> 166.
    // 0.54.0 step 3 Part 5 added `received::remove`, `prikk received remove`'s own store-level
    // write sequence: 166 -> 167.
    // 0.54.0 step 3 Part 5d added `extract_refusal`, `extract`'s own refusal classification shared
    // by `extract` (upper) and `patch_replay::extract` (lower): 167 -> 168.
    // 0.56.0 step 3d (A6) added `lifecycle_cache::replay::classify`, split out of `replay` itself
    // (over the size-check limit): 168 -> 169.
    // 0.56.0 step 3e added `claim_chain`, the claim chain walk (D1-D4) shared by `extract` and
    // (0.56.0 step 3f) `show`: 169 -> 170.
    // 0.56.0 step W2 added `worktree_baseline` (R1/R2's recorded-baseline record) and
    // `patch_replay::recorded_baseline` (split out for `size-check`, same reason as A6 above):
    // 170 -> 172.
    // 0.56.0 step W2c added `patch_replay::folded_materialize` (the self-switch resync's own
    // whole-manifest materializer, split out for the identical `size-check` reason): 172 -> 173.
    // 0.56.0 step W2d-2 removed `patch_replay::folded_materialize` entirely (zero remaining
    // callers once the self-switch fold-materializing branch it existed for was removed): 173 ->
    // 172.
    // 0.56.0 step W3b added `worktree_materialize` (the shared "clean, mark dirty, materialize
    // through the verified path" sequence R3's ruling gives, used by `branch_switch` and by the
    // producers moving the current branch): 172 -> 173.
    // 0.57.0 step 0c added `commit_boundary::worktree_patch::node_authoring::index_rebuild`
    // (`doctor --rebuild-caches`, built from the same parts `commit` and `diff` use; named `index_rebuild` until 0.57.0 step 1d): 173 -> 174. 0.57.0 step 1e added `way_out` (the one
    // function `doctor` and `verify` both print each finding's way out from): 174 -> 175. 0.57.0 step 2 (L1) added `lock_holder` (a lock names its holder): 175 -> 176. 0.57.0 step 3 (S5b) added `uncommit` (`prikk uncommit`, taking back the newest queued patch): 176 -> 177. 0.57.0 U1 (format 8) added `format_marker` (the marker reader, split out of `layout`): 177 -> 178. 0.57.0 U4 added `artifact_format` (what an artifact's declared repository format means to a receiver): 178 -> 179. 0.57.0 S1b added `bundle::adopt` (`bundle import --adopt`) and `bundle::adopt_local_ref` (the halves both importers share): 179 -> 181. 0.57.0 S5d added `verify::unreached_content`: 181 -> 182. 0.58.0 P2a added `foundation::fsutil::anchored::held_directories` (the directories a command keeps open while it holds a lock): 182 -> 183. 0.58.0 S2b added `block_state::batch_fold` (the batch fold of `sync seal`, split out of `block_state` for the 1,200-line limit): 183 -> 184. 0.58.0 S3 added `seal_from_accepted::batch` (the batch plan of `sync seal`, split out of `seal_from_accepted` for the same limit): 184 -> 185. 0.58.0 S4 added `object_store::index_snapshot` (the decoded object index a hold keeps, split out of `object_store`): 185 -> 186. 0.58.0 S5 added `foundation::kept_file` (the proof every kept decode shares) and `refs::kept_pointer_index` (the pointer index a hold keeps): 186 -> 188. 0.58.0 S5 (second commit) added `refs::kept_ref_log` (the ref log a hold keeps): 188 -> 189. 0.58.0 F2 added `refs::in_flight` (a pointer lead's publisher, running or not): 189 -> 190. 0.58.0 R2 added `confirmed_history` (the history this repository confirmed by replay and records) and `block_state::confirm_lineage` (the root-checking walk it uses): 190 -> 192. 0.58.0 P3b added `framed_source` (the framed input both streaming importers read, hoisted out of `bundle.rs`): 192 -> 193. 0.58.0 B′b added `bundle::decision` (the one decision `bundle import` and `bundle preview` share): 193 -> 194. 0.59.0 RS2b added `refs::pointer_fresh` (an id a pointer named is looked up again before it is called missing): 194 -> 195. 0.59.0 RS2c added `commit_boundary::active_view` (the active session's three stores, read as one moment): 195 -> 196. 0.59.0 step W2 added `branch_switch::queue_held` (the switch's refusal of a path the target's own queue holds): 196 -> 197. 0.59.0 step G2a added `refs::blocked` (the classification of the state a publication precondition refused, and the sound-copy text `way_out` re-exports): 197 -> 198. 0.59.0 step G2d added `doctor::remove_ref_candidates` (`doctor --remove-ref-candidates`), and split `recovery_log::remove` (the `Remove` entry) and `recovery_log::run` (the run scope, out of the 1,200-line file): 198 -> 201. 0.59.0 step K4 added `foundation::layout::init_set` (what `init` creates, as one list, and the question that list answers) and `foundation::layout::lost_marker` (the sentence for an absent or empty format marker): 201 -> 203. 0.59.0 P5a1b added `block_state/collision_index.rs` (the path-collision policy kept incrementally across a batch's apply-only pass): 203 -> 204. 0.59.0 P5a2 added `refs/ref_log_summary.rs` (the ref log summarised per ref, kept by the hold): 204 -> 205. 0.59.0 P5a3 added `seal_from_accepted/stored_claims.rs` (the stored claims a batch needs, read as a subset): 205 -> 206.
    // 0.60.0 J-2a added `verify_summary` (the warning counts and trailing partial containers `verify --format json` adds): 206 -> 207.
    // 0.60.0 J-2c added `history::operations` (`log --paths`: the operations of each listed block, one fold shared with `show`): 207 -> 208. 0.60.0 J-2d added `history::ancestry` (is this block in this ref's history, a local ref only): 208 -> 209. 0.60.0 J-3b added `doctor::advice` (a finding's text and its typed repair, decided at one site): 209 -> 210.
    // 0.61.0 Series 1 part 4 added `foundation::temp_files` (the temporary files an atomic replace left, and who may say their writer is gone) and `doctor::remove_stale_temps`: 210 -> 212; Series 2 part 1 added `trust_chain`, `trust_chain::container` and `trust_chain::derive`: 212 -> 215; part 3 added `archive::carried_trust`: 215 -> 216; part 4 added `trust_chain::view`: 216 -> 217. Series 3 part 1 added `trust_retirement` and `trust_retirement::point` (retire and rotate, in the store's upper layer): 217 -> 219; part 2 added `trust::retired` and `trust_chain::point_reach`: 219 -> 221; part 3 added `trust_retirement::plan` (`--plan-only`): 221 -> 222. Series 4 part 1 added `trust_chain::statement` (the statement file): 222 -> 223; part 2 added `trust_retirement::apply` (`trust apply`): 223 -> 224. Series 5 part 0 added `trust_chain::record_file` (the trust-record file) and `trust_retirement::transfer` (`trust export`, `trust import`): 224 -> 226. Release prep P0 item 1 added `trust::rules` (the one function of the trust verbs' and `trust apply`'s rules): 226 -> 227. Release prep P6 added `trust_chain::framed` (the one framed-file codec the chain and its witness are read by) and `trust_chain::witness` (the chain's witness): 227 -> 229; and `foundation::layout::trust_paths` (the two path functions, split out for the line limit): 229 -> 230. 0.62.0 Series 1 part 0 added `foundation::layout::init_run` (`init` and `init_at_format`, split out of `layout.rs` for the line limit): 230 -> 231. 0.63.0 Series 2 A2 added `trust_chain::anchor` (the chain's anchor): 231 -> 232. 0.63.0 Series 3 added `refs::routes` (the way out a refusal over an unresolvable current-branch pointer names, split out of `refs.rs` for the line limit): 232 -> 233; Series 3b removed it again (the reader names `prikk doctor`, the CLI adds the one function's way out): 233 -> 232.
    // 0.64.0 Series 2c added `refs::pointed`, the pointer's name and a branch's closed state (`refs` is at the line limit): 232 -> 233.
    // 0.64.0 Series 2h added `file_mode`, the one permission rule: 233 -> 234.
    // 0.64.0 Series 2i added `foundation::fsutil::anchored::keeps_modes` (whether the filesystem under a root keeps an executable bit): 234 -> 235.
    // 0.65.0 Series 3 added `ref_extension` (the one question every writer asks of a ref: may it be extended) and `verify::history_trust` (`branch reopen`'s judgement of a branch's whole history): 235 -> 237.
    // 0.66.0 Series 3 (R) added `patch_replay::lazy_point` (a point's files as `cat` and `tree` read them: the anchor's files read one at a time) and `patch_replay::classify` (the one text/binary classification, split out of `patch_replay` at the line limit): 237 -> 239.
    // 0.66.0 Series 4a added `bundle::write_order` (the write order of carried objects, computed once each): 239 -> 240.
    // 0.66.0 Series 4c added `history_gate` with `ancestry`, `cache`, `judge` and `verifier`, the last two moved out of `verify`: 240 -> 243.
    // 0.67.0 Series 1 added `foundation::test_hooks` (the `test-support` hooks, moved out of `refs::publication` so that a call from below `refs` closes no cycle): 243 -> 244.
    // 0.68.0 Series 1d added `trust::signer` (what `seal` says of a signer whose key is bound to an id already; `trust.rs` is at the line limit): 244 -> 245.
    // 0.68.0 Series 1e added `trust_chain::key_pairs` (the one finder of a key under more than one id) and `doctor::ended_key` (the line `doctor` adds for the harmful pair): 245 -> 247.
    // 0.68.0 Series 1f added `new_key_route` (the command that makes a new key, as a person types it on the platform where the message is printed): 247 -> 248.
    // 0.69.0 Series 1b added `trust_retirement::removal` (`remove` with the plan of the derivation it acted on: in the upper layer, which `trust` may not reach up to): 248 -> 249.
    // 0.69.0 Series 2 added `archive::import::worktree_cut` (what a cancel does to the worktree an import wrote: `import.rs` is declared large): 249 -> 250.
    // 0.70.0 R1 Part 1 added `bundle::carried_records` (the ref-log records a `--with-ref-log` bundle carries: `bundle.rs` is declared large): 250 -> 251.
    // 0.70.0 Series 4a added `stderr` (the one writer for standard error: a failed write is dropped, never a panic): 251 -> 252.
    // 0.70.0 fix 14 added `bundle::advance_check` (what an advance brings, judged with `verify`'s own checks before the first write): 252 -> 253.
    // 0.70.0 fix 5 added `bundle::reach` (what a bundle's own ref reaches: an object nothing names, and a Block or RefState with no maintainer signature, are refused): 253 -> 254.
    // 0.71.0 Series 2 added `archive::reached` (what `archive export` leaves out: the plan of the filtered sections; `archive.rs` is near the line limit) and `trust_chain::named_objects` (what a record of the chain names, a root of `verify`'s walk): 254 -> 256.
    // 0.71.0 Series 4 added `bundle::adopt_meet` (rule J: the branch takes a delivered block that holds its own) and `bundle::adopt_reasons` (the reason sentences `adopt.rs`, at the line limit, shared): 256 -> 258.
    // 0.71.0 Series 3a added `foundation::index::container_scan` (the scan of every container for the index's rebuild, split from `index.rs` for its size): 258 -> 259.
    // 0.71.0 Series 3 fix round §2 added `not_replayed` (the note of a block that does not replay and that nothing local reaches, and the excuse: `block_state.rs` is near the line limit): 259 -> 260.
    // 0.72.0 Series 3 added `author::author_retirement`, `trust_retirement::author_key` and `foundation::layout::repository_format`: 260 -> 263.
    // 0.72.0 Series 3 added `unaccepted_log`, `patch_exchange::unaccept` and `doctor::unaccept_all` (the log of work taken back, the verb, and its way out): 263 -> 266.
    // 0.73.0 step 1, part 1 added `bundle::adopt_holds` (an advance never leaves out work: `adopt.rs` is at the line limit): 266 -> 267.
    // 0.73.0 step 1, part 6 added `object_bound` (the one place that decides whether an object travels) and `node_authoring::too_large`: 267 -> 269.
    // 0.73.0 step 1, part 2 added `bundle::adopt_received` (`received adopt`: the decision of `bundle import --adopt` over history already here; `adopt.rs` is at the line limit): 269 -> 270.
    // 0.73.0 step 1, `log` lists the history: `history::blocks` (the walk along the mainline, apart from the RefState chain `history.rs` reads for `--positions`): 270 -> 271.
    // 0.73.0 step 1, part 17 added `refs::judged_reads` (what the pointer index says, judged by the ref log: `refs.rs` is at the line limit): 271 -> 272.
    assert_eq!(modules.len(), 272, "modules: {modules:?}");
    assert!(
        !modules
            .iter()
            .any(|module| module.starts_with("test_gates")),
        "test_gates is cfg(test) again and must not be walked: {modules:?}"
    );
    // Each grouping's own shape, so the count above is not the only thing pinning them.
    assert!(modules.contains("rollback"));
    assert!(modules.contains("rollback::draft"));
    assert!(!modules.contains("rollback_draft"));
    assert!(modules.contains("merge"));
    assert!(modules.contains("merge::evidence"));
    assert!(modules.contains("merge::evidence::display"));
    assert!(!modules.contains("merge_evidence"));
    assert!(modules.contains("foundation"));
    assert!(modules.contains("show"));
    // The bare, pre-amendment names no longer exist as keys at all -- only their qualified forms
    // do, restoring the separate visibility RFC 131 §6b.4 disclosed as a cost of grouping.
    assert!(!modules.contains("fsutil"));
    assert!(!modules.contains("layout"));
    assert!(modules.contains("foundation::fsutil"));
    assert!(modules.contains("foundation::layout"));
    assert!(!modules.contains("dc55_identity_evidence"));
    assert!(!modules.contains("test_support"));
    // RFC 131 §6d.2: `active`/`worktree_patch` no longer exist as bare keys either, the same
    // pattern `foundation` established for its own members.
    assert!(!modules.contains("active"));
    assert!(!modules.contains("worktree_patch"));
    assert!(modules.contains("commit_boundary"));
    assert!(modules.contains("commit_boundary::active"));
    assert!(modules.contains("commit_boundary::worktree_patch"));
}

#[test]
fn reexports_resolve_active_ref_metadata_to_commit_boundary_active() {
    // RFC 131 §6d.2: `active` grouped under `commit_boundary`, so `lib.rs`'s own `pub use
    // commit_boundary::active::{...}` now names a two-segment module -- the owner these items
    // resolve to moved with it, exactly like every other qualified-name rename in this arc.
    let owners = reexports_for_tests(&store_src_root()).expect("reexports parse");
    assert_eq!(
        owners.get("read_active_ref_metadata").map(String::as_str),
        Some("commit_boundary::active")
    );
    assert_eq!(
        owners.get("ActiveRefMetadata").map(String::as_str),
        Some("commit_boundary::active")
    );
}

/// The concrete re-export-only edge RFC 130 §1 warned a naive extractor would miss:
/// `patch_replay.rs` never writes `crate::active::` anywhere, only the re-exported names.
#[test]
fn patch_replay_never_writes_crate_active_directly() {
    // RFC 131 §6d.2: checks the *current* qualified path -- checking the pre-move string here
    // would be vacuously true regardless of whether this fact still holds.
    let text = std::fs::read_to_string(store_src_root().join("patch_replay.rs")).unwrap();
    assert!(!text.contains("crate::commit_boundary::active::"));
}

#[test]
fn graph_finds_the_re_export_only_edge_from_patch_replay_to_commit_boundary_active() {
    // RFC 131 §6d.2: `active` grouped under `commit_boundary`; the re-export-only edge itself is
    // unchanged, only its target's qualified name moved.
    let graph = build(&store_src_root()).expect("graph builds");
    assert!(
        graph.edges.contains(&(
            "patch_replay".to_owned(),
            "commit_boundary::active".to_owned()
        )),
        "patch_replay -> commit_boundary::active must be found through the \
         read_active_ref_metadata/ActiveRefMetadata re-exports even though the module never \
         writes crate::commit_boundary::active:: directly"
    );
}

/// RFC 131 §6c (2026-09-10): every leg this test used to pin as a top-level-to-top-level edge is
/// still a real, verified textual reference (none was invented, none was lost) -- but nine of the
/// nine no longer name a `DECLARED_CYCLES`-shaped pair, because the qualified-name amendment
/// re-attributes each to the *specific* file that actually writes it, and in every case that file
/// turns out to be a submodule on at least one end. The measured consequence (§4 of the round's own
/// handoff, restated in the round's report): the six-module SCC these nine legs used to close does
/// not survive at this precision -- `the_scc_has_exactly_this_edge_set` below now pins zero edges
/// among the six top-level names, and `graph::tests::probe`-style direct queries during that round
/// confirmed zero elementary cycles anywhere in the 127-node graph. This test's own renamed
/// assertion: the underlying edges are still found, each at the qualified node that actually writes
/// it, not silently dropped by the more precise resolution (control 5's own concern, restated here
/// against nine concrete, previously-relied-upon cases rather than one).
#[test]
fn every_previously_cited_cycle_leg_survives_at_its_correct_qualified_node() {
    // RFC 131 §6d.2 (2026-09-10): `active`/`worktree_patch` grouped under `commit_boundary` --
    // every edge below that named either bare is updated to its new qualified name; none of the
    // underlying textual references changed, only where the modules that write them now live.
    let graph = build(&store_src_root()).expect("graph builds");
    for (from, to) in [
        // Unchanged: the referencing file already was the top-level file itself.
        ("commit_boundary::active", "refs"),
        ("trust", "refs"),
        ("commit_boundary::active", "commit_boundary::worktree_patch"),
        ("patch_replay", "commit_boundary::active"),
        // Re-attributed: the old top-level pair named the *group*; the real writer is one of its
        // submodules, on one or both ends.
        ("refs::evidence", "commit_boundary::active"),
        ("refs::evidence", "trust"),
        ("lifecycle_cache::replay", "patch_replay::decode"),
        ("patch_replay", "lifecycle_cache::incremental"),
        ("patch_replay", "lifecycle_cache::replay"),
        (
            "commit_boundary::worktree_patch::node_authoring",
            "patch_replay",
        ),
    ] {
        assert!(
            graph.edges.contains(&(from.to_owned(), to.to_owned())),
            "expected edge {from} -> {to}"
        );
    }
    // The four legs this list replaces, each confirmed genuinely absent (not merely renamed) --
    // `refs -> active`/`refs -> trust`/`lifecycle_cache -> patch_replay`/`worktree_patch ->
    // patch_replay` were always the *group's* aggregate attribution of a submodule's own
    // reference, never something refs.rs/lifecycle_cache.rs/worktree_patch.rs wrote itself.
    for (from, to) in [
        ("refs", "commit_boundary::active"),
        ("refs", "trust"),
        ("lifecycle_cache", "patch_replay"),
        ("commit_boundary::worktree_patch", "patch_replay"),
    ] {
        assert!(
            !graph.edges.contains(&(from.to_owned(), to.to_owned())),
            "{from} -> {to} was always an aggregate attribution, not a direct reference -- it \
             should not reappear now that node text is per-file"
        );
    }
}

#[test]
fn no_self_loops_in_the_graph() {
    let graph = build(&store_src_root()).expect("graph builds");
    for (from, to) in &graph.edges {
        assert_ne!(from, to, "self-loop is not a real coupling edge");
    }
}

#[test]
fn fsutil_has_zero_production_out_edges() {
    // RFC 131 §2.2a's grouping folded `fsutil` into the `foundation` node, and this test's own
    // prior form could only check the *aggregate* group's fan-out -- `fsutil`'s own figure was no
    // longer separately checkable (a disclosed cost: RFC 130 §6's "fsutil is the crate's one
    // genuinely clean seam" argument leaned on this exact number in isolation, and RFC 131 §6b.4
    // recorded losing it).
    //
    // RFC 131 §6c's qualified-name amendment (2026-09-10) restores that separate visibility as a
    // side effect, not a goal of this round: `foundation::fsutil` is its own node again, and its
    // fan-out is checkable directly, at the exact granularity RFC 130 §6 originally measured.
    let graph = build(&store_src_root()).expect("graph builds");
    assert_eq!(graph.fan_out("foundation::fsutil"), 0);
    assert!(graph.fan_in("foundation::fsutil") > 0);
    // `foundation.rs` itself, distinct from `foundation::fsutil`, is now just the thin `pub mod`
    // declarations file every grouped module has -- no production code of its own to produce an
    // edge either way.
    assert_eq!(graph.fan_out("foundation"), 0);
    assert_eq!(graph.fan_in("foundation"), 0);
}

/// RFC 131 §6c (2026-09-10): before that amendment, these six top-level names closed a real
/// strongly-connected component -- six modules, thirteen edges, pinned here exactly. **That SCC
/// does not survive qualified naming.** Every one of the thirteen edges was contributed by
/// concatenating a submodule's own text into its top-level ancestor; measured directly against the
/// per-file graph, none of the six top-level names has any edge back into the group once each
/// submodule's own reference is attributed to itself rather than its parent (verified: zero
/// elementary cycles anywhere in the full graph, not merely among these six -- see that round's own
/// report). This test is renamed and repurposed from pinning the SCC's edge set to pinning its
/// **dissolution**: the exact top-level-to-top-level edge set that remains among the six (five
/// edges, all of them one-directional -- `every_previously_cited_cycle_leg_survives_at_its_correct_
/// qualified_node` above shows where each of the old thirteen actually went), plus a direct
/// assertion that none of the six sits in any multi-member component any more.
///
/// **RFC 131 §6d.2 (2026-09-10) moved two of the six**: `active`/`worktree_patch` grouped under
/// `commit_boundary`, so this test's own node list is updated to `commit_boundary::active`/
/// `commit_boundary::worktree_patch` -- the same five edges, same shape, just two of the six names
/// now qualified. Re-measured directly against the real repository rather than assumed unchanged.
#[test]
fn the_former_scc_has_dissolved_into_this_five_edge_dag_fragment() {
    let graph = build(&store_src_root()).expect("graph builds");
    let scc_nodes = [
        "commit_boundary::active",
        "refs",
        "trust",
        "commit_boundary::worktree_patch",
        "patch_replay",
        "lifecycle_cache",
    ];
    let mut edges: Vec<(String, String)> = graph
        .edges
        .iter()
        .filter(|(a, b)| scc_nodes.contains(&a.as_str()) && scc_nodes.contains(&b.as_str()))
        .cloned()
        .collect();
    edges.sort();
    let mut expected: Vec<(String, String)> = [
        ("commit_boundary::active", "commit_boundary::worktree_patch"),
        ("commit_boundary::active", "refs"),
        ("patch_replay", "commit_boundary::active"),
        ("patch_replay", "refs"),
        ("trust", "refs"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_owned(), b.to_owned()))
    .collect();
    expected.sort();
    assert_eq!(
        edges, expected,
        "the former SCC's remaining top-level-to-top-level edge set changed -- update this test \
         (and this round's own report numbers, if this is read later) together"
    );
    for node in scc_nodes {
        let in_a_multi_member_component = super::strongly_connected_components(&graph)
            .into_iter()
            .any(|component| component.len() > 1 && component.contains(&node.to_owned()));
        assert!(
            !in_a_multi_member_component,
            "{node} must no longer be part of any cycle"
        );
    }
}

/// `recognition_claim -> trust` is real (checked directly, not merely absent from the SCC list
/// above by omission) but no longer cyclic -- confirms carried-defect C's relocation broke the
/// cycle rather than merely hiding the edge from this test's own filter.
#[test]
fn recognition_claim_to_trust_survives_but_is_no_longer_cyclic() {
    let graph = build(&store_src_root()).expect("graph builds");
    assert!(
        graph
            .edges
            .contains(&("recognition_claim".to_owned(), "trust".to_owned())),
        "recognition_claim still legitimately depends on trust (MaintainerTrustPolicy)"
    );
    assert!(
        !graph
            .edges
            .contains(&("trust".to_owned(), "recognition_claim".to_owned())),
        "the relocation must have removed the return leg"
    );
    let in_an_scc = super::strongly_connected_components(&graph)
        .into_iter()
        .any(|component| {
            component.len() > 1 && component.contains(&"recognition_claim".to_owned())
        });
    assert!(
        !in_an_scc,
        "recognition_claim must no longer be in any cycle"
    );
}

/// RFC 131 §6c.4: **no longer the property the gate itself checks** -- `check()` compares
/// `subtree_cycles()` against `DECLARED_CYCLES` now, not raw-node SCC edges (the raw graph has
/// zero cycles at all, confirmed at `42bcab15`, so this loop's body never executes -- vacuously
/// true, not a defect). Kept as a historical fact about the *raw* graph rather than deleted, the
/// same reasoning `recognition_claim_to_trust_survives_but_is_no_longer_cyclic` and
/// `the_former_scc_has_dissolved_into_this_five_edge_dag_fragment` already apply.
#[test]
fn every_scc_edge_is_covered_by_a_declared_cycle() {
    let graph = build(&store_src_root()).expect("graph builds");
    let declared: std::collections::BTreeSet<(String, String)> = super::super::DECLARED_CYCLES
        .iter()
        .flat_map(|entry| {
            entry
                .edges
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        })
        .collect();
    for component in super::strongly_connected_components(&graph) {
        if component.len() < 2 {
            continue;
        }
        let members: std::collections::BTreeSet<&str> =
            component.iter().map(String::as_str).collect();
        for (from, to) in &graph.edges {
            if members.contains(from.as_str()) && members.contains(to.as_str()) {
                assert!(
                    declared.contains(&(from.clone(), to.clone())),
                    "undeclared SCC edge: {from} -> {to}"
                );
            }
        }
    }
}

// RFC 131 §6c -- qualified module names. Controls 1-5, each named after the handoff's own
// numbering (`qualified-module-names-handoff-v1.md` §6).

/// Control 1 (the whole point of the round): a cycle wholly inside one former top-level module is
/// now visible. Two modules under one parent, `crate::` path references in both directions -- under
/// the pre-amendment model both files' text concatenated into one `parent` node and each reference
/// resolved to `parent` itself, a self-loop, excluded; now each is its own node and the cycle is a
/// real, reported one.
#[test]
fn control1_a_cycle_inside_one_former_top_level_module_is_now_visible() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod parent;\n");
    write_module(root, "parent.rs", "mod child_a;\nmod child_b;\n");
    write_module(
        root,
        "parent/child_a.rs",
        "pub fn a() { crate::parent::child_b::b(); }\n",
    );
    write_module(
        root,
        "parent/child_b.rs",
        "pub fn b() { crate::parent::child_a::a(); }\n",
    );
    let graph = build(root).expect("graph builds");
    assert!(
        graph
            .edges
            .contains(&("parent::child_a".to_owned(), "parent::child_b".to_owned())),
        "expected parent::child_a -> parent::child_b, got {:?}",
        graph.edges
    );
    assert!(
        graph
            .edges
            .contains(&("parent::child_b".to_owned(), "parent::child_a".to_owned())),
        "expected parent::child_b -> parent::child_a, got {:?}",
        graph.edges
    );
    let cycles = graph.elementary_cycles();
    assert!(
        cycles.iter().any(|cycle| {
            let members: BTreeSet<&str> = cycle.iter().map(String::as_str).collect();
            members.contains("parent::child_a") && members.contains("parent::child_b")
        }),
        "expected a reported cycle between parent::child_a and parent::child_b, got {cycles:?}"
    );
    // The self-loop this cycle used to collapse into, pre-amendment, must not appear now that the
    // two children are distinct nodes.
    assert!(
        !graph
            .edges
            .contains(&("parent".to_owned(), "parent".to_owned()))
    );
}

/// Control 2: resolution picks the deepest *existing* module -- `crate::a::b::C` reaches `a::b`,
/// not `a`, when `a::b` is itself a real module.
#[test]
fn control2_resolution_picks_the_deepest_existing_module() {
    let modules: BTreeSet<String> = ["a", "a::b"].into_iter().map(str::to_owned).collect();
    let owners: BTreeMap<String, String> = BTreeMap::new();
    assert_eq!(
        resolve_target_for_tests("a::b::C", &modules, &owners),
        Some("a::b".to_owned())
    );
}

/// Control 3: a path whose deeper segments are not modules still reaches its module --
/// `crate::a::Item` reaches `a` when `a::Item` is not itself a module (an item name is not a node).
#[test]
fn control3_a_path_whose_deeper_segments_are_not_modules_still_reaches_its_module() {
    let modules: BTreeSet<String> = ["a"].into_iter().map(str::to_owned).collect();
    let owners: BTreeMap<String, String> = BTreeMap::new();
    assert_eq!(
        resolve_target_for_tests("a::Item", &modules, &owners),
        Some("a".to_owned())
    );
}

/// Control 4: grouped imports resolve per element, each to its own deepest node -- `use
/// crate::{a, b::c};` must record two distinct edges, `-> a` and `-> b::c`, never a group-wide
/// first-segment collapse (`-> a` and `-> b` alone, losing `c`'s own depth).
#[test]
fn control4_grouped_imports_resolve_each_element_to_its_own_deepest_node() {
    let idents = crate_idents_for_tests("use crate::{a, b::c, b::c::D};");
    assert_eq!(
        idents,
        vec!["a".to_owned(), "b::c".to_owned(), "b::c::D".to_owned()]
    );

    // End to end: a synthetic tree where `b::c` is a real module, so the group must resolve to it
    // specifically, not to `b`.
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod importer;\nmod a;\nmod b;\n");
    write_module(root, "a.rs", "");
    write_module(root, "b.rs", "mod c;\n");
    write_module(root, "b/c.rs", "");
    write_module(root, "importer.rs", "use crate::{a, b::c};\n");
    let graph = build(root).expect("graph builds");
    assert!(
        graph
            .edges
            .contains(&("importer".to_owned(), "a".to_owned()))
    );
    assert!(
        graph
            .edges
            .contains(&("importer".to_owned(), "b::c".to_owned()))
    );
    assert!(
        !graph
            .edges
            .contains(&("importer".to_owned(), "b".to_owned())),
        "the b::c element must not collapse to its parent b when b::c is itself a real module"
    );
}

/// Control 5 (the regression guard most easily vacuous to pass): a `crate::` reference the
/// pre-amendment scanner already found must not be silently lost now that resolution walks a
/// longer path. The concrete, already-real case: `patch_replay.rs` writes
/// `crate::ActiveRefMetadata::Valid(...)` (and its sibling variants) -- a re-exported *item*
/// accessed with a further segment (an enum variant, not a module). A resolver that only consulted
/// the re-export table for a bare single-segment path would drop this edge entirely, since
/// `"ActiveRefMetadata::Valid"` is two segments and neither it nor `"ActiveRefMetadata"` is a
/// module.
#[test]
fn control5_a_reexported_item_accessed_with_a_further_segment_still_resolves() {
    let modules: BTreeSet<String> = BTreeSet::new();
    let owners: BTreeMap<String, String> = [("ActiveRefMetadata".to_owned(), "active".to_owned())]
        .into_iter()
        .collect();
    assert_eq!(
        resolve_target_for_tests("ActiveRefMetadata::Valid", &modules, &owners),
        Some("active".to_owned()),
        "a reexported item accessed with a further segment must still resolve through the \
         re-export table, exactly as a bare reference to it already does"
    );
}

/// Control 5's own real-repository corroboration -- checked honestly, not assumed: `patch_replay
/// -> active` is real (see `patch_replay_never_writes_crate_active_directly` above: it never
/// writes `crate::active::` directly). **Perturbing `resolve_target` to drop the multi-segment
/// re-export fallback did not fail this test** -- `patch_replay.rs` also writes the bare,
/// single-segment `crate::read_active_ref_metadata(...)`, which alone keeps this edge alive
/// regardless of whether `crate::ActiveRefMetadata::Valid` resolves. This test is therefore *not*
/// the sharp regression guard for control 5's specific failure mode; `control5_a_reexported_item_
/// accessed_with_a_further_segment_still_resolves` above is the one that actually caught the
/// perturbation (see the round's own report for the full account) -- kept here anyway as a
/// real-repository sanity check that the edge itself is intact, not as proof of the multi-segment
/// case specifically.
#[test]
fn control5_patch_replay_to_active_survives_through_the_real_repository() {
    // RFC 131 §6d.2: `active` grouped under `commit_boundary`; the edge itself is unchanged.
    let graph = build(&store_src_root()).expect("graph builds");
    assert!(
        graph.edges.contains(&(
            "patch_replay".to_owned(),
            "commit_boundary::active".to_owned()
        )),
        "patch_replay -> commit_boundary::active must still be found through \
         crate::ActiveRefMetadata::Valid/Missing/Invalid -- a multi-segment reference to a \
         re-exported item, not a bare one"
    );
}

// RFC 131 §6c.4 -- subtree-aware cycle detection. Controls 1-5, named after
// `subtree-aware-cycles-handoff-v1.md` §4. `42bcab15`'s own controls above are untouched (§5:
// "do not reopen 42bcab15's node identity, resolution rule, or grouped-import handling").

/// Subtree control 1 (the round's whole point): both pairs traced by hand at review are now
/// reported. `42bcab15` reported neither (0 cycles anywhere).
///
/// **`refs <-> active` is reported exactly as traced** -- `refs.rs` itself never writes
/// `crate::active::` (only `refs::evidence` does), and `active.rs` writes `crate::refs::`
/// directly, so `refs` is the smallest subtree on that side (§6c.4 rule 3's own worked example).
///
/// **`lifecycle_cache <-> patch_replay` is reported at a node one level deeper than the handoff's
/// own informal wording** -- checked directly against source, not assumed: `lifecycle_cache.rs`
/// itself never writes `crate::patch_replay` (confirmed by grep, zero hits); only
/// `lifecycle_cache/replay.rs` does. `patch_replay.rs` in turn writes `crate::lifecycle_cache::
/// replay::TextCache` and `crate::lifecycle_cache::replay::apply_queued_patch_envelopes`
/// (`lifecycle_cache::replay` is a real module, so these resolve there, not to the coarser
/// `lifecycle_cache`). So the smallest pair the rule actually derives is `lifecycle_cache::replay
/// <-> patch_replay`, not `lifecycle_cache <-> patch_replay` -- the handoff's own table names the
/// pair the way the *old*, now-superseded `DECLARED_CYCLES` entry did, not independently re-traced
/// the way it explicitly did for `refs`/`active`. Reported as a finding, not silently matched to
/// the handoff's literal wording; see the round's own report.
#[test]
fn subtree_control1_both_traced_pairs_are_reported() {
    // RFC 131 §6d.2: `active` moved under `commit_boundary` -- the traced pair is unchanged,
    // only the node's qualified name moved.
    let graph = build(&store_src_root()).expect("graph builds");
    let cycles = graph.subtree_cycles();
    assert!(
        cycles.contains(&("commit_boundary::active".to_owned(), "refs".to_owned())),
        "expected commit_boundary::active -> refs among {cycles:?}"
    );
    assert!(
        cycles.contains(&("refs".to_owned(), "commit_boundary::active".to_owned())),
        "expected refs -> commit_boundary::active among {cycles:?}"
    );
    assert!(
        cycles.contains(&(
            "lifecycle_cache::replay".to_owned(),
            "patch_replay".to_owned()
        )),
        "expected lifecycle_cache::replay -> patch_replay among {cycles:?}"
    );
    assert!(
        cycles.contains(&(
            "patch_replay".to_owned(),
            "lifecycle_cache::replay".to_owned()
        )),
        "expected patch_replay -> lifecycle_cache::replay among {cycles:?}"
    );
}

/// Subtree control 2: the reported pair is neither the top-level pair by default nor the deepest
/// node pair -- a synthetic tree where the true minimal pair sits one level below the top on one
/// side, with a deeper leaf on that same side excluded because the *return* edge does not reach
/// it. `x::mid::leaf -> y` (forward, from the deepest node on the x side) and `y -> x::mid`
/// (return, landing at `x::mid`, not at `x::mid::leaf` and not at bare `x`). The deepest node
/// (`x::mid::leaf`) cannot be the reported pair (nothing reaches specifically into it), and the
/// top-level node (`x`) is not minimal either (`x::mid` still works and is deeper) -- `x::mid` is
/// the unique node satisfying both.
#[test]
fn subtree_control2_reports_the_smallest_pair_not_top_level_not_deepest() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod x;\nmod y;\n");
    write_module(root, "x.rs", "mod mid;\n");
    write_module(root, "x/mid.rs", "mod leaf;\n");
    write_module(
        root,
        "x/mid/leaf.rs",
        "pub fn f() { crate::y::something(); }\n",
    );
    write_module(root, "y.rs", "pub fn g() { crate::x::mid::something(); }\n");
    let graph = build(root).expect("graph builds");
    let cycles = graph.subtree_cycles();
    assert_eq!(
        cycles,
        vec![
            ("x::mid".to_owned(), "y".to_owned()),
            ("y".to_owned(), "x::mid".to_owned()),
        ],
        "expected exactly the (x::mid, y) pair -- neither the top-level (x, y) pair nor the \
         deepest (x::mid::leaf, y) pair"
    );
}

/// Subtree control 3 (perturbed below): a child referencing its own parent absolutely is not a
/// cycle. Synthetic (a lone child->parent reference, nothing else) plus a direct structural
/// invariant against the real repository: no reported pair is ever an ancestor/descendant of the
/// other -- the general form of "none of the 35 files that reference their own parent absolutely
/// become a reported cycle" the handoff names, checked without needing to enumerate all 35 by
/// name.
#[test]
fn subtree_control3_a_child_referencing_its_own_parent_is_not_a_cycle() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod parent;\n");
    write_module(root, "parent.rs", "mod child;\n");
    write_module(
        root,
        "parent/child.rs",
        "pub fn f() { crate::parent::something(); }\n",
    );
    let graph = build(root).expect("graph builds");
    assert!(
        graph.subtree_cycles().is_empty(),
        "a child referencing its own parent must not report a cycle: {:?}",
        graph.subtree_cycles()
    );
    assert!(
        !graph.subtree_depends("parent::child", "parent"),
        "rule 4: an ancestor/descendant edge contributes nothing, not even one-directional \
         dependency"
    );
}

/// Subtree control 3's real-repository corroboration: no pair `subtree_cycles` reports is ever an
/// ancestor/descendant of the other, checked against the full 127-node graph rather than trusted
/// from the synthetic case alone.
#[test]
fn subtree_control3_no_reported_pair_is_ancestor_or_descendant_in_the_real_repository() {
    let graph = build(&store_src_root()).expect("graph builds");
    for (from, to) in graph.subtree_cycles() {
        assert!(
            !from.starts_with(&format!("{to}::")) && !to.starts_with(&format!("{from}::")),
            "{from} and {to} are ancestor/descendant -- must never be reported as a cycle"
        );
    }
}

/// Subtree control 4: `42bcab15`'s own control 1 (a cycle wholly inside one former top-level
/// module, `parent::child_a <-> parent::child_b`) must still be *visible* -- subtree-awareness
/// must not re-hide what qualified naming exposed. `elementary_cycles` (the raw-node check that
/// test itself uses) is untouched and still passes on its own; this control additionally checks
/// that `subtree_cycles` -- the new, now-production mechanism -- reports the same pair, since two
/// leaf-level siblings with no descendants of their own is the degenerate case where subtree
/// cycles and raw-node cycles coincide.
#[test]
fn subtree_control4_a_cycle_inside_one_former_top_level_module_is_still_visible() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod parent;\n");
    write_module(root, "parent.rs", "mod child_a;\nmod child_b;\n");
    write_module(
        root,
        "parent/child_a.rs",
        "pub fn a() { crate::parent::child_b::b(); }\n",
    );
    write_module(
        root,
        "parent/child_b.rs",
        "pub fn b() { crate::parent::child_a::a(); }\n",
    );
    let graph = build(root).expect("graph builds");
    let cycles = graph.subtree_cycles();
    assert!(
        cycles.contains(&("parent::child_a".to_owned(), "parent::child_b".to_owned())),
        "{cycles:?}"
    );
    assert!(
        cycles.contains(&("parent::child_b".to_owned(), "parent::child_a".to_owned())),
        "{cycles:?}"
    );
}

/// Subtree control 5: a genuinely acyclic pair -- one-directional dependency between two
/// subtrees, at depth -- reports nothing, at any depth on either side.
#[test]
fn subtree_control5_a_one_directional_dependency_reports_nothing() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod x;\nmod y;\n");
    write_module(root, "x.rs", "mod inner;\n");
    write_module(
        root,
        "x/inner.rs",
        "pub fn f() { crate::y::something(); }\n",
    );
    write_module(root, "y.rs", "mod inner;\n");
    write_module(root, "y/inner.rs", "");
    let graph = build(root).expect("graph builds");
    assert!(
        graph.subtree_cycles().is_empty(),
        "a one-directional dependency must never be reported: {:?}",
        graph.subtree_cycles()
    );
}

// RFC 131 §6c.5 -- generalizing subtree cycles from pairs to SCCs. Controls 1-5, named after
// `subtree-scc-generalisation-handoff-v1.md` §4. `74e6edc2`'s own controls above (prefixed
// `subtree_control`) are untouched (§5: "do not reopen node identity, resolution, grouped
// imports, subtree_depends's rule-4 guard, or the hub computation").

/// SCC control 1 (the round's whole point): a 3-node subtree cycle -- `A -> B -> C -> A`, no
/// mutual 2-node pair anywhere in it -- is reported as one 3-member component, not missed the way
/// `74e6edc2`'s pairwise-only mechanism would (rule 2 was explicitly two-variable and could not
/// express this).
#[test]
fn scc_control1_a_three_node_cycle_is_reported() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod a;\nmod b;\nmod c;\n");
    write_module(root, "a.rs", "pub fn f() { crate::b::g(); }\n");
    write_module(root, "b.rs", "pub fn g() { crate::c::h(); }\n");
    write_module(root, "c.rs", "pub fn h() { crate::a::f(); }\n");
    let graph = build(root).expect("graph builds");
    let cycles: BTreeSet<(String, String)> = graph.subtree_cycles().into_iter().collect();
    for (from, to) in [("a", "b"), ("b", "c"), ("c", "a")] {
        assert!(
            cycles.contains(&(from.to_owned(), to.to_owned())),
            "expected {from} -> {to} among {cycles:?}"
        );
    }
    // No two of the three form a 2-member component on their own: neither direction of any
    // "reverse" pair (b->a, c->b, a->c) exists -- this is a genuine 3-cycle, not three separate
    // mutual pairs coincidentally sharing members.
    for (from, to) in [("b", "a"), ("c", "b"), ("a", "c")] {
        assert!(
            !cycles.contains(&(from.to_owned(), to.to_owned())),
            "{from} -> {to} must not exist -- this is a one-way 3-cycle, not mutual pairs: \
             {cycles:?}"
        );
    }
}

/// SCC control 2 (perturbed below): the four pairs `74e6edc2` already found still report
/// identically -- a regression guard against the real repository, not a synthetic case, since
/// these are the only findings this arc has independently confirmed by hand so far.
#[test]
fn scc_control2_the_four_current_pairs_still_report_identically() {
    // RFC 131 §6d.2: `active`/`worktree_patch` grouped under `commit_boundary` -- the pair
    // relationships are unchanged, only two of the eight edges' node names moved.
    let graph = build(&store_src_root()).expect("graph builds");
    let cycles: BTreeSet<(String, String)> = graph.subtree_cycles().into_iter().collect();
    for (from, to) in [
        ("commit_boundary::active", "refs"),
        ("refs", "commit_boundary::active"),
        ("commit_boundary::active", "commit_boundary::worktree_patch"),
        ("commit_boundary::worktree_patch", "commit_boundary::active"),
        ("refs", "trust"),
        ("trust", "refs"),
        ("lifecycle_cache::replay", "patch_replay"),
        ("patch_replay", "lifecycle_cache::replay"),
    ] {
        assert!(
            cycles.contains(&(from.to_owned(), to.to_owned())),
            "expected {from} -> {to} among {cycles:?}"
        );
    }
    // "Reports identically" also means *not diluted* -- a `contains`-only check on the four known
    // pairs would stay green even if an implementation lumped the whole graph into one blob and
    // reported hundreds of extra edges alongside them (exactly the failure mode this control's own
    // perturbation targets). `show` and `text_span` have zero raw `crate::` references to/from
    // `refs` in either direction (checked directly); their presence here would mean something well
    // outside the known six-module family got swept in.
    for (from, to) in [
        ("show", "refs"),
        ("refs", "show"),
        ("text_span", "refs"),
        ("refs", "text_span"),
        ("show", "text_span"),
        ("text_span", "show"),
    ] {
        assert!(
            !cycles.contains(&(from.to_owned(), to.to_owned())),
            "{from} -> {to} must not be reported -- it is unrelated to the known family: \
             {cycles:?}"
        );
    }
}

/// SCC control 3: smallest granularity survives at N>2 -- a 3-node cycle where one member's real
/// participation is entirely through its own child, both directions. `a.rs` itself writes nothing;
/// only `a::inner` writes `crate::b`, and `c` writes back specifically to `crate::a::inner` (not
/// bare `crate::a`) -- so the minimal representative must be `a::inner`, not `a`.
#[test]
fn scc_control3_smallest_granularity_survives_at_more_than_two_members() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod a;\nmod b;\nmod c;\n");
    write_module(root, "a.rs", "mod inner;\n");
    write_module(root, "a/inner.rs", "pub fn f() { crate::b::g(); }\n");
    write_module(root, "b.rs", "pub fn g() { crate::c::h(); }\n");
    write_module(root, "c.rs", "pub fn h() { crate::a::inner::f(); }\n");
    let graph = build(root).expect("graph builds");
    let cycles: BTreeSet<(String, String)> = graph.subtree_cycles().into_iter().collect();
    assert!(
        cycles.contains(&("a::inner".to_owned(), "b".to_owned())),
        "expected a::inner -> b (the child, not the parent) among {cycles:?}"
    );
    assert!(
        cycles.contains(&("c".to_owned(), "a::inner".to_owned())),
        "expected c -> a::inner (the child, not the parent) among {cycles:?}"
    );
    assert!(
        !cycles.iter().any(|(from, to)| from == "a" || to == "a"),
        "the bare parent `a` must not appear -- only `a::inner` is minimal: {cycles:?}"
    );
}

/// SCC control 4: rule 4 (ancestor/descendant contributes nothing) still holds, unchanged --
/// `74e6edc2`'s own two control-3 variants (synthetic and real-repository) are untouched by this
/// round's diff and still pass on their own; this is a direct pointer to them, not a duplicate.
/// See `subtree_control3_a_child_referencing_its_own_parent_is_not_a_cycle` and
/// `subtree_control3_no_reported_pair_is_ancestor_or_descendant_in_the_real_repository` above.
#[test]
fn scc_control4_rule_4_still_holds_see_subtree_control3_variants() {
    let graph = build(&store_src_root()).expect("graph builds");
    for (from, to) in graph.subtree_cycles() {
        assert!(
            !from.starts_with(&format!("{to}::")) && !to.starts_with(&format!("{from}::")),
            "{from} and {to} are ancestor/descendant -- must never be reported as a cycle"
        );
    }
}

/// SCC control 5: a DAG of subtrees, at any depth and any width, reports nothing -- generalizing
/// `subtree_control5_a_one_directional_dependency_reports_nothing` from two subtrees to four in a
/// diamond shape (`a -> b -> d`, `a -> c -> d`, no edge back anywhere).
#[test]
fn scc_control5_a_dag_of_subtrees_reports_nothing() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    write_module(root, "lib.rs", "mod a;\nmod b;\nmod c;\nmod d;\n");
    write_module(
        root,
        "a.rs",
        "pub fn f() { crate::b::g(); crate::c::h(); }\n",
    );
    write_module(root, "b.rs", "pub fn g() { crate::d::i(); }\n");
    write_module(root, "c.rs", "pub fn h() { crate::d::i(); }\n");
    write_module(root, "d.rs", "pub fn i() {}\n");
    let graph = build(root).expect("graph builds");
    assert!(
        graph.subtree_cycles().is_empty(),
        "a DAG must never be reported: {:?}",
        graph.subtree_cycles()
    );
}

/// 0.59.0 H2d: `mod` inside a longer word is not a module declaration. The text `chmod u+wx` (in a message) read as `mod u` and the walk went looking for `u.rs`.
/// **Red control:** without the left-boundary check in `find_mod_declarations`, the walk fails on the missing `u.rs`.
#[test]
fn a_mod_inside_a_longer_word_is_not_a_declaration() {
    let root = std::env::temp_dir().join(format!("graph-chmod-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    write_module(
        &root,
        "lib.rs",
        "pub fn hint() -> &'static str { \"fix it with `chmod u+wx dir`\" }\npub mod real;\n",
    );
    write_module(&root, "real.rs", "pub fn x() {}\n");
    let modules = walk_root_for_tests(&root).expect("the walk does not look for a module `u`");
    assert!(modules.contains("real"), "{modules:?}");
    assert!(!modules.contains("u"), "{modules:?}");
    let _ = std::fs::remove_dir_all(&root);
}
