//! `prikk sync` — RFC 116's negotiation loop, driven from the command line (stage 4 handoff).
//!
//! **No network. No socket. No new dependency.** Every subcommand reads and writes local files
//! only; the file moves between repositories by whatever channel the operator already has (RFC
//! 116 ruling 2). **Every input file is untrusted** -- it arrived by a channel prikk knows nothing
//! about, and each subcommand's own library call is what refuses a bad one. This module adds no
//! parsing or bound-checking of its own beyond argument handling and file I/O.
//!
//! Modelled directly on `bundle.rs`: one dispatcher, one function per subcommand, the same
//! argument-parsing idiom, the same "print counts, then note what to do next" reporting style.
//!
//! The full loop, across two repositories A (has new content) and B (wants it):
//! `A: sync summary` → `B: sync compare` → `B: sync have` → `A: sync build` → `B: sync accept` →
//! `B: sync pending` (optional, observational) → `B: sync seal`. RFC 117 stage 3 adds a tag-adoption
//! side loop after `accept`, independent of sealing: `B: sync tags` (observational) →
//! `B: sync adopt-tag <name>` (explicit, receiver-signed).
//!
//! **Claim ids move by file, like every other step (RFC 116 stage 5 §2).** `sync accept` can
//! write them to `--claims-out <file>`; `sync seal <ref> --claims <file>` reads them back,
//! orders them with [`prikk_store::order_claims_for_sealing`] (parent blocks before children,
//! derived from the claims' own signed `parent_block_ids` -- never from the file's own order or
//! from id order), and seals each in turn, stopping at the first failure and reporting exactly how
//! far it got (§3: no rollback -- each seal is an independent, legitimate act under the receiver's
//! own key). `sync seal <ref> --claim <id>` still exists for the single-claim case.
//!
//! **Received tags move by no file at all (RFC 117 stage 3 §4).** Unlike claims, "which tags has
//! this repository received" needs no channel of its own: [`prikk_store::received_tag_ids`] derives
//! it fresh from the local object store every time (module doc there), so `sync tags`/
//! `sync adopt-tag <name>` take no `--tags-out`/`--tags <file>` pair -- there is nothing to hand
//! back and forth between two invocations on the *same* repository.
//!
//! **All four writes to a user-supplied output path go through `crate::durable_output`, not
//! `std::fs::write`** (DC-44 increment 2's own report surfaced this; `sync-output-durability-
//! handoff-v1.md`). Only two of the four also refuse an existing destination: `sync build`'s
//! artifact and `sync accept --claims-out`'s claim-id file are each the one durable record of an
//! otherwise-expensive or otherwise-unrecoverable step, so both take `--force` with `bundle
//! export`'s own meaning (§3.1 there: proceed past a safety stop). `sync summary` and `sync have`
//! write a derived, freely-regenerable view of local state that a normal loop iteration expects to
//! overwrite on every run, so neither gates on `--force` at all -- gating them would make
//! `--force` mean "do the ordinary thing" in two places and "override a real safety stop" in the
//! other two, which is worse than a flag that simply does not exist for some commands. Both still
//! get the atomic, durable write; only the collision policy differs.

use std::path::PathBuf;

use prikk_object::ObjectId;
use prikk_store::{
    AcceptOptions, ActiveLock, ClaimSignatureVerification, CurrentBranchMaterializeReport,
    DEFAULT_ACTIVE_NAME, DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_BYTES,
    DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_COUNT, DEFAULT_EXCHANGE_ARTIFACT_MAX_TOTAL_BYTES,
    DEFAULT_SYNC_SUMMARY_MAX_REF_COUNT, DEFAULT_SYNC_SUMMARY_MAX_TOTAL_BYTES, ObjectReadSnapshot,
    ReceivedTagResolution, RefStore, SealBatchPlan, SealFromAcceptedOutcome, SyncArtifactOutcome,
    TagSignatureVerification, Wal, abandon_unpublished_materialization,
    accept_exchange_artifact_streaming, adopt_tag, build_have_list, build_sync_artifact,
    build_sync_summary, compare_sync_summary, decode_sync_summary, ensure_worktree_replay_verified,
    list_received_tags, mark_current_branch_switch_pending, materialize_after_publish,
    order_claims_for_sealing, patch_ids_pending, pending_patches_with_claims,
    require_nothing_in_the_way_for_seal_batch, require_worktree_clean_and_capture,
    seal_from_accepted_claim_in_batch, validate_local_branch_ref,
};

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::stdout::println;

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::bounded_read::{
    SizeBound, open_bundle_source, read_bounded_file, render_incoming_error,
};
use crate::commands::CliError;
use crate::config::resolve_max_object_bytes;
use crate::maintainer_signer_from_env;

/// Dispatch `prikk sync [summary|compare|have|build|accept|pending|seal|tags|adopt-tag]`.
pub fn run_sync(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut iter = args.into_iter();
    match iter.next().as_deref() {
        Some("summary") => run_summary(root, iter.collect()),
        Some("compare") => run_compare(root, iter.collect()),
        Some("have") => run_have(root, iter.collect()),
        Some("build") => run_build(root, iter.collect()),
        Some("accept") => run_accept(root, iter.collect()),
        Some("pending") => run_pending(root, iter.collect()),
        Some("seal") => run_seal(root, iter.collect()),
        Some("unaccept") => crate::sync_unaccept::run_unaccept(root, iter.collect()),
        Some("tags") => run_tags(root, iter.collect()),
        Some("adopt-tag") => run_adopt_tag(root, iter.collect()),
        Some(other) => Err(CliError::Usage(format!(
            "unknown sync subcommand: {other} (expected summary, compare, have, build, accept, \
             pending, seal, unaccept, tags, or adopt-tag)"
        ))),
        None => Err(CliError::Usage(
            "sync requires a subcommand: summary, compare, have, build, accept, pending, seal, \
             unaccept, tags, or adopt-tag"
                .to_string(),
        )),
    }
}

