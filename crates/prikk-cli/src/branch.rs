//! `prikk branch` — list, create, close, and reopen local branch refs.
//!
//! Branch creation already exists: `commit --ref heads/topic` followed by `seal --ref heads/topic`
//! creates an unborn branch as a signed Root block at `update_seq = 1` (DC-13 Non-Default Ref
//! Genesis). `branch create --from` must publish the *same* ref-state shape DC-13's genesis
//! publishes — maintainer-signed, `RefKind::Branch`, `update_seq = 1`,
//! `previous_ref_state_id = None` for a name with no surviving log — so a branch is
//! indistinguishable afterward regardless of which path created it. The only permitted
//! difference is the target: DC-13 seals a block it just created; this points at a block that
//! already exists.
//!
//! **`branch close` (DC-61) is closure, not deletion.** Nothing is removed: the pointer, its
//! history, and every object stay. Closure publishes a final ref state carrying the `closed`
//! field (`RefStatePayload` tag 7, schema 2). DC-60 tried deletion (removing the pointer while
//! keeping the log); that produced "pointer absent, log present," a state the system does not
//! merely classify as corruption but at the time had a *repair function* for
//! (`RefStore::recoverable_missing_ref` plus a since-superseded `doctor` reconstruction path,
//! removed by the dead-surface consolidation once DC-38's crash recovery made it unreachable), so
//! `doctor` would have offered to resurrect every deleted branch, and it also bricked
//! repository-wide commits at every record count
//! (`.git-exclude/reviewed/prikk-dc60-delete-divergence-ruling-v1.md`). Closure leaves the pointer
//! present, so `verify`, `publish`, `recoverable_missing_ref`, and `doctor` all take their ordinary
//! paths — no new state, no new arm, nothing to repair.
//!
//! **`branch reopen` (0.65.0 Series 3) is the one way a closed branch opens again.** It publishes the closed RefState's own target with the `closed` field
//! cleared and the next `update_seq`, against the closed RefState it read (an ordinary CAS update, as DC-61 §2.3 allowed), and moves nothing else. It is signed and
//! gated as `close` is, and **refuses a branch whose history the repository no longer trusts** (`prikk_store::ensure_history_trusted`, the verifier `verify` uses).
//! Every writer onto a closed branch refuses, naming it (`prikk_store::ensure_ref_may_be_extended`): no seal, merge or sync reopens one by the way.
//!
//! **The current branch (RFC 151).** `branch list` marks the branch `.prikk/current-branch` names,
//! `branch create --from` defaults to it (`crate::current_branch`), and `branch switch` moves both the
//! worktree and the pointer to another branch (`prikk_store::switch_branch`, which DC-60 had
//! deferred until queuing existed).

use std::path::PathBuf;

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::stdout::println;
use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
    RefUpdatePayload,
};
use prikk_store::{
    ActiveLock, ActiveRefOwnership, CurrentBranchMaterializeReport, DEFAULT_ACTIVE_NAME,
    FileObjectStore, GatedOperation, MaintainerSigner, ObjectReader, ObjectWriteSession,
    RefPublication, RefStore, Wal, active_ref_ownership, maintainer_signature,
    mark_current_branch_switch_pending, materialize_after_publish, refuse_if_active_queue_owns_ref,
    require_nothing_in_the_way_for_published_ref, require_worktree_clean_and_capture,
    resolve_ref_tip_block, validate_local_branch_ref, verify_signer_trusted,
};

/// Envelope schema version for a `RefState` carrying no `closed` field (every ordinary
/// publication: create, seal-genesis, and reopening alike).
const REF_STATE_SCHEMA_OPEN: u32 = 1;
/// Envelope schema version for a `RefState` whose `closed` field is present (DC-61).
const REF_STATE_SCHEMA_CLOSED: u32 = 2;

/// Dispatch `prikk branch [list|create|close|switch]`.
pub fn run_branch(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut iter = args.into_iter();
    let first = iter.next();
    match first.as_deref() {
        None | Some("list") => run_list(root, iter.collect()),
        Some("create") => run_create(root, iter.collect()),
        Some("close") => run_close(root, iter.collect()),
        Some("reopen") => run_reopen(root, iter.collect()),
        Some("switch") => run_switch(root, iter.collect()),
        // No explicit subcommand keyword: a leading flag (e.g. bare `prikk branch --all`) is an
        // argument to the implicit default, `list` — the same default `None` above already takes.
        Some(flag) if flag.starts_with('-') => {
            let mut rest = vec![flag.to_string()];
            rest.extend(iter);
            run_list(root, rest)
        }
        Some(other) => Err(CliError::Usage(format!(
            "unknown branch subcommand: {other} (expected list, create, close, reopen, or switch)"
        ))),
    }
}