fn run_summary(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_output_args(args, "sync summary")?;
    let layout = crate::open_repository(root)?;
    let bytes = build_sync_summary(&layout).map_err(CliError::from)?;
    let entries = decode_sync_summary(
        &bytes,
        DEFAULT_SYNC_SUMMARY_MAX_TOTAL_BYTES,
        DEFAULT_SYNC_SUMMARY_MAX_REF_COUNT,
    )
    .map_err(CliError::from)?;
    crate::durable_output::write_new_file_durably(&parsed.output, &bytes)?;
    println!("refs: {}", entries.len());
    println!("wrote {}", parsed.output.display());
    Ok(())
}

fn run_compare(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_summary_input_args(args, "sync compare")?;
    let layout = crate::open_repository(root)?;
    let total_bound = SizeBound::from_env(
        "PRIKK_SYNC_SUMMARY_MAX_BYTES",
        DEFAULT_SYNC_SUMMARY_MAX_TOTAL_BYTES,
    )?;
    // RFC 158 Stage A §1: refused before a byte is read, on the open handle's own metadata.
    let bytes = read_bounded_file("sync summary", &parsed.summary, &total_bound)?;
    let max_ref_count = parse_limit_env(
        "PRIKK_SYNC_SUMMARY_MAX_REFS",
        DEFAULT_SYNC_SUMMARY_MAX_REF_COUNT,
    )?;
    let remote = decode_sync_summary(
        &bytes,
        usize::try_from(total_bound.bytes).unwrap_or(usize::MAX),
        max_ref_count,
    )
    .map_err(CliError::from)?;
    let comparisons = compare_sync_summary(&layout, &remote).map_err(CliError::from)?;
    for comparison in &comparisons {
        println!("{} {}", comparison.ref_name, comparison.state.as_str());
    }
    println!("refs compared: {}", comparisons.len());
    Ok(())
}

fn run_have(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_ref_and_output_args(args, "sync have")?;
    let layout = crate::open_repository(root)?;
    let bytes = build_have_list(&layout, &parsed.ref_name).map_err(CliError::from)?;
    crate::durable_output::write_new_file_durably(&parsed.output, &bytes)?;
    println!("have-list for {}", parsed.ref_name);
    println!("wrote {}", parsed.output.display());
    Ok(())
}

fn run_build(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_build_args(args)?;
    let layout = crate::open_repository(root)?;
    // RFC 158 Stage A §1: refused before a byte is read. The have-list bound is fixed, "a
    // constant, no variable" (handoff's own Why section) -- `build_sync_artifact` below still
    // enforces it too, via `DEFAULT_HAVE_LIST_MAX_TOTAL_BYTES`, unconditionally.
    let have_list_bytes = read_bounded_file(
        "have-list",
        &parsed.have,
        &SizeBound::fixed(
            prikk_store::DEFAULT_HAVE_LIST_MAX_TOTAL_BYTES,
            "a have-list",
        ),
    )?;
    let signer = maintainer_signer_from_env()?;
    let outcome = build_sync_artifact(&layout, &parsed.ref_name, &have_list_bytes, &signer)
        .map_err(CliError::from)?;
    match outcome {
        SyncArtifactOutcome::AlreadyInSync { ref_name } => {
            println!("{ref_name} is already in sync -- no artifact written");
        }
        SyncArtifactOutcome::Artifact { report, bytes } => {
            // The collision check sits here, not before `open_repository` like `bundle export`'s
            // own (handoff §3.3): whether this call writes anything at all depends on `outcome`,
            // which is only known after the delta is computed. Checking any earlier would refuse
            // an `AlreadyInSync` run over a pre-existing file it was never going to touch.
            if !parsed.force && crate::durable_output::destination_exists(&parsed.output) {
                return Err(format!(
                    "refusing to overwrite existing file at {} (pass --force to overwrite it \
                     intentionally)",
                    parsed.output.display()
                )
                .into());
            }
            crate::durable_output::write_new_file_durably(&parsed.output, &bytes)?;
            println!("built sync artifact for {}", report.ref_name);
            println!("delta patches: {}", report.delta_patch_count);
            println!("claims: {}", report.claim_count);
            println!("tags: {}", report.tag_count);
            println!(
                "blobs: {} | author key material: {}",
                report.export_report.blob_count, report.export_report.author_key_count
            );
            println!("wrote {}", parsed.output.display());
            // RFC 116 stage 7 handoff, Part B: prikk guarantees integrity and authenticity, never
            // secrecy -- this file now exists on disk with repository content in the clear. Once,
            // on the command that creates the exposure; no prompt and no flag to silence it, both
            // of which would defeat the point.
            println!(
                "note: this artifact contains repository content in the clear -- prikk does not \
                 encrypt it; move it only over a channel you trust"
            );
        }
    }
    Ok(())
}

fn run_accept(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_accept_args(args)?;
    // Checked before `open_repository`, and therefore before `accept_exchange_artifact` writes
    // any object -- unlike `sync build`, accepting is a real repository mutation (handoff §3.3),
    // so refusing here means a doomed `--claims-out` write never lets that mutation happen at all.
    if let Some(claims_out) = &parsed.claims_out {
        if !parsed.force && crate::durable_output::destination_exists(claims_out) {
            return Err(format!(
                "refusing to overwrite existing file at {} (pass --force to overwrite it \
                 intentionally)",
                claims_out.display()
            )
            .into());
        }
    }
    let layout = crate::open_repository(root)?;
    // RFC 158 Stage A §1: refused before a byte is read, on the open handle's own metadata. 0.58.0 P3: a regular file stays an open,
    // seekable handle and is read twice, a frame at a time (never held whole); a non-regular input (a FIFO) is buffered once under the same
    // bound, because it cannot be read twice.
    let mut source = open_bundle_source(
        "sync exchange artifact",
        &parsed.input,
        &SizeBound::from_env(
            "PRIKK_EXCHANGE_MAX_BYTES",
            DEFAULT_EXCHANGE_ARTIFACT_MAX_TOTAL_BYTES,
        )?,
    )?;
    let object_bound = resolve_max_object_bytes(
        parsed.max_object_bytes,
        Some(&layout),
        DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_BYTES,
    )?;
    let options = accept_options(&object_bound)?;
    // A refusal that names its own id keeps it, as the importers' do; any other error is its text.
    let report = accept_exchange_artifact_streaming(&layout, &mut source, &options).map_err(
        |err| match err {
            prikk_error::PrikkError::Refusal {
                kind: prikk_error::RefusalKind::Named { .. },
                ..
            } => CliError::from(err),
            err => render_incoming_error(err, &object_bound),
        },
    )?;
    if parsed.format_json {
        // 0.60.0 J-3a: the claim ids file is still written, and the one document says where.
        if let Some(claims_out) = &parsed.claims_out {
            let mut content = String::new();
            for (claim_id, _) in &report.claim_signature_outcomes {
                content.push_str(&claim_id.to_string());
                content.push('\n');
            }
            crate::durable_output::write_new_file_durably(claims_out, content.as_bytes())?;
        }
        crate::output::print_sync_accept_json(&report, parsed.claims_out.as_deref());
        return Ok(());
    }
    println!("accepted sync artifact");
    println!("patches: {}", report.patch_count);
    println!("blobs: {}", report.blob_count);
    println!("claims: {}", report.claim_count);
    println!("tags: {}", report.tag_count);
    println!("new objects: {}", report.written_object_count);
    // 0.72.0 (format 12): work that `prikk sync unaccept` took back and this artifact carries again is accepted again -- said also when no object is new.
    if !report.brought_back_claims.is_empty() {
        println!(
            "accepted again: {} claim(s) that `prikk sync unaccept` took back are pending again{}",
            report.brought_back_claims.len(),
            if report.written_object_count == 0 {
                " (nothing in this artifact was new: the work was held already, and an artifact that carries it is what brings it back)"
            } else {
                ""
            }
        );
    }
    // RFC 156: shown only when it happened, so an ordinary import reads exactly as before.
    if report.merged_object_count > 0 {
        println!("objects gaining signatures: {}", report.merged_object_count);
    }
    for dropped in &report.dropped_signatures {
        println!(
            "signature not stored: {:?} {} on {} {} -- {}",
            dropped.signer_role,
            dropped.key_id,
            dropped.object_type,
            dropped.object_id,
            dropped.reason.describe()
        );
    }
    println!(
        "author key material: {} recorded (continuity only, not a trust decision)",
        report.recorded_author_key_count
    );
    // Load-bearing output (handoff §3): this is the only way an operator learns what to pass to
    // `sync seal`. Print `Unverifiable` outcomes plainly -- the operator must be able to see they
    // are about to seal on an unattributed order (D6 §11.6), not have it hidden behind a summary.
    for (claim_id, outcome) in &report.claim_signature_outcomes {
        match outcome {
            ClaimSignatureVerification::Sound { key_id } => {
                println!("  claim {claim_id}: Sound ({key_id})");
            }
            ClaimSignatureVerification::Unverifiable { key_id } => {
                println!(
                    "  claim {claim_id}: Unverifiable ({key_id} not adopted here -- its order is \
                     unattributed)"
                );
            }
        }
    }
    // RFC 117 stage 3 §3: a received tag's signature outcome is reported, never gating -- the same
    // treatment claims get above. Adoption (`sync adopt-tag`) is a wholly separate, later act; this
    // print is purely observational, the same role the claim print has before `sync seal`.
    for (tag_id, outcome) in &report.tag_signature_outcomes {
        match outcome {
            TagSignatureVerification::Sound { key_id } => {
                println!("  tag {tag_id}: Sound ({key_id})");
            }
            TagSignatureVerification::Unverifiable { key_id } => {
                println!("  tag {tag_id}: Unverifiable ({key_id} not adopted here)");
            }
        }
    }
    // §2: claim ids move by file, the same as every other step in this loop -- not by
    // string-splitting stdout, the one exception that inconsistency existed for no reason.
    if let Some(claims_out) = &parsed.claims_out {
        let mut content = String::new();
        for (claim_id, _) in &report.claim_signature_outcomes {
            content.push_str(&claim_id.to_string());
            content.push('\n');
        }
        crate::durable_output::write_new_file_durably(claims_out, content.as_bytes())?;
        println!("wrote claim ids to {}", claims_out.display());
    }
    if report.written_object_count > 0 {
        println!(
            "what it brought is in this repository's store from now on, sealed or not, and no command removes it: `prikk sync pending` lists what is accepted and not yet sealed, and `prikk archive export` leaves out of a copy what nothing reaches"
        );
    }
    // 0.72.0 (format 12): **what this artifact carried and is pending here, under a key this repository retired, is said where a person decides** (the JSON and `show <patch>` have it per patch).
    let carried_retired: std::collections::BTreeSet<prikk_object::ObjectId> = report
        .author_signature_outcomes
        .iter()
        .filter(|(_, accepted)| accepted.retired)
        .map(|(patch_id, _)| *patch_id)
        .collect();
    if !carried_retired.is_empty() {
        print_retired_author_lines(&layout, Some(&carried_retired))?;
    }
    Ok(())
}