fn run_list(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut show_all = false;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--all" => mark_seen(&mut show_all, "--all")?,
            // RFC 146: the same restricted-value pattern `worktree-status --format json` already
            // uses -- the only supported value is `json`.
            "--format" => {
                let value = flag_value(&mut iter, "branch list --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "branch list --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("branch list", other)),
        }
    }
    let layout = crate::open_repository(root)?;
    let ref_store = RefStore::new(layout.clone());
    let object_store = FileObjectStore::new(layout.clone());
    // RFC 151 §2.4: which listed branch is current -- **the branch you are on, open or closed** (0.66.0 W5c: a closed current branch is `"current": true` beside
    // `"closed": true`, as `status` says). A pointer that names no branch that exists marks none rather than refusing the listing -- `branch list` is how a user
    // sees what to switch to.
    let on_branch = crate::current_branch::branch_you_are_on(&layout);
    // What the unpublished-branch line below decides by: the default (a closed branch is published, so it is never the unpublished one).
    let current_branch = crate::current_branch::defaulted_current_branch(&layout);
    // RFC 146 §8f: the current branch, named, when it has never been sealed -- at most one can exist,
    // it is always the current branch, and only before the first seal (§1's invariant).
    let unpublished_current_branch = match &current_branch {
        Some(name)
            if prikk_store::is_unpublished_local_branch(&layout, name)
                .map_err(|err| err.to_string())? =>
        {
            Some(name.clone())
        }
        _ => None,
    };
    let entries = ref_store
        .list_ref_pointers_judged()
        .map_err(|err| err.to_string())?;
    let mut branches = Vec::new();
    for entry in entries {
        let envelope = object_store
            .read_typed(entry.ref_state_id, ObjectType::RefState)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| {
                prikk_store::missing_ref_state_sentence(
                    &layout,
                    Some(&entry.ref_name),
                    &entry.ref_state_id,
                )
            })?;
        let payload =
            RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)
                .map_err(|err| err.to_string())?;
        // RFC 146 §8a: `list_ref_pointers` returns every kind, so without this a tag ref was
        // listed as a branch -- a display slip in prose, but in `branch-list-v1` structured data
        // asserting a tag *is* a branch, carrying a `closed` boolean that means nothing for one.
        // `tag.rs`'s own listing has filtered on `RefKind::Tag` since it was written; this is the
        // same check on the other side. No new decode: `kind` comes from the payload the `closed`
        // flag below already needed.
        if payload.kind != RefKind::Branch {
            continue;
        }
        if payload.closed && !show_all {
            continue;
        }
        let current = on_branch.as_deref() == Some(entry.ref_name.as_str());
        branches.push(crate::output::BranchListEntry {
            ref_name: entry.ref_name,
            ref_state_id: entry.ref_state_id,
            closed: payload.closed,
            current,
        });
    }
    // Received refs (DC-78 ruling 4) live entirely outside refs/by-id/ and are never a local
    // branch — listed separately, never interleaved with the loop above, so a received ref can
    // never be mistaken for one this repository can seal to.
    let received: Vec<crate::output::ReceivedListEntry> =
        prikk_store::list_received_pointers(&layout)
            .map_err(|err| err.to_string())?
            .into_iter()
            .map(|pointer| crate::output::ReceivedListEntry {
                ref_name: pointer.ref_name,
                ref_state_id: pointer.ref_state_id,
            })
            .collect();
    if format_json {
        crate::output::print_branch_list_json(
            &branches,
            &received,
            unpublished_current_branch.as_deref(),
        );
    } else {
        let mut printed_any = false;
        for branch in &branches {
            // RFC 151 §2.4: the current branch is prefixed `* `; every other line is unchanged.
            let marker = if branch.current { "* " } else { "" };
            if branch.closed {
                println!(
                    "{marker}{} {} (closed)",
                    branch.ref_name, branch.ref_state_id
                );
            } else {
                println!("{marker}{} {}", branch.ref_name, branch.ref_state_id);
            }
            printed_any = true;
        }
        for entry in &received {
            println!("{} {} (received)", entry.ref_name, entry.ref_state_id);
            printed_any = true;
        }
        if !printed_any {
            println!("no branches");
        }
        // RFC 146 §8f: below the table (or `no branches`, the invariant's only real case) — never a
        // row, and never parseable as one: no id column, so a reader keyed on `[*] <ref> <64 hex>`
        // cannot mistake it for a branch.
        if let Some(name) = &unpublished_current_branch {
            println!(
                "current branch {name} has no published history yet; the first `prikk seal` publishes it"
            );
        }
    }
    Ok(())
}