/// 0.72.0 (format 12): one line, not indented, for each retired AUTHOR key that has pending work (`only`: the patches an artifact carried, else every pending patch), and **nothing when there is none**.
/// The counts come from the function `archive export` uses.
fn print_retired_author_lines(
    layout: &prikk_store::RepositoryLayout,
    only: Option<&std::collections::BTreeSet<prikk_object::ObjectId>>,
) -> std::result::Result<(), CliError> {
    let per_key = prikk_store::pending_patches_under_retired_authors_among(layout, only)
        .map_err(CliError::from)?;
    for (key_id, count) in per_key {
        println!(
            "retired author key: {count} of these patch(es) are under {key_id}: `prikk sync pending --format json` names them, and `prikk sync unaccept <patch-id>...` takes them back"
        );
    }
    Ok(())
}

/// `prikk sync pending` -- pending here means held, named by a held recognition claim, and named
/// by no held Block (0.56.0 step 3g, design review v2's A1 ruling, option (iv) -- see
/// `patch_ids_pending`'s own doc for why this is not the same query `seal_from_accepted_claim`
/// uses, and for why a claimless patch no longer appears at all).
///
/// **The planeter commitment: this text form's own shape never changes** (header, then one id per
/// line, in patch-id order) -- only the membership does. `patch_ids_pending` already returns
/// ascending patch-id order (a `BTreeSet`'s own iteration), but this sorts explicitly anyway,
/// right before printing, so a future change to that function's own internals can never silently
/// leak a different order into this observable format.
fn run_pending(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let format_json = parse_pending_args(args)?;
    let layout = crate::open_repository(root)?;
    if format_json {
        let entries = pending_patches_with_claims(&layout).map_err(CliError::from)?;
        let taken_back = prikk_store::patch_ids_taken_back(&layout).map_err(CliError::from)?;
        crate::output::print_sync_pending_json(
            &entries,
            &taken_back,
            prikk_store::unaccepted_log_incomplete_end_bytes(&layout),
        );
        return Ok(());
    }
    let mut patch_ids = patch_ids_pending(&layout).map_err(CliError::from)?;
    patch_ids.sort_unstable();
    println!("pending (accepted, unsealed) patches: {}", patch_ids.len());
    // RFC 172 §9, Amendment 2: the header, then exactly one patch id per line. The author key a patch names is in `sync pending --format json` (`patches[].author`)
    // and in `show <patch>`; **never on these lines** (planeter diffs this list around a `sync accept`).
    for patch_id in &patch_ids {
        println!("  {patch_id}");
    }
    // 0.72.0 (format 12): **one more line, not indented, and only when something was taken back** (`prikk sync unaccept`); the header and the id lines above never change.
    let taken_back = prikk_store::patch_ids_taken_back(&layout).map_err(CliError::from)?;
    if !taken_back.is_empty() {
        println!(
            "taken back here: {} patch(es), held and no longer accepted (`prikk sync accept` of an artifact that carries them brings them back, the same one or a later one from the same branch; `--format json` lists them)",
            taken_back.len()
        );
    }
    // 0.73.0: **a log that ends in an incomplete record is said here**, in a line that is not indented: the last `sync unaccept` or `sync accept` may not have been done. The header and the id lines above never change.
    let incomplete_end = prikk_store::unaccepted_log_incomplete_end_bytes(&layout);
    if incomplete_end != 0 {
        println!(
            "note: {}",
            prikk_store::unaccepted_log_incomplete_end_note(incomplete_end)
        );
    }
    // 0.72.0 (format 12): and one more for each retired AUTHOR key that has work in this list -- a person who seals decides, so they are told here too.
    print_retired_author_lines(&layout, None)?;
    Ok(())
}

fn parse_pending_args(args: Vec<String>) -> std::result::Result<bool, CliError> {
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "sync pending --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "sync pending --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("sync pending", other)),
        }
    }
    Ok(format_json)
}

/// `prikk sync tags` -- list received tags with their name, live signature outcome, and current
/// resolution state (RFC 117 stage 3 §4). Purely observational; takes no input file (module doc).
fn run_tags(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    require_no_args(args, "sync tags")?;
    let layout = crate::open_repository(root)?;
    let summaries = list_received_tags(&layout).map_err(CliError::from)?;
    if summaries.is_empty() {
        println!("no received tags");
        return Ok(());
    }
    println!("received tags: {}", summaries.len());
    for summary in &summaries {
        println!("{} ({})", summary.name, summary.tag_id);
        match &summary.signature_outcome {
            TagSignatureVerification::Sound { key_id } => {
                println!("  signature: Sound ({key_id})");
            }
            TagSignatureVerification::Unverifiable { key_id } => {
                println!("  signature: Unverifiable ({key_id} not adopted here)");
            }
        }
        match &summary.resolution {
            ReceivedTagResolution::Resolved(block_id) => {
                println!("  resolution: Resolved {block_id}");
            }
            ReceivedTagResolution::NotHeld => {
                println!(
                    "  resolution: NotHeld ({}; nothing is damaged: {})",
                    prikk_store::TAG_HISTORY_NOT_HERE,
                    prikk_store::TAG_HISTORY_WAY
                );
            }
            ReceivedTagResolution::Ambiguous { detail } => {
                println!("  resolution: Ambiguous -- {detail}");
            }
        }
    }
    Ok(())
}

/// `prikk sync adopt-tag <name>` -- resolve the one received tag named `<name>` to a local block and
/// create a **local**, receiver-signed tag naming it (RFC 117 T4; `tag_travel::adopt_tag`). Refuses
/// on `NotHeld`, on ambiguity (either T2's patch-set ambiguity or two received tags sharing a name),
/// or if a local tag by that name already exists.
fn run_adopt_tag(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut iter = args.into_iter();
    let Some(name) = iter.next() else {
        return Err(CliError::Usage(
            "sync adopt-tag requires tags/<name>, as `prikk sync tags` lists the received tag"
                .to_string(),
        ));
    };
    if name.starts_with("--") {
        return Err(CliError::Usage(
            "sync adopt-tag requires tags/<name> before any flags".to_string(),
        ));
    }
    require_no_args(iter.collect(), "sync adopt-tag")?;

    let layout = crate::open_repository(root)?;
    let signer = maintainer_signer_from_env()?;
    let created = adopt_tag(&layout, &name, &signer).map_err(CliError::from)?;
    println!("adopted tag {name}");
    println!("tag object: {}", created.tag_object_id);
    println!("RefState: {}", created.ref_state_id);
    Ok(())
}

/// 0.56.0 step W3c-4 (R3 for `sync seal`): a `--claim <id>` call is treated as a batch of exactly
/// one claim, not a separate code path from `--claims <file>` -- the clean-worktree guarantee this
/// round adds belongs to the producer ("sealing onto the current branch"), not to one of its two
/// argument shapes, and `ordered.len() == 1` is simply the degenerate case of the same orchestration.
fn run_seal(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_seal_args(args)?;
    let layout = crate::open_repository(root)?;
    let signer = maintainer_signer_from_env()?;
    let canonical_ref = validate_local_branch_ref(&parsed.ref_name).map_err(CliError::from)?;

    let ordered: Vec<ObjectId> = match parsed.claims {
        SealClaims::Single(claim_id) => vec![claim_id],
        SealClaims::Batch(claims_file) => {
            let content = std::fs::read_to_string(&claims_file).map_err(|err| {
                format!(
                    "failed to read claim ids from {}: {err}",
                    claims_file.display()
                )
            })?;
            let claim_ids: Vec<ObjectId> = content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|line| {
                    line.parse::<ObjectId>().map_err(|err| {
                        format!(
                            "{line:?} in {} is not a valid object id: {err}",
                            claims_file.display()
                        )
                    })
                })
                .collect::<std::result::Result<_, _>>()?;
            // §1: order by parent_block_ids, derived from signed data -- never by the file's own
            // input order or by id.
            let object_store = ObjectReadSnapshot::open(&layout).map_err(CliError::from)?;
            order_claims_for_sealing(&object_store, &claim_ids).map_err(CliError::from)?
        }
    };

    // W3c-4: one `ActiveLock`, held for every claim in `ordered` -- not re-acquired per claim, the
    // way the pre-round `seal_from_accepted_claim` call did it, since the clean check (below) must
    // run under this same lock before any claim's first write, and nothing else may write the
    // active WAL or worktree until this whole batch (including its materialize step) is done.
    let _active_lock =
        ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME).map_err(CliError::from)?;
    // RFC 136 §10.3b.3: the derivation gate, before any write -- unconditionally, the same
    // placement `execute_merge`/`branch_switch.rs` already give it, and the same placement
    // `seal_from_accepted_claim` itself gave it before this round. This must run *before* the R3
    // clean check just below: that check's own refusal (an ordinary "not clean against
    // <ref>") is a different, less specific diagnosis than "the worktree was never
    // replay-verified after an interrupted materialization," and this round's own batch
    // orchestration must not let the newer, narrower check mask the older, more fundamental one
    // (confirmed by `rfc136_derivation_gate.rs`'s own "every gated command" sweep).
    ensure_worktree_replay_verified(&layout).map_err(CliError::from)?;
    // RFC 164 Rule D: `canonical_ref`'s own pointer-index tail check, unconditionally and before
    // the R3 clean check and marker below -- `seal_from_accepted_claim_impl`'s own per-claim call
    // re-checks this too (unchanged from before this round), but that call happens only *inside*
    // the loop, after this function would otherwise already have set the marker; measured
    // (`rfc164_rule_d_refuse_before_first_write.rs::sync_seal_refuses_on_every_pointer_index_fault_before_any_write`):
    // a damaged pointer index left the marker set after a refusal that promises nothing under
    // `.prikk/` changes. One check here, for the whole batch, since the pointer index cannot
    // change between claims until the first publish, under this same held lock.
    RefStore::new(layout.clone())
        .ensure_pointer_index_has_no_tail(&canonical_ref)
        .map_err(CliError::from)?;

    // 0.57.0 step 0a: refuse the whole batch, before anything is marked or written, at the first
    // claim that builds on a block `canonical_ref`'s history does not reach (an unborn ref, another
    // line, or a ref behind the parent). Judged claim by claim against the ref's own history, each
    // claim's patches joining it for the claims after: a complete chain sealed in order passes.
    //
    // 0.58.0 S3: the batch reads the stored claims and the ref's history once (`SealBatchPlan::open`), and this check, the fold below and
    // every per-claim check in the loop read those sets, not the containers again.
    let mut plan =
        SealBatchPlan::open(&layout, &canonical_ref, &ordered).map_err(CliError::from)?;
    if let Err(not_reached) = plan.require_parents_reached(&layout, &ordered) {
        // 0.73.0: *taken back* is judged before *not reached*: a claim whose parent was taken back too is told what was done to it, not that its parent is out of reach.
        for claim_id in &ordered {
            prikk_store::refuse_a_taken_back_claim(&layout, *claim_id).map_err(CliError::from)?;
        }
        return Err(CliError::from(not_reached));
    }

    // 0.58.0 S2b: the batch is folded once, here, before anything is written -- the pre-batch state derived once, each claim's patches
    // applied to it in order. The in-the-way check below judges the state it ends in, and the loop seals each claim with the root it
    // produced; a claim it could not fold is sealed from disk, as before.
    //
    // 0.59.0 P5a1: the plan applies the batch once up front only when the in-the-way check below will run (the current branch): that pass's
    // only product is the state the check judges. The loop advances the plan's own running fold, one claim at a time.
    let current_branch = crate::current_branch::defaulted_current_branch(&layout);
    let judges_the_state =
        !ordered.is_empty() && current_branch.as_deref() == Some(canonical_ref.as_str());
    plan.fold(&layout, &ordered, judges_the_state);
    // 0.63.0 Series 3f K3: and onto a branch this worktree is not on, a batch must not move a ref whose stopped run is unfinished. Onto
    // the current branch, the producer's own check below judges the marker.
    if !ordered.is_empty() && !judges_the_state {
        prikk_store::refuse_while_a_stopped_run_names(&layout, &canonical_ref)
            .map_err(CliError::from)?;
    }

    // Steps 1-2: the clean check and the pre-write in-the-way check, once, before the first
    // claim's first write -- only when `canonical_ref` is the current branch, and only when there
    // is at least one claim to seal (an empty `--claims <file>` writes nothing regardless).
    let pending_materialization = if judges_the_state {
        let active_replay = Wal::for_layout(&layout, DEFAULT_ACTIVE_NAME)
            .replay()
            .map_err(CliError::from)?;
        let pending = require_worktree_clean_and_capture(
            &layout,
            &canonical_ref,
            &active_replay,
            &format!("sealing onto {canonical_ref}"),
        )
        .map_err(CliError::from)?;
        // The pre-write in-the-way check, against the batch's own simulated state as far as it
        // can be folded claim by claim -- see `require_nothing_in_the_way_for_seal_batch`'s own
        // doc (0.56.0 step W3c-4b) for why this replays by patch id, folded one claim at a
        // time, rather than by any claim's own (foreign, unresolvable here) block id.
        require_nothing_in_the_way_for_seal_batch(
            &layout,
            &pending,
            &plan,
            &format!("sealing onto {canonical_ref}"),
        )
        .map_err(CliError::from)?;
        // Step 2b: the marker, before the batch's first claim is sealed -- the earliest point
        // that can be this batch's first write (an `AlreadySealed` claim writes nothing, but it
        // costs nothing for the marker to be cleared again below, whether by the materialize
        // call, once something really publishes, or directly by
        // `abandon_unpublished_materialization` (0.56.0 step W3c-4b) when nothing ever does).
        mark_current_branch_switch_pending(&layout, &pending).map_err(CliError::from)?;
        Some(pending)
    } else {
        None
    };

    // Step 3 (unconditional, exactly as before this round): seal every claim in order, stopping at
    // the first failure and leaving every already-sealed claim sealed -- no rollback (§3).
    // `published_count` (0.56.0 step W3c-4b) counts only `Sealed` outcomes, not `AlreadySealed`
    // ones: an `AlreadySealed` claim moves the ref's tip nowhere, so it contributes nothing to
    // materialize either -- see Step 4 below.
    let mut batch_error: Option<String> = None;
    let mut published_count: usize = 0;
    // 0.73.0: what the branch reaches before this command, so that the line below counts what this command landed and nothing it held already.
    let retired_baseline = prikk_store::RetiredWorkBaseline::take(&layout);
    for &claim_id in &ordered {
        match seal_from_accepted_claim_in_batch(
            &layout,
            &_active_lock,
            &parsed.ref_name,
            claim_id,
            &signer,
            &mut plan,
        ) {
            Ok(outcome) => {
                if matches!(outcome, SealFromAcceptedOutcome::Sealed { .. }) {
                    published_count += 1;
                }
                print_seal_outcome(&outcome, claim_id);
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
            Err(err) => {
                // 0.73.0: where earlier claims of this command were sealed, the sentence says how many, and never *Nothing was written* (it was written, and stays)
                let said = after_some_were_sealed(&err.to_string(), published_count);
                println!("claim {claim_id}: FAILED: {said}");
                let _ = std::io::Write::flush(&mut std::io::stdout());
                batch_error = Some(said);
                break;
            }
        }
    }

    // 0.58.0 S6: the batch's replay-verified ids are written once, here, not once per sealed Block.
    plan.finish_records();

    // Step 4 (materialize once, after the last claim) and the mid-batch-failure rule: even when
    // `batch_error` is set, this still runs on whatever tip was really published, so the worktree
    // matches what is there -- and if this call itself fails too, the marker stays set, and the
    // combined message below names `branch switch <canonical_ref>` as the way out.
    //
    // 0.56.0 step W3c-4b: if the batch published nothing at all (the loop above never reached a
    // `Sealed` outcome -- every claim either refused outright or was `AlreadySealed`), there is no
    // new tip to replay and nothing to write: the worktree, already confirmed clean against the
    // pre-batch tip, is still exactly as correct as it was. Clear the marker directly, under the
    // still-held lock, print no "materialized into the worktree" line, and return the claim's own
    // error unchanged -- rather than calling `materialize_after_publish`, which on a genuinely
    // unborn current branch would have no tip at all to replay.
    //
    // 0.58.0 S2b (crash row 5): the exception is a run that publishes nothing because an earlier run already published everything and was
    // stopped before it wrote the worktree (the marker names this branch and the ref has a tip). Clearing the marker there would leave the
    // worktree behind the ref with nothing saying so; this run finishes the materialization instead, as `branch switch` would, and says so.
    if let Some(pending) = pending_materialization {
        let finishing_an_interrupted_run = published_count == 0
            && pending.was_interrupted()
            && RefStore::new(layout.clone())
                .read_current_ref_state_id(&canonical_ref)
                .ok()
                .flatten()
                .is_some();
        if finishing_an_interrupted_run {
            println!(
                "finishing the interrupted materialization of {canonical_ref}: an earlier run published it and was stopped before it wrote the worktree"
            );
        }
        if published_count == 0 && !finishing_an_interrupted_run {
            if let Err(abandon_err) = abandon_unpublished_materialization(&layout, pending) {
                return Err(match batch_error {
                    Some(claim_err) => format!(
                        "{claim_err}; additionally, clearing the worktree marker failed: \
                         {abandon_err} (nothing was ever sealed; run `prikk branch switch \
                         {canonical_ref}` to finish if the marker is still set)"
                    ),
                    None => abandon_err.to_string(),
                }
                .into());
            }
        } else {
            match materialize_after_publish(&layout, pending) {
                Ok(CurrentBranchMaterializeReport {
                    written_files,
                    unchanged_files,
                    deleted_files,
                    removed_temporaries,
                    anchor_fallback,
                    ..
                }) => {
                    crate::warn_anchor_fallbacks(anchor_fallback.iter());
                    crate::say_removed_temporaries(removed_temporaries);
                    println!(
                        "materialized into the worktree: files written: {written_files}, \
                         unchanged: {unchanged_files}, deleted: {deleted_files}",
                    );
                }
                Err(materialize_err) => {
                    return Err(match batch_error {
                        Some(claim_err) => format!(
                            "{claim_err}; additionally, materializing the published tip into the \
                             worktree failed: {materialize_err} (nothing more was sealed; the \
                             marker is still set)"
                        ),
                        None => materialize_err.to_string(),
                    }
                    .into());
                }
            }
        }
    }

    // 0.73.0: where sealing landed work under an AUTHOR key this repository retired, one line says so (as `sync accept` has)
    if published_count > 0 {
        for line in
            crate::trust_author::retired_work_lines(&layout, &canonical_ref, &retired_baseline)
        {
            println!("{line}");
        }
    }
    if let Some(claim_err) = batch_error {
        return Err(claim_err.into());
    }
    Ok(())
}