fn run_create(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_create_args(args)?;
    let layout = crate::open_repository(root)?;
    layout
        .require_current_format()
        .map_err(|err| err.to_string())?;
    let canonical = validate_local_branch_ref(&parsed.name).map_err(|err| err.to_string())?;
    // 0.56.0 step W3c-2 (R3): serialize with every other writer of the active WAL/worktree for the
    // whole call, the same discipline `execute_merge` added in W3b -- `run_create` held no lock of
    // its own before this round because it never wrote the worktree before this round either.
    let _active_lock = ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME)
        .map_err(|err| err.to_string())?;
    // RFC 165 R3 (C3) + Addendum 1 §1: refuse while another ref's publication is incomplete, or
    // while the ref log has a lead-free tail (Rule D), before any write -- `canonical` excluded,
    // since this create is the thing that would resolve its own state.
    prikk_store::ensure_may_publish(&layout, &canonical).map_err(|err| {
        // Part B review carry 2: name `ref complete` only when another ref's own refusal is a
        // genuine N3 lead, matched by the error's own variant, never by its words.
        if matches!(err, prikk_error::PrikkError::IncompletePublication(_)) {
            prikk_store::incomplete_publication_refusal_naming_any_lead(&layout, Some(&canonical))
                .map(|refined| refined.to_string())
                .unwrap_or_else(|_| err.to_string())
        } else {
            err.to_string()
        }
    })?;
    let ref_store = RefStore::new(layout.clone());

    if ref_store
        .read_current_ref_state_id(&canonical)
        .map_err(|err| err.to_string())?
        .is_some()
    {
        // RFC 165 R4 item 5: `ensure_may_publish` above excludes `canonical`, so a crashed
        // `branch create` for this exact ref reads as a pointer already present here, not as the
        // precondition refusing -- name the way out instead of the permanent "already exists".
        match prikk_store::plan_ref_completion(&layout, &canonical)
            .map_err(|err| err.to_string())?
        {
            Ok(_) => {
                return Err(format!(
                    "branch {canonical} has an interrupted publication; {}",
                    prikk_store::complete_publication_step(&canonical, None)
                )
                .into());
            }
            // 0.58.0 F2: the publisher is running; this is neither "already create" nor an interrupted publication.
            Err(
                refusal @ (prikk_store::CompletionRefusal::PublicationInFlight(_)
                | prikk_store::CompletionRefusal::PublicationChanging),
            ) => {
                return Err(format!("{canonical} {refusal}").into());
            }
            Err(_) => {}
        }
        // 0.65.0 Series 3 (A1): a closed name says it is closed, and names the way, where it said only that the name exists.
        prikk_store::ensure_ref_not_closed(&layout, &canonical).map_err(CliError::from)?;
        return Err(format!("branch {canonical} already exists").into());
    }

    // A ref log can survive an interrupted publication with no live pointer. Creating over it
    // would produce the "pointer absent, log present" state that DC-61 exists to resolve with a
    // ref-log tombstone; `publish` would refuse anyway, but fail closed here with a clear message
    // rather than a generic classification failure. 0.67.0 Series 3 fix 1 (R4): the message names the repair that brings the branch back
    // (walked: `s3f1-r4-walk` in the report; the rebuild gives the pointer back from the log, and `branch create` then says it exists).
    if ref_store
        .recoverable_missing_ref(&canonical)
        .map_err(|err| err.to_string())?
        .is_some()
    {
        return Err(format!(
            "branch {canonical} has a surviving ref log with no live pointer, and creating over it would produce a corrupt state; \
             run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`, which gives \
             {canonical} its pointer back from the log, at the tip the log holds"
        )
        .into());
    }

    // 0.56.0 step W3 (R4): never create (publish) a ref name the active WAL already holds
    // queued, unsealed work for -- e.g. `commit --ref heads/topic` on a still-unborn
    // `heads/topic`, followed by this `--from` create giving that same name a real tip before the
    // queue is sealed. `seal` first.
    refuse_if_active_queue_owns_ref(&layout, &canonical, &format!("creating {canonical}"))
        .map_err(|err| err.to_string())?;

    // RFC 151 §2.2: a new branch starts from the current branch unless `--from` says otherwise.
    // 0.57.0 step 3 (S1): `--from` is a ref, or a bare block id a local branch or tag reaches.
    let source = match parsed.from {
        Some(from) if prikk_store::is_bare_block_id(&from) => CreateSource::Block(
            prikk_store::resolve_branch_source_block(&layout, &canonical, &from)
                .map_err(|err| err.to_string())?,
        ),
        from => CreateSource::Ref(crate::current_branch::resolve_without_ref_flag(
            &layout, from,
        )?),
    };
    // 0.59.0 RS2b: through a `FileObjectStore` (it checks the object index on every read); the write session opens after these reads. One
    // store for the target and for what the write builds on: each new one reads the object index again.
    let reader = prikk_store::FileObjectStore::new(layout.clone());
    let target_object_id = match &source {
        CreateSource::Ref(from_ref) => resolve_published_target(&ref_store, &reader, from_ref)?,
        CreateSource::Block(block_id) => *block_id,
    };

    let signer = crate::maintainer_signer_from_env()?;
    // DC-11/DC-63 §4: publishing a maintainer-signed object is gated on the same terms as `seal`,
    // reused verbatim, before any object or ref write.
    verify_signer_trusted(&layout, &signer, GatedOperation::BranchCreate)
        .map_err(|err| err.to_string())?;
    // 0.66.0: nothing is built on history the repository no longer trusts. Asked before the first write.
    let judged = {
        let (behind, building) = match &source {
            CreateSource::Ref(from_ref) => (
                branch_or_block_behind(&ref_store, &reader, from_ref, target_object_id)?,
                prikk_store::Building::Branch(from_ref),
            ),
            CreateSource::Block(block_id) => (
                prikk_store::Behind::Block(*block_id),
                prikk_store::Building::Block(*block_id),
            ),
        };
        prikk_store::ensure_may_build_on(
            &layout,
            &reader,
            &format!("create {canonical}"),
            &[(behind, building)],
        )
        .map_err(CliError::from)?
    };

    // 0.56.0 step W3c-2 (R3): when `canonical` is the current branch -- the "unborn current
    // branch" shape RFC 151 §2.2 names, since this `create` is the thing that would resolve its
    // own state, not something it could already have a tip for (the "already exists" refusal
    // above excludes that) -- the clean check and the capture of the old (empty) baseline's files
    // run here, after every one of the read-only refusals above and before this function builds or
    // writes a single object of its own. Checked against `canonical` specifically, never the raw
    // `current_branch` string, so a `create` of some other branch while a different one is current
    // never trips this.
    let current_branch = crate::current_branch::defaulted_current_branch(&layout);
    let pending_materialization = if current_branch.as_deref() == Some(canonical.as_str()) {
        let active_replay = Wal::for_layout(&layout, DEFAULT_ACTIVE_NAME)
            .replay()
            .map_err(|err| err.to_string())?;
        let pending = require_worktree_clean_and_capture(
            &layout,
            &canonical,
            &active_replay,
            &format!("creating {canonical}"),
        )
        .map_err(|err| err.to_string())?;
        // 0.56.0 step W3c-3: a file in the way of `from_ref`'s own tip must refuse *here* -- before
        // this create's own publish, not only at step 4's post-publish backstop
        // (`materialize_after_publish`'s own `in_the_way` check), which by the time it runs has
        // already published `canonical` (measured on `959c290d`: `heads/main` published, the
        // marker set, naming the way out, before ever telling the caller nothing happened).
        // `from_ref` is already published -- `resolve_published_target` above already refuses
        // otherwise -- so its tip's manifest is available now, through the same verified-anchor
        // replay step 4 uses on `canonical` itself once this create has published it.
        let action = format!("creating {canonical}");
        match &source {
            CreateSource::Ref(from_ref) => {
                require_nothing_in_the_way_for_published_ref(&layout, &pending, from_ref, &action)
            }
            CreateSource::Block(block_id) => {
                prikk_store::require_nothing_in_the_way_for_held_block(
                    &layout,
                    &pending,
                    &block_id.to_string(),
                    *block_id,
                    &action,
                )
            }
        }
        .map_err(|err| err.to_string())?;
        Some(pending)
    } else {
        None
    };

    let ref_state_payload = RefStatePayload {
        ref_name: canonical.clone(),
        kind: RefKind::Branch,
        target_object_id,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let ref_state_envelope = signed_envelope(
        ObjectType::RefState,
        REF_STATE_SCHEMA_OPEN,
        ref_state_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        &signer,
    )?;
    let ref_state_id = ref_state_envelope.object_id();
    let ref_update_payload = RefUpdatePayload {
        ref_name: canonical.clone(),
        old_ref_state_id: None,
        new_ref_state_id: ref_state_id,
        new_target_object_id: target_object_id,
        update_seq: 1,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let ref_update_envelope = signed_envelope(
        ObjectType::RefUpdate,
        1,
        ref_update_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        &signer,
    )?;
    let publication = RefPublication {
        ref_name: canonical.clone(),
        expected_previous_ref_state_id: None,
        ref_state: ref_state_envelope,
        ref_update: ref_update_envelope,
    };
    // 0.56.0 step W3c-2: the marker is set immediately before the publish below, using the
    // capture already taken above -- a refusal at any point between there and here (the signer
    // check, envelope construction) now leaves nothing written at all, the same guarantee
    // `execute_merge` holds.
    if let Some(pending) = &pending_materialization {
        mark_current_branch_switch_pending(&layout, pending).map_err(|err| err.to_string())?;
    }

    let mut object_store = ObjectWriteSession::open(&layout).map_err(|err| err.to_string())?;
    let published_ref_state_id = ref_store
        .publish_with_object_store(&mut object_store, &publication)
        .map_err(|err| err.to_string())?;
    judged.published(&layout, &_active_lock, &[published_ref_state_id]);

    // Step 4: materialize the tip just published, through the ordinary verified path -- a crash
    // between the publish above and this call leaves the marker set and the record stale, both
    // recoverable by `prikk branch switch <canonical>` (the marker's own named route).
    let materialization = pending_materialization
        .map(|pending| materialize_after_publish(&layout, pending))
        .transpose()
        .map_err(|err| err.to_string())?;

    println!("created branch {canonical}");
    println!("target block: {target_object_id}");
    println!("RefState: {published_ref_state_id}");
    println!("update_seq: 1");
    if let Some(CurrentBranchMaterializeReport {
        written_files,
        unchanged_files,
        deleted_files,
        removed_temporaries,
        anchor_fallback,
        ..
    }) = materialization
    {
        crate::say_removed_temporaries(removed_temporaries);
        // RFC 136 increment 2b: a replay-verified snapshot the materialization could not anchor
        // at is named on stderr -- the same helper `branch switch`'s and `merge`'s own output
        // already use.
        crate::warn_anchor_fallbacks(anchor_fallback.iter());
        println!(
            "materialized into the worktree: files written: {written_files}, unchanged: \
             {unchanged_files}, deleted: {deleted_files}",
        );
    }
    Ok(())
}

/// RFC 151 §2.3: `prikk branch switch heads/<name>`. The branch being left is the current branch as
/// the pointer resolves it; an unresolvable pointer passes `None`, which the store answers by writing
/// only what replaces and deletes nothing.
fn run_switch(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut name = None;
    for arg in args {
        if arg.starts_with('-') {
            return Err(unknown_argument("branch switch", &arg));
        }
        if name.is_some() {
            return Err(CliError::Usage(format!(
                "branch switch accepts exactly one branch, got extra: {arg}"
            )));
        }
        name = Some(arg);
    }
    let Some(name) = name else {
        return Err(CliError::Usage(
            "branch switch requires heads/<name>".to_string(),
        ));
    };
    let layout = crate::open_repository(root)?;
    // 0.64.0 Series 2e K1: the switch calls the reader under its lock, so what it leaves is what is current when it writes.
    let report =
        prikk_store::switch_branch(&layout, crate::current_branch::branch_you_are_on, &name)
            .map_err(|err| err.to_string())?;
    // RFC 136 increment 2b: a replay-verified snapshot the switch could not anchor at is named on stderr.
    crate::warn_anchor_fallbacks(report.anchor_fallback.iter());
    if report.pointer_completed {
        println!(
            "the previous current branch could not be resolved; `.prikk/current-branch` now names {}",
            report.to
        );
    }
    if report.already_current {
        // RFC 147 §2j: the current branch is never "does not exist" here either, published or not --
        // named plainly rather than through the ordinary "already on" line, which says nothing about
        // publication and would otherwise be the only answer for a state worth calling out.
        if report.interrupted_marker_cleared {
            println!(
                "an interrupted command published nothing for {to}, and nothing is left to write to the worktree; the marker \
                 is cleared. If that command was publishing {to}, run it again (for example `prikk bundle import --input <file> \
                 --adopt`).",
                to = report.to
            );
        } else if prikk_store::is_unpublished_local_branch(&layout, &report.to)
            .map_err(|err| err.to_string())?
        {
            println!(
                "{} is already the current branch; it has no published history yet -- the first \
                 `prikk seal` publishes it",
                report.to
            );
        } else {
            println!("already on {}", report.to);
        }
        // 0.57.0 step 1c: the one write this no-op makes, said plainly.
        if report.worktree_record_restored {
            println!(
                "recorded the worktree's baseline for {} (`.prikk/worktree.baseline` was absent or \
                 unreadable; the worktree matches the branch, and no file changed)",
                report.to
            );
        }
        return Ok(());
    }
    match &report.from {
        // Naming the current branch while the worktree is behind it is the resync, not a move (0.63.0 Series 3b): it did not switch from a branch to itself.
        Some(from) if *from == report.to => {
            println!("brought the worktree up to date with {}", report.to);
        }
        Some(from) => println!("switched from {from} to {}", report.to),
        None => match &report.left_by_the_record {
            // 0.64.0 Series 2d S1: the record said what was here.
            Some(left) => println!(
                "switched to {} (the previous current branch could not be resolved; the worktree record names {left}, whose files were \
                 the ones replaced or deleted)",
                report.to
            ),
            None => println!(
                "switched to {} (the previous current branch could not be resolved and there is no worktree record, so nothing was \
                 replaced or deleted)",
                report.to
            ),
        },
    }
    crate::say_removed_temporaries(report.removed_temporaries);
    println!("files written: {}", report.written_files);
    println!("files unchanged: {}", report.unchanged_files);
    println!("files deleted: {}", report.deleted_files);
    Ok(())
}

fn run_close(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut name = None;
    for arg in args {
        if name.is_some() {
            return Err(CliError::Usage(format!(
                "branch close accepts at most one name, got extra: {arg}"
            )));
        }
        name = Some(arg);
    }
    let Some(name) = name else {
        return Err(CliError::Usage("branch close requires <name>".to_string()));
    };

    let layout = crate::open_repository(root)?;
    layout
        .require_current_format()
        .map_err(|err| err.to_string())?;
    let canonical = validate_local_branch_ref(&name).map_err(|err| err.to_string())?;
    // 0.64.0 Series 2b E4: the active lock, before the first check and held to the publish, as `branch create` holds it. Without it a switch
    // running beside this could make the branch being closed the current one, and a commit beside it left a closed branch with a queued patch.
    let _active_lock =
        ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME).map_err(CliError::from)?;
    // 0.63.0 Series 3f K3: the switch an unfinished run names refuses a closed branch.
    prikk_store::refuse_while_a_stopped_run_names(&layout, &canonical).map_err(CliError::from)?;
    // RFC 165 R3 (C3) + Addendum 1 §1: refuse while another ref's publication is incomplete, or
    // while the ref log has a lead-free tail (Rule D), before any write -- `canonical` excluded,
    // since this close is the thing that would resolve its own state.
    prikk_store::ensure_may_publish(&layout, &canonical).map_err(|err| {
        // Part B review carry 2: name `ref complete` only when another ref's own refusal is a
        // genuine N3 lead, matched by the error's own variant, never by its words.
        if matches!(err, prikk_error::PrikkError::IncompletePublication(_)) {
            prikk_store::incomplete_publication_refusal_naming_any_lead(&layout, Some(&canonical))
                .map(|refined| refined.to_string())
                .unwrap_or_else(|_| err.to_string())
        } else {
            err.to_string()
        }
    })?;
    let ref_store = RefStore::new(layout.clone());
    // RFC 132 refusal sweep, rule 1.
    prikk_store::require_existing_ref(
        &layout,
        &canonical,
        prikk_store::ReceivedRefs::LeftToNameValidation,
    )
    .map_err(|err| err.to_string())?;

    let Some(current_ref_state_id) = ref_store
        .read_current_ref_state_id(&canonical)
        .map_err(|err| err.to_string())?
    else {
        return Err(format!("branch {canonical} does not exist").into());
    };
    // 0.59.0 RS2b: the RefState the pointer names is read through a `FileObjectStore` (it checks the object index on every read); the write session
    // opens after it, just before the publish. A publisher that takes no active lock (a tag, a sync acceptance) can still land before this.
    let current_envelope = prikk_store::FileObjectStore::new(layout.clone())
        .read_typed(current_ref_state_id, ObjectType::RefState)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| {
            prikk_store::missing_ref_state_sentence(
                &layout,
                Some(&canonical),
                &current_ref_state_id,
            )
        })?;
    let current_payload = RefStatePayload::decode_canonical(
        &current_envelope.canonical_payload,
        current_envelope.schema_version,
    )
    .map_err(|err| err.to_string())?;
    if current_payload.closed {
        // RFC 165 R4 item 5: `ensure_may_publish` above excludes `canonical`, so a crashed
        // `branch close` for this exact ref reads as already closed here (the pointer already
        // carries the closed flag), not as the precondition refusing -- name the way out instead
        // of the permanent "already closed".
        match prikk_store::plan_ref_completion(&layout, &canonical)
            .map_err(|err| err.to_string())?
        {
            Ok(_) => {
                return Err(format!(
                    "branch {canonical} has an interrupted publication; {}",
                    prikk_store::complete_publication_step(&canonical, None)
                )
                .into());
            }
            // 0.58.0 F2: the publisher is running; this is neither "already close" nor an interrupted publication.
            Err(
                refusal @ (prikk_store::CompletionRefusal::PublicationInFlight(_)
                | prikk_store::CompletionRefusal::PublicationChanging),
            ) => {
                return Err(format!("{canonical} {refusal}").into());
            }
            Err(_) => {}
        }
        return Err(format!("branch {canonical} is already closed").into());
    }

    let replay = Wal::for_layout(&layout, DEFAULT_ACTIVE_NAME)
        .replay()
        .map_err(|err| err.to_string())?;
    // RFC 102 Stage 2: a WAL whose only record is damaged would otherwise read as
    // `replay.records.is_empty()`, letting close proceed as if no active WAL owns anything here.
    if replay.has_item_failure() {
        return Err(
            "active WAL has a damaged record; run doctor before closing a branch"
                .to_string()
                .into(),
        );
    }
    if !replay.records.is_empty() {
        match active_ref_ownership(&layout, &canonical) {
            Ok(ActiveRefOwnership::Owned) => {
                return Err(format!(
                    "cannot close {canonical}: it owns a non-empty active WAL; seal it before closing"
                )
                .into());
            }
            // Owned by a different ref: this branch's own active WAL is not implicated, so closing
            // it may proceed. RFC 132 part 1: this is an answer to an ownership question, carried
            // as a plain value on a two-variant local enum rather than filed under a broad error
            // variant, precisely so this match cannot also swallow some *other*, unrelated
            // precondition that later starts reaching this same call site.
            Ok(ActiveRefOwnership::OwnedByOther(_)) => {}
            // Missing or malformed active-ref metadata on a non-empty WAL is an integrity condition,
            // not evidence this branch is uninvolved — fail closed like every other publisher
            // (`node_authoring.rs` propagates the same error via `?`) rather than treat "unknown
            // owner" as "not this branch."
            Err(err) => return Err(err.to_string().into()),
        }
    }

    let next_seq = current_payload
        .update_seq
        .checked_add(1)
        .ok_or_else(|| "ref-state update sequence overflow".to_string())?;

    let signer = crate::maintainer_signer_from_env()?;
    // DC-11/DC-63 §4: publishing a maintainer-signed object is gated on the same terms as `seal`,
    // reused verbatim, before any object or ref write.
    verify_signer_trusted(&layout, &signer, GatedOperation::BranchClose)
        .map_err(|err| err.to_string())?;
    let ref_state_payload = RefStatePayload {
        ref_name: canonical.clone(),
        kind: current_payload.kind,
        target_object_id: current_payload.target_object_id,
        update_seq: next_seq,
        previous_ref_state_id: Some(current_ref_state_id),
        required_attestation_ids: current_payload.required_attestation_ids.clone(),
        closed: true,
    };
    let ref_state_envelope = signed_envelope(
        ObjectType::RefState,
        REF_STATE_SCHEMA_CLOSED,
        ref_state_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        &signer,
    )?;
    let ref_state_id = ref_state_envelope.object_id();
    let ref_update_payload = RefUpdatePayload {
        ref_name: canonical.clone(),
        old_ref_state_id: Some(current_ref_state_id),
        new_ref_state_id: ref_state_id,
        new_target_object_id: current_payload.target_object_id,
        update_seq: next_seq,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let ref_update_envelope = signed_envelope(
        ObjectType::RefUpdate,
        1,
        ref_update_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        &signer,
    )?;
    let publication = RefPublication {
        ref_name: canonical.clone(),
        expected_previous_ref_state_id: Some(current_ref_state_id),
        ref_state: ref_state_envelope,
        ref_update: ref_update_envelope,
    };
    let mut object_store = ObjectWriteSession::open(&layout).map_err(|err| err.to_string())?;
    let published_ref_state_id = ref_store
        .publish_with_object_store(&mut object_store, &publication)
        .map_err(|err| err.to_string())?;

    println!("closed branch {canonical}");
    println!("RefState: {published_ref_state_id}");
    println!(
        "nothing was reclaimed; the pointer, its history, and every object remain; {}",
        prikk_store::reopen_clause(&canonical)
    );
    Ok(())
}