/// **A refusal in the middle of a batch, said truly** (0.73.0): the claim's own sentence ends *Nothing was written* (or *nothing was written*), which is true of it alone. Where `sealed` claims of the
/// command were sealed before it, the ending says how many, that they stay sealed, and that this claim and the rest were not.
fn after_some_were_sealed(message: &str, sealed: usize) -> String {
    if sealed == 0 {
        return message.to_string();
    }
    let trimmed = message.trim_end();
    let Some(kept) = ["Nothing was written", "nothing was written"]
        .iter()
        .find_map(|ending| trimmed.strip_suffix(ending))
    else {
        return message.to_string();
    };
    format!(
        "{}. {sealed} claim(s) of this command were sealed before it and stay sealed; this claim and the ones after it were not",
        kept.trim_end_matches([' ', '.', ',', '-'])
    )
}

fn print_seal_outcome(outcome: &SealFromAcceptedOutcome, claim_id: ObjectId) {
    match outcome {
        SealFromAcceptedOutcome::Sealed {
            ref_name,
            block_id,
            ref_state_id,
            patch_count,
            claim_signature_outcome,
        } => {
            println!("claim {claim_id}: sealed {patch_count} patch(es) into {ref_name}");
            println!("  block id: {block_id}");
            println!("  {ref_name} RefState: {ref_state_id}");
            match claim_signature_outcome {
                ClaimSignatureVerification::Sound { key_id } => {
                    println!("  claim signature: Sound ({key_id})");
                }
                ClaimSignatureVerification::Unverifiable { key_id } => {
                    println!("  claim signature: Unverifiable ({key_id} not adopted here)");
                }
            }
        }
        SealFromAcceptedOutcome::AlreadySealed { ref_name, .. } => {
            println!("claim {claim_id}: {ref_name} was already fully sealed -- no-op");
        }
    }
}

/// DC-86 (`PRIKK_EXCHANGE_MAX_OBJECTS`/`PRIKK_EXCHANGE_MAX_BYTES`, unchanged) plus the
/// already-resolved per-object bound (RFC 158 Stage A §3), the same split
/// `bundle.rs`'s own `bundle_import_options` keeps for `BundleImportOptions`.
fn accept_options(object_bound: &SizeBound) -> std::result::Result<AcceptOptions, CliError> {
    let max_object_count = parse_limit_env(
        "PRIKK_EXCHANGE_MAX_OBJECTS",
        DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_COUNT,
    )?;
    let max_total_bytes = parse_limit_env(
        "PRIKK_EXCHANGE_MAX_BYTES",
        DEFAULT_EXCHANGE_ARTIFACT_MAX_TOTAL_BYTES,
    )?;
    Ok(AcceptOptions::default_limits()
        .with_max_object_count(max_object_count)
        .with_max_total_bytes(max_total_bytes)
        .with_max_object_bytes(usize::try_from(object_bound.bytes).unwrap_or(usize::MAX)))
}

fn parse_limit_env(name: &str, default: usize) -> std::result::Result<usize, String> {
    let Ok(raw) = std::env::var(name) else {
        return Ok(default);
    };
    let trimmed = raw.trim();
    let value: usize = trimmed
        .parse()
        .map_err(|_| format!("{name} must be a positive integer, got {raw:?}"))?;
    if value == 0 {
        return Err(format!("{name} must be greater than zero, got 0"));
    }
    Ok(value)
}

struct OutputArgs {
    output: PathBuf,
}

fn parse_output_args(
    args: Vec<String>,
    command: &str,
) -> std::result::Result<OutputArgs, CliError> {
    let mut output = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--output" => {
                let value = flag_value(&mut iter, &format!("{command} --output"))?;
                output.set_once("--output", PathBuf::from(value))?;
            }
            other => return Err(unknown_argument(command, other)),
        }
    }
    let output = output.ok_or_else(|| CliError::Usage(format!("{command} requires --output")))?;
    Ok(OutputArgs { output })
}

struct SummaryInputArgs {
    summary: PathBuf,
}

fn parse_summary_input_args(
    args: Vec<String>,
    command: &str,
) -> std::result::Result<SummaryInputArgs, CliError> {
    let mut summary = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--summary" => {
                let value = flag_value(&mut iter, &format!("{command} --summary"))?;
                summary.set_once("--summary", PathBuf::from(value))?;
            }
            other => return Err(unknown_argument(command, other)),
        }
    }
    let summary =
        summary.ok_or_else(|| CliError::Usage(format!("{command} requires --summary")))?;
    Ok(SummaryInputArgs { summary })
}