/// `prikk branch reopen heads/<name>` (0.65.0 Series 3, rules 1, 2, 3 and 5).
fn run_reopen(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut name = None;
    for arg in args {
        if name.is_some() {
            return Err(CliError::Usage(format!(
                "branch reopen accepts at most one name, got extra: {arg}"
            )));
        }
        name = Some(arg);
    }
    let Some(name) = name else {
        return Err(CliError::Usage("branch reopen requires <name>".to_string()));
    };

    let layout = crate::open_repository(root)?;
    layout
        .require_current_format()
        .map_err(|err| err.to_string())?;
    let canonical = validate_local_branch_ref(&name).map_err(|err| err.to_string())?;
    // Rule 5: one publication, under the ref's own lock (`publish_with_object_store` takes it). **No active lock, no worktree and no queue**: a reopen writes
    // none of them, and the switch refuses a closed branch, so none is racing for this one.
    // RFC 165 R3: refuse while another ref's publication is incomplete (this ref excluded, since this publication is what would resolve its own state).
    prikk_store::ensure_may_publish(&layout, &canonical).map_err(|err| {
        if matches!(err, prikk_error::PrikkError::IncompletePublication(_)) {
            prikk_store::incomplete_publication_refusal_naming_any_lead(&layout, Some(&canonical))
                .map(|refined| refined.to_string())
                .unwrap_or_else(|_| err.to_string())
        } else {
            err.to_string()
        }
    })?;
    let ref_store = RefStore::new(layout.clone());
    prikk_store::require_existing_ref(
        &layout,
        &canonical,
        prikk_store::ReceivedRefs::LeftToNameValidation,
    )
    .map_err(|err| err.to_string())?;
    let Some(current_ref_state_id) = ref_store
        .read_current_ref_state_id(&canonical)
        .map_err(|err| err.to_string())?
    else {
        return Err(format!("branch {canonical} does not exist").into());
    };
    // The RefState the pointer names is read through a `FileObjectStore`, and **it is the RefState the publication below expects**: a close, a second
    // reopen or a seal that lands in between loses the compare-and-swap.
    let object_reader = prikk_store::FileObjectStore::new(layout.clone());
    let current_envelope = object_reader
        .read_typed(current_ref_state_id, ObjectType::RefState)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| {
            prikk_store::missing_ref_state_sentence(
                &layout,
                Some(&canonical),
                &current_ref_state_id,
            )
        })?;
    let current_payload = RefStatePayload::decode_canonical(
        &current_envelope.canonical_payload,
        current_envelope.schema_version,
    )
    .map_err(|err| err.to_string())?;
    if !current_payload.closed {
        // `ensure_may_publish` above excludes `canonical`, so a crashed `branch reopen` for this exact ref reads as already open here (the pointer
        // already carries the open flag): name the way out instead of the permanent "already open".
        match prikk_store::plan_ref_completion(&layout, &canonical)
            .map_err(|err| err.to_string())?
        {
            Ok(_) => {
                return Err(format!(
                    "branch {canonical} has an interrupted publication; {}",
                    prikk_store::complete_publication_step(&canonical, None)
                )
                .into());
            }
            Err(
                refusal @ (prikk_store::CompletionRefusal::PublicationInFlight(_)
                | prikk_store::CompletionRefusal::PublicationChanging),
            ) => {
                return Err(format!("{canonical} {refusal}").into());
            }
            Err(_) => {}
        }
        return Err(
            format!("branch {canonical} is already open; there is nothing to reopen").into(),
        );
    }

    let next_seq = current_payload
        .update_seq
        .checked_add(1)
        .ok_or_else(|| "ref-state update sequence overflow".to_string())?;

    let signer = crate::maintainer_signer_from_env()?;
    // Rule 1: close's gate, before any write.
    verify_signer_trusted(&layout, &signer, GatedOperation::BranchReopen)
        .map_err(|err| err.to_string())?;
    // Rule 3: a reopen returns a branch to service, so it refuses where `verify` would report this branch's own publication. Read only.
    match prikk_store::ensure_history_trusted(&layout, &object_reader, current_ref_state_id)
        .map_err(|err| err.to_string())?
    {
        Ok(_) => {}
        Err(finding) => {
            return Err(CliError::Refused(crate::refusal::Refusal::new(
                prikk_store::HISTORY_NOT_TRUSTED_REFUSAL,
                finding.sentence(
                    &format!(
                        "cannot reopen {canonical}: its history holds records this repository does not trust"
                    ),
                    "",
                    prikk_store::Building::ClosedBranch(&canonical),
                    &format!("run `prikk branch reopen {canonical}` again"),
                ),
            )));
        }
    }

    let ref_state_payload = RefStatePayload {
        ref_name: canonical.clone(),
        kind: current_payload.kind,
        // Rule 2: the same target. A reopen moves nothing else.
        target_object_id: current_payload.target_object_id,
        update_seq: next_seq,
        previous_ref_state_id: Some(current_ref_state_id),
        required_attestation_ids: current_payload.required_attestation_ids.clone(),
        closed: false,
    };
    let ref_state_envelope = signed_envelope(
        ObjectType::RefState,
        REF_STATE_SCHEMA_OPEN,
        ref_state_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        &signer,
    )?;
    let ref_state_id = ref_state_envelope.object_id();
    let ref_update_payload = RefUpdatePayload {
        ref_name: canonical.clone(),
        old_ref_state_id: Some(current_ref_state_id),
        new_ref_state_id: ref_state_id,
        new_target_object_id: current_payload.target_object_id,
        update_seq: next_seq,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let ref_update_envelope = signed_envelope(
        ObjectType::RefUpdate,
        1,
        ref_update_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        &signer,
    )?;
    let publication = RefPublication {
        ref_name: canonical.clone(),
        expected_previous_ref_state_id: Some(current_ref_state_id),
        ref_state: ref_state_envelope,
        ref_update: ref_update_envelope,
    };
    let mut object_store = ObjectWriteSession::open(&layout).map_err(|err| err.to_string())?;
    ref_store
        .publish_with_object_store(&mut object_store, &publication)
        .map_err(|err| err.to_string())?;

    println!(
        "reopened branch {canonical} at block {}; nothing in its history changed",
        current_payload.target_object_id
    );
    Ok(())
}