struct AcceptArgs {
    input: PathBuf,
    claims_out: Option<PathBuf>,
    force: bool,
    max_object_bytes: Option<u64>,
    /// 0.60.0 J-3a: `--format json` (`sync-accept-v1`).
    format_json: bool,
}

fn parse_accept_args(args: Vec<String>) -> std::result::Result<AcceptArgs, CliError> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(CliError::Usage(
            "sync accept requires a file path".to_string(),
        ));
    };
    if input.starts_with("--") {
        return Err(CliError::Usage(
            "sync accept requires a file path before any flags".to_string(),
        ));
    }
    let mut claims_out = None;
    let mut force = false;
    let mut max_object_bytes = None;
    let mut format_json = false;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "sync accept --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "sync accept --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            "--claims-out" => {
                let value = flag_value(&mut iter, "sync accept --claims-out")?;
                claims_out.set_once("--claims-out", PathBuf::from(value))?;
            }
            "--force" => mark_seen(&mut force, "--force")?,
            "--max-object-bytes" => {
                let value = flag_value(&mut iter, "sync accept --max-object-bytes")?;
                let parsed = crate::bounded_read::parse_max_object_bytes_value(&value)?;
                max_object_bytes.set_once("--max-object-bytes", parsed)?;
            }
            other => return Err(unknown_argument("sync accept", other)),
        }
    }
    Ok(AcceptArgs {
        input: PathBuf::from(input),
        claims_out,
        force,
        max_object_bytes,
        format_json,
    })
}

fn require_no_args(args: Vec<String>, command: &str) -> std::result::Result<(), CliError> {
    if let Some(extra) = args.into_iter().next() {
        return Err(unknown_argument(command, &extra));
    }
    Ok(())
}

struct RefAndOutputArgs {
    ref_name: String,
    output: PathBuf,
}

fn parse_ref_and_output_args(
    args: Vec<String>,
    command: &str,
) -> std::result::Result<RefAndOutputArgs, CliError> {
    let mut iter = args.into_iter();
    let Some(ref_name) = iter.next() else {
        return Err(CliError::Usage(format!("{command} requires a ref name")));
    };
    if ref_name.starts_with("--") {
        return Err(CliError::Usage(format!(
            "{command} requires a ref name before any flags"
        )));
    }
    let mut output = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--output" => {
                let value = flag_value(&mut iter, &format!("{command} --output"))?;
                output.set_once("--output", PathBuf::from(value))?;
            }
            other => return Err(unknown_argument(command, other)),
        }
    }
    let output = output.ok_or_else(|| CliError::Usage(format!("{command} requires --output")))?;
    Ok(RefAndOutputArgs { ref_name, output })
}

struct BuildArgs {
    ref_name: String,
    have: PathBuf,
    output: PathBuf,
    force: bool,
}

fn parse_build_args(args: Vec<String>) -> std::result::Result<BuildArgs, CliError> {
    let mut iter = args.into_iter();
    let Some(ref_name) = iter.next() else {
        return Err(CliError::Usage(
            "sync build requires a ref name".to_string(),
        ));
    };
    if ref_name.starts_with("--") {
        return Err(CliError::Usage(
            "sync build requires a ref name before any flags".to_string(),
        ));
    }
    let mut have = None;
    let mut output = None;
    let mut force = false;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--have" => {
                let value = flag_value(&mut iter, "sync build --have")?;
                have.set_once("--have", PathBuf::from(value))?;
            }
            "--output" => {
                let value = flag_value(&mut iter, "sync build --output")?;
                output.set_once("--output", PathBuf::from(value))?;
            }
            "--force" => mark_seen(&mut force, "--force")?,
            other => return Err(unknown_argument("sync build", other)),
        }
    }
    let have = have.ok_or_else(|| CliError::Usage("sync build requires --have".to_string()))?;
    let output =
        output.ok_or_else(|| CliError::Usage("sync build requires --output".to_string()))?;
    Ok(BuildArgs {
        ref_name,
        have,
        output,
        force,
    })
}

/// §2: `sync seal <ref> --claim <id>` for the single-claim case (kept, not removed), and
/// `sync seal <ref> --claims <file>` for a batch, ordered by `order_claims_for_sealing` before
/// any of them are sealed.
enum SealClaims {
    Single(ObjectId),
    Batch(PathBuf),
}

struct SealArgs {
    ref_name: String,
    claims: SealClaims,
}

fn parse_seal_args(args: Vec<String>) -> std::result::Result<SealArgs, CliError> {
    let mut iter = args.into_iter();
    let Some(ref_name) = iter.next() else {
        return Err(CliError::Usage("sync seal requires a ref name".to_string()));
    };
    if ref_name.starts_with("--") {
        return Err(CliError::Usage(
            "sync seal requires a ref name before any flags".to_string(),
        ));
    }
    let mut claim_id = None;
    let mut claims_file = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--claim" => {
                let value = flag_value(&mut iter, "sync seal --claim")?;
                let parsed = value.parse::<ObjectId>().map_err(|err| {
                    CliError::Usage(format!("--claim {value:?} is not a valid object id: {err}"))
                })?;
                claim_id.set_once("--claim", parsed)?;
            }
            "--claims" => {
                let value = flag_value(&mut iter, "sync seal --claims")?;
                claims_file.set_once("--claims", PathBuf::from(value))?;
            }
            other => return Err(unknown_argument("sync seal", other)),
        }
    }
    let claims = match (claim_id, claims_file) {
        (Some(_), Some(_)) => {
            return Err(CliError::Usage(
                "sync seal accepts either --claim or --claims, not both".to_string(),
            ));
        }
        (Some(claim_id), None) => SealClaims::Single(claim_id),
        (None, Some(claims_file)) => SealClaims::Batch(claims_file),
        (None, None) => {
            return Err(CliError::Usage(
                "sync seal requires --claim <id> or --claims <file>".to_string(),
            ));
        }
    };
    Ok(SealArgs { ref_name, claims })
}