/// What `branch create --from` names (0.57.0 step 3, S1).
enum CreateSource {
    /// A published ref (the default: the current branch).
    Ref(String),
    /// A block a local branch or tag reaches, named by its bare id.
    Block(ObjectId),
}

/// What a write that starts from `ref_name` builds on: a branch's history, or (a tag) its target block's.
fn branch_or_block_behind(
    ref_store: &RefStore,
    object_store: &impl ObjectReader,
    ref_name: &str,
    target_block_id: ObjectId,
) -> std::result::Result<prikk_store::Behind, CliError> {
    let Some(ref_state_id) = ref_store
        .read_current_ref_state_id(ref_name)
        .map_err(|err| err.to_string())?
    else {
        return Ok(prikk_store::Behind::Block(target_block_id));
    };
    let envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("missing RefState {ref_state_id}"))?;
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)
            .map_err(|err| err.to_string())?;
    Ok(if payload.kind == RefKind::Branch {
        prikk_store::Behind::Branch(ref_state_id)
    } else {
        prikk_store::Behind::Block(target_block_id)
    })
}

/// Resolve `--from`'s target block, requiring it to be a currently published ref.
fn resolve_published_target(
    ref_store: &RefStore,
    object_store: &impl ObjectReader,
    from_ref: &str,
) -> std::result::Result<ObjectId, String> {
    // RFC 132 refusal sweep, rules 1, 2 and 6: absent and received names are refused by the one resolver.
    prikk_store::require_existing_ref(
        ref_store.layout(),
        from_ref,
        prikk_store::ReceivedRefs::Refused,
    )
    .map_err(|err| err.to_string())?;
    let from_ref_state_id = ref_store
        .read_current_ref_state_id(from_ref)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("--from ref {from_ref} does not resolve to a published ref"))?;
    let from_envelope = object_store
        .read_typed(from_ref_state_id, ObjectType::RefState)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| {
            prikk_store::missing_ref_state_sentence(
                ref_store.layout(),
                Some(from_ref),
                &from_ref_state_id,
            )
        })?;
    let from_payload = RefStatePayload::decode_canonical(
        &from_envelope.canonical_payload,
        from_envelope.schema_version,
    )
    .map_err(|err| err.to_string())?;
    if from_payload.ref_name != from_ref {
        return Err(format!(
            "--from RefState name mismatch: expected {from_ref}, got {}",
            from_payload.ref_name
        ));
    }
    // RFC 147 §3d: `--from <ref>` means "at the Block this ref names", so a tag ref dereferences
    // through its Tag object exactly as every read surface now does. Before this, a tag `--from`
    // reported `object type mismatch: expected block, got tag` from the existence check below --
    // the tag was being read *as* a Block. This is the shared resolver, not a seventh copy of the
    // two hops; it resolves and never validates, which is why the existence check stays, now
    // applied to the **resolved** Block rather than to whatever the RefState pointed at.
    let (target_block_id, _tag_envelope) =
        resolve_ref_tip_block(object_store, &from_payload).map_err(|err| err.to_string())?;
    if object_store
        .read_typed(target_block_id, ObjectType::Block)
        .map_err(|err| err.to_string())?
        .is_none()
    {
        return Err(format!(
            "--from ref {from_ref} targets missing block {target_block_id}"
        ));
    }
    Ok(target_block_id)
}

fn signed_envelope(
    object_type: ObjectType,
    schema_version: u32,
    canonical_payload: Vec<u8>,
    signer: &impl MaintainerSigner,
) -> std::result::Result<ObjectEnvelope, String> {
    let mut envelope = ObjectEnvelope::unsigned(object_type, schema_version, canonical_payload);
    let object_id = envelope.object_id();
    envelope
        .add_signature(
            maintainer_signature(signer, object_type, object_id).map_err(|err| err.to_string())?,
        )
        .map_err(|err| err.to_string())?;
    Ok(envelope)
}

struct CreateArgs {
    name: String,
    from: Option<String>,
}

fn parse_create_args(args: Vec<String>) -> std::result::Result<CreateArgs, CliError> {
    let mut name = None;
    let mut from = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--from" => {
                let value = flag_value(&mut iter, "branch create --from")?;
                from.set_once("--from", value)?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("branch create", other));
            }
            _ => {
                if name.is_some() {
                    return Err(CliError::Usage(
                        "branch create accepts at most one name".to_string(),
                    ));
                }
                name = Some(arg);
            }
        }
    }
    let Some(name) = name else {
        return Err(CliError::Usage("branch create requires <name>".to_string()));
    };
    Ok(CreateArgs { name, from })
}
