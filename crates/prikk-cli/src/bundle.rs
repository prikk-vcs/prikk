//! `prikk bundle` — export/import/verify a verifiable subset of history (DC-78 §D4/§D6; `verify`
//! is DC-44 increment 1, `bundle-offline-verify-handoff-v1.md`).
//!
//! `bundle export` writes a self-contained file: the exported ref's own RefState plus every object
//! reachable from its target Block back to genesis. **Refuses an existing file at the destination
//! unless `--force` is passed** (DC-44 increment 2,
//! `bundle-export-durability-handoff-v1.md` §3.1 — destroying a backup must never be silent), and
//! writes atomically and durably (§3.2 — `crate::durable_output`, not the anchored contract, which
//! is confined to repository-internal paths and does not apply to an arbitrary destination). `bundle
//! import` writes those objects into the
//! local object store and records a `received` pointer (`remotes/<origin ref name>`) — it never
//! touches `refs/by-id/`, never advances a local ref, and never adopts a MAINTAINER key into the
//! local trust policy. Imported history stays present but untrusted until the operator explicitly
//! runs `trust maintainer add` for the key that sealed it; the way to gain confidence in what was
//! imported is an ordinary `prikk verify`, unmodified — the bundle format adds no new verification
//! path. Turning a received ref into local history is an ordinary `merge`, using machinery that
//! already exists; this module does not add a "pull" concept.
//!
//! `bundle verify` answers "is this backup any good?" without restoring it: it reads a bundle file
//! and reports whether it is structurally sound and internally consistent, writing nothing and
//! needing no repository — `run_verify` below never calls `crate::open_repository`, unlike
//! `run_export`/`run_import`. It shares `import`'s own decode and closure-validation path
//! (`prikk_store::verify_bundle`, DC-44 increment 1 §2) rather than a second decoder, so the two
//! cannot silently drift apart on what counts as well-formed.
//!
//! **`bundle export` and `bundle verify` both print the bundle's self-describing manifest**
//! (DC-44 increment 3, `bundle-manifest-handoff-v1.md`): the on-disk repository format and tool
//! version that produced it, and a fixed note stating this bundle is one ref's closure only --
//! other refs in the source repository, if any, are not included, and the bundle makes no claim
//! about them. A `PBNDL001`/`PBNDL002` bundle predates the manifest section, so `verify` says so
//! plainly rather than printing absent fields as if they were checked and found empty.

use std::path::PathBuf;

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::bounded_read::{SizeBound, open_bundle_source, render_incoming_error};
use crate::commands::CliError;
use crate::config::resolve_max_object_bytes;
use crate::output::{
    print_bundle_import_json, print_bundle_preview_json, print_bundle_preview_plain,
};
use crate::stderr::eprintln;
use crate::stdout::println;
use prikk_error::PrikkError;
use prikk_store::{
    BundleAdoption, BundleImportOptions, BundleManifest, BundleScope,
    DEFAULT_BUNDLE_MAX_OBJECT_BYTES, DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
    DEFAULT_BUNDLE_MAX_TOTAL_BYTES, export_bundle, export_bundle_with_ref_log,
    import_bundle_adopting, no_records_no_key, read_bundle_scope, verify_bundle,
};

/// Dispatch `prikk bundle [export|import|preview|verify]`.
pub fn run_bundle(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut iter = args.into_iter();
    match iter.next().as_deref() {
        Some("export") => run_export(root, iter.collect()),
        Some("import") => run_import(root, iter.collect()),
        Some("preview") => run_preview(root, iter.collect()),
        Some("verify") => run_verify(iter.collect()),
        Some(other) => Err(CliError::Usage(format!(
            "unknown bundle subcommand: {other} (expected export, import, preview, or verify)"
        ))),
        None => Err(CliError::Usage(
            "bundle requires a subcommand: export, import, preview, or verify".to_string(),
        )),
    }
}

fn run_export(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_export_args(args)?;
    // DC-44 increment 2 §3.1: checked before opening the repository at all, so the common
    // "there is already a backup at this path" case fails fast rather than after a read. Not
    // race-free against a file created after this check -- see `durable_output`'s own doc
    // comment for why that is an accepted, stated limit rather than a gap this pretends to close.
    if !parsed.force && crate::durable_output::destination_exists(&parsed.output) {
        return Err(format!(
            "refusing to overwrite existing file at {} (pass --force to overwrite it \
             intentionally)",
            parsed.output.display()
        )
        .into());
    }
    let layout = crate::open_repository(root)?;
    let (report, bytes) = if parsed.with_ref_log {
        export_bundle_with_ref_log(&layout, &parsed.ref_name)
    } else {
        export_bundle(&layout, &parsed.ref_name)
    }
    .map_err(CliError::from)?;
    // DC-44 increment 2 §3.2: atomic and durable -- a failure here leaves whatever was previously
    // at `parsed.output` untouched, never a partial file. See `durable_output`'s own doc comment
    // for exactly what this does and does not guarantee.
    crate::durable_output::write_new_file_durably(&parsed.output, &bytes)?;
    println!("exported {}", report.ref_name);
    println!("tip block: {}", report.tip_block_id);
    println!("objects: {}", report.object_count);
    println!(
        "author key material: {} included (continuity only, not a trust decision)",
        report.author_key_count
    );
    // Only when asked for: an export without the flag prints exactly what it always did.
    if parsed.with_ref_log {
        println!(
            "{}",
            ref_log_records_line(report.ref_log_record_count, report.ref_log_record_count)
        );
    }
    print_manifest(&report.manifest);
    println!("wrote {}", parsed.output.display());
    Ok(())
}

/// Whether this repository has a maintainer key that can **sign here**: one configured, whose seed file exists (the seed is not opened),
/// and that this repository has adopted. The way out a refusal names (`ref complete`, `merge`, `branch reopen`) signs and refuses a key
/// that is configured and not adopted, so the sentence is chosen by this, not by the configuration alone (RFC 154 design review v2,
/// Finding 2; Part 2 review, ruling 3).
fn own_key_can_sign(layout: &prikk_store::RepositoryLayout) -> bool {
    match crate::key_material::configured_key_id_without_the_seed(
        crate::key_material::Role::Maintainer,
    ) {
        Ok((key_id, None)) => prikk_store::maintainer_key_is_adopted(layout, &key_id),
        _ => false,
    }
}

fn run_import(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_import_args(args)?;
    let format_json = parsed.format_json;
    let layout = crate::open_repository(root)?;
    // 0.55.0 step 3 Part 3b-i2 (D1/Q2): a regular file stays an open, seekable handle -- memory
    // follows the largest object, not the whole bundle. A non-regular input (a FIFO, a pipe) is
    // still fully buffered and bounded before a byte reaches the store, exactly as before.
    let mut source = open_bundle_source("bundle", &parsed.input, &bundle_total_size_bound()?)?;
    let object_bound = resolve_max_object_bytes(
        parsed.max_object_bytes,
        Some(&layout),
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let options = bundle_import_options(&object_bound)?
        .with_allow_non_fast_forward(parsed.allow_non_fast_forward);
    // 0.57.0 S1b: `--adopt` publishes the delivered branch under the receiver's own maintainer key, so a missing key refuses here,
    // before the bundle is opened for writing, naming how to set one up.
    // 0.70.0 (RFC 154 §6): a bundle that carries the sender's own ref-log records is published by them, so the seed is not read for it;
    // the manifest's scope is read first, and only a bundle with none asks for the receiver's key.
    let carries_records = parsed.adopt
        && read_bundle_scope(&mut source, &options)
            .map_err(|err| importer_error(err, &object_bound, "bundle-import"))?
            .is_some_and(BundleScope::carries_ref_log_records);
    let adopt_signer = if parsed.adopt && !carries_records {
        // D1 (0.70.0): a bundle with no records is published under the receiver's own key, so none usable is a refusal before anything is
        // written, naming the way meant for a forge (ask for records) first and the way for a personal repository second.
        Some(crate::maintainer_signer_from_env().map_err(|_| {
            CliError::Failure(format!(
                "bundle import --adopt: {}",
                no_key_sentence(&mut source, &options)
            ))
        })?)
    } else {
        None
    };
    // Whether a maintainer key is usable decides which way out a refusal names; read without opening the seed.
    let has_own_key = parsed.adopt && own_key_can_sign(&layout);
    // Rule J (0.71.0 Series 4c): a bundle that carries records reads no seed, **unless** the branch takes the delivered block by one state of the receiver's own; the key is opened then,
    // by this, and only where this repository has a key that can sign.
    let open_signer = || -> std::result::Result<Box<dyn prikk_store::MaintainerSigner>, String> {
        crate::maintainer_signer_from_env()
            .map(|signer| Box::new(signer) as Box<dyn prikk_store::MaintainerSigner>)
            .map_err(|err| err.message().to_string())
    };
    let adoption = parsed.adopt.then(|| BundleAdoption {
        open_signer: (has_own_key && carries_records)
            .then_some(&open_signer as &prikk_store::OpenSigner<'_>),
        has_own_key,
        signer: adopt_signer
            .as_ref()
            .map(|signer| signer as &dyn prikk_store::MaintainerSigner),
        current_branch: crate::current_branch::defaulted_current_branch,
    });
    let retired_baseline = prikk_store::RetiredWorkBaseline::take(&layout);
    let report = import_bundle_adopting(&layout, &mut source, &options, adoption.as_ref())
        .map_err(|err| importer_error(err, &object_bound, "bundle-import"))?;
    if format_json {
        print_bundle_import_json(&report);
    } else {
        // 0.67.0 Series 3 A4: what `verify` does next depends on whether any key is adopted here; this read fails exactly where
        // `verify` fails on the trust policy (no key adopted, or a policy it cannot read).
        let key_adopted = prikk_store::load_maintainer_trust_policy(&layout).is_ok();
        print_bundle_import_plain(&report, key_adopted, parsed.adopt);
    }
    // 0.58.0 R2: stderr, after the report, in both formats: JSON on stdout is unchanged.
    crate::warn_adopted_history(report.adopted_history_note.iter());
    if report.adopted {
        for line in
            crate::trust_author::retired_work_lines(&layout, &report.landed_as, &retired_baseline)
        {
            eprintln!("{line}");
        }
    }
    Ok(())
}

/// `bundle import`'s plain-text form. `key_adopted` says whether this repository has adopted any maintainer key, which
/// decides what the received-history note says `verify` does. `adopt_asked` is whether `--adopt` was given: the sentence that says what *a plain import* keeps is
/// printed only for one (0.70.0 Series 4b-fix 3.3).
pub(crate) fn print_bundle_import_plain(
    report: &prikk_store::BundleImportReport,
    key_adopted: bool,
    adopt_asked: bool,
) {
    // 0.70.0 (RFC 154 A3, A4): the branch already holds the bundle's tip, so nothing is adopted and **nothing is received**: the report
    // says the local ref, not a `remotes/` pointer that was never written.
    let nothing_to_adopt = !report.adopted && report.landed_as != report.ref_name;
    if nothing_to_adopt {
        println!("{}: nothing to adopt", report.landed_as);
    } else if let Some(meeting) = &report.meeting {
        // 0.71.0 Series 4c (rule J): the branch took the delivered block, which holds the one it was at, by one state of its own.
        println!(
            "{}: moved to block {} (it holds yours: {}), published with your own key as one new state",
            report.landed_as, meeting.moved_to_block, meeting.held_block
        );
    } else if report.adopted && report.extended_existing_branch && report.advanced_states == 0 {
        // 0.70.0 fix round: no state follows; only the publication an earlier run was stopped in is finished, and the sentence says that, not *advanced by 0 states*.
        println!(
            "{}: finished the interrupted publication, {}",
            report.landed_as,
            match report.published_with {
                Some(prikk_store::PublishedWith::CarriedRecords) => "with the sender's records",
                _ => "with your own key",
            }
        );
    } else if report.adopted && report.extended_existing_branch {
        // 0.70.0 (Part 3 review, finding 5): an advance of a branch this repository held says so, not the line for a branch it created.
        println!(
            "{}: advanced by {} state{}, published with {}",
            report.landed_as,
            report.advanced_states,
            if report.advanced_states == 1 { "" } else { "s" },
            match report.published_with {
                Some(prikk_store::PublishedWith::CarriedRecords) => "the sender's records",
                _ => "your own key",
            }
        );
    } else if report.adopted {
        // 0.57.0 S1b: the same sentence shape `archive import --adopt` prints for an adopted landing.
        println!("{}: adopted as a local branch", report.landed_as);
    } else {
        println!("received {}", report.ref_name);
    }
    if let Some(reason) = &report.adopt_reason {
        if report.adopted || nothing_to_adopt {
            println!("note: {reason}");
        } else {
            println!("not adopted: {reason}");
        }
    }
    println!("RefState: {}", report.ref_state_id);
    // `received adopt` reads no file: it has no objects of a delivery to count.
    let from_a_file = report.object_count > 0;
    if from_a_file {
        println!("objects: {}", report.object_count);
        println!("new objects: {}", report.written_object_count);
    }
    // RFC 154 §6: shown only when the bundle carries records, so an ordinary import reads exactly as before.
    // Only where nothing was adopted: an adopting import that moved the branch published them (Part 3 review, finding 5).
    if report.ref_log_record_count > 0 && !report.adopted {
        let explanation = if adopt_asked {
            ""
        } else {
            " (a plain import keeps the history as received and moves no branch)"
        };
        println!(
            "ref-log records: {} carried, none stored{explanation}",
            report.ref_log_record_count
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
    if from_a_file {
        println!(
            "author key material: {} recorded (continuity only, not a trust decision)",
            report.recorded_author_key_count
        );
    }
    // 0.56.0 step 3a: class and ref_state_chain, shown so a plain-text import reads the same
    // classification `--format json` carries (0.56.0 step 3b).
    // Not printed where the branch advanced or had nothing to adopt (Part 3 fix review, §2.1): they describe the delivery against a received
    // pointer, which that import did not write, and *class: diverged* beside a successful advance reads as a failure. A pointer that is kept
    // names itself below. The JSON keeps `import_class` and the rest.
    // `received adopt` reads no file: the class and the chain are fixed values there (the delivery against itself), and *already at tip* beside *adopted* misleads. The JSON keeps the fields.
    if from_a_file && !(report.adopted && report.extended_existing_branch) && !nothing_to_adopt {
        println!("class: {}", report.class.as_str());
        if let Some(chain) = report.ref_state_chain {
            println!("ref state chain: {}", chain.as_str());
        }
    }
    if report.adopted {
        match report.published_with {
            Some(prikk_store::PublishedWith::CarriedRecords) if report.advanced_states == 0 => {
                println!(
                    "note: {ref_name}'s interrupted publication was finished from the sender's own ref-log record, unchanged; the original signers stay on it, \
                 and no MAINTAINER key was trusted by this import",
                    ref_name = report.landed_as,
                )
            }
            Some(prikk_store::PublishedWith::CarriedRecords) => println!(
                "note: {ref_name} is now a local branch, advanced by {states} state{plural} and published with the sender's own ref-log \
                 records, unchanged; the original signers stay on those RefStates and records, and no MAINTAINER key was trusted by this import",
                ref_name = report.landed_as,
                states = report.advanced_states,
                plural = if report.advanced_states == 1 { "" } else { "s" },
            ),
            _ if report.meeting.is_some() => println!(
                "note: {ref_name} names the block the sender's chain ends at, by one state signed with your own maintainer key; the sender's states and records are stored and not published \
                 here, and no MAINTAINER key was trusted by this {this}",
                ref_name = report.landed_as,
                this = if from_a_file { "import" } else { "command" }
            ),
            _ if !from_a_file => println!(
                "note: {ref_name} is now a local branch, published under this repository's own maintainer key over the RefStates received earlier; \
                 a plain import did not store the sender's ref-log records, so the ref log is signed here, not by the sender; the original signers stay on those RefStates, and no MAINTAINER key was trusted by this command",
                ref_name = report.landed_as
            ),
            _ => println!(
                "note: {ref_name} is now a local branch, published by your own maintainer key over the RefStates the bundle carried; \
                 the original signers stay on those RefStates, and no MAINTAINER key was trusted by this import",
                ref_name = report.landed_as
            ),
        }
        // E1: what became of a received pointer this adoption made redundant, or did not.
        if let Some(removed) = report.removed_received_pointer {
            println!(
                "removed the received pointer {}: {} now holds what it names (RefState {removed})",
                report.ref_name, report.landed_as
            );
        }
        if let Some(kept) = report.kept_received_pointer {
            println!(
                "kept the received pointer {} (RefState {kept}): {} does not hold what it names; `prikk received remove {}` drops it (its objects stay)",
                report.ref_name, report.landed_as, report.ref_name
            );
        }
    } else if report.pointer_updated {
        // The note says what the import gave, and what `verify` does about it. It names no `merge`, which refuses in a fresh
        // repository; the refusals for a received ref name the way into a local branch (`ref_resolution::received_ref_way_in`).
        let verify_says = if key_adopted {
            // 0.70.0 fix 5 (review 100 §2.4): said as it is for **either** case. Where the key that sealed the history is already adopted here (a receiver that adopted the sender's key before the
            // import), `verify` says nothing of the kind, and the note used to say it did.
            "`prikk verify` reports history sealed by a key this repository has not adopted as not verified, and still exits 0, until `prikk trust maintainer add --key-id <id> \
             --public-key <hex>` trusts that key; where the key that sealed it is already adopted here, it reports nothing of the kind"
        } else {
            "`prikk verify` exits 1 while no maintainer key is adopted here, and once one is, reports this history as \
             not verified until `prikk trust maintainer add --key-id <id> --public-key <hex>` trusts the sealing key"
        };
        println!(
            "note: no local ref was created or advanced, and no MAINTAINER key was trusted; this \
             repository now holds the received history at {ref_name}, which `prikk log --ref \
             {ref_name}` and `prikk show` read; {verify_says}",
            ref_name = report.ref_name
        );
    } else if !nothing_to_adopt {
        println!(
            "note: every object was written, but the pointer at {ref_name} was left unchanged -- \
             it already names history at least as recent as this delivery, and advancing it would \
             move its own record backward",
            ref_name = report.ref_name
        );
    }
    // The files an adoption wrote, or that a rerun wrote for a branch it already held (0.70.0 fix round).
    if let Some(materialized) = &report.materialization {
        print_materialized(materialized);
    }
}

/// The one line that says what a materialization wrote, for an adoption and for the rerun that finishes the files of a branch it already holds.
fn print_materialized(materialized: &prikk_store::CurrentBranchMaterializeReport) {
    crate::warn_anchor_fallbacks(materialized.anchor_fallback.iter());
    crate::say_removed_temporaries(materialized.removed_temporaries);
    println!(
        "materialized into the worktree: files written: {}, unchanged: {}, deleted: {}",
        materialized.written_files, materialized.unchanged_files, materialized.deleted_files,
    );
}

/// 0.57.0 U4b: which `refusal-v1` id a version- or format-shaped refusal of an exchange artifact carries, decided from
/// the error's variant and kind, never from its text; `None` for every other refusal. **Shared by `bundle import`,
/// `bundle preview` and `archive import`**, so the three name the same cause with the same id:
/// - `"repository-format-too-old"`: the artifact comes from a repository that can hold non-ASCII paths and this one
///   cannot (`prikk format upgrade` moves it);
/// - `"outside-version-rule"`: a path this version's rule refuses, or a declared repository format number this build does
///   not know -- a different version of `prikk` wrote it, and it is not damage.
pub(crate) fn artifact_version_refusal_id(err: &prikk_error::PrikkError) -> Option<&'static str> {
    if matches!(err, prikk_error::PrikkError::RepositoryFormatTooOld { .. }) {
        Some("repository-format-too-old")
    } else if err.decode_failure_kind() == prikk_error::DecodeFailureKind::OutsideVersionRule {
        Some("outside-version-rule")
    } else {
        None
    }
}

/// The id an importer's error carries **by its variant**, never by its text (0.60.0 J-1a: the one function for `bundle import`, `bundle preview` and
/// `archive import`; before it each printed its own document from its own `if` chain). `command` is the importer asking
/// (`"bundle-import"`, `"bundle-preview"`, `"archive-import"`):
/// - the three connectivity refusals (`rollback`, `diverged`, `does-not-connect`) and `forged-publication-signature`: for `bundle import` whichever
///   command raised them, for `archive import` only its own (`bundle preview` reports connectivity in its document and never refuses on it);
/// - `repository-format-too-old` and `outside-version-rule` ([`artifact_version_refusal_id`]);
/// - **`input-undecodable`** (0.60.0): the artifact's own bytes did not decode (`MalformedData` from the importer, whose only input is the artifact);
/// - **a refusal that names its own id** (`RefusalKind::Named`), that id.
fn importer_refusal_id(err: &PrikkError, command: &str) -> Option<&'static str> {
    match err {
        PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named { id },
            ..
        } => Some(id),
        PrikkError::BundleNonFastForward {
            class,
            command: raised_by,
            ..
        } if command == "bundle-import" || *raised_by == command => Some(class),
        PrikkError::ForgedPublicationSignature {
            command: raised_by, ..
        } if command == "bundle-import" || *raised_by == command => {
            Some("forged-publication-signature")
        }
        PrikkError::MalformedData(_) => Some(crate::refusal::INPUT_UNDECODABLE),
        _ => artifact_version_refusal_id(err),
    }
}

/// `plain` (the error as it would be without a classification, its text what stderr prints), made a refusal carrying [`importer_refusal_id`]'s
/// id for `err` when there is one; the document then names `command`.
pub(crate) fn classified_importer_error(
    err: &PrikkError,
    command: &'static str,
    plain: CliError,
) -> CliError {
    match importer_refusal_id(err, command) {
        Some(id) => CliError::Refused(
            crate::refusal::Refusal::new(id, plain.message()).with_command(command),
        ),
        None => plain,
    }
}

/// An importer's error as a `CliError`, its text what [`render_incoming_error`] gave (an object over the bound names where the bound came from).
fn importer_error(err: PrikkError, object_bound: &SizeBound, command: &'static str) -> CliError {
    let plain = render_incoming_error(err.clone(), object_bound);
    classified_importer_error(&err, command, plain)
}

fn run_preview(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_preview_args(args)?;
    let layout = crate::open_repository(root)?;
    // 0.55.0 step 3 Part 3b-iii: a regular file stays an open, seekable handle, the same as
    // `bundle import` -- memory follows the bundle's decoded content, not a second raw-bytes copy
    // of the whole file. A non-regular input (a FIFO, a pipe) is still fully buffered and bounded
    // before a byte reaches the store, exactly as before.
    let mut source = open_bundle_source("bundle", &parsed.input, &bundle_total_size_bound()?)?;
    let object_bound = resolve_max_object_bytes(
        parsed.max_object_bytes,
        Some(&layout),
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let options = bundle_import_options(&object_bound)?
        .with_allow_non_fast_forward(parsed.allow_non_fast_forward);
    // 0.58.0 B′b: `--adopt` answers for `bundle import --adopt`. A read-only command opens no secret: it takes the configured key id
    // (the key-id file or the variable) and judges its standing from the trust policy; `bundle import`, which signs, is what proves the
    // id is the seed's. A seed file that is absent is the import's own refusal, in the import's own sentence.
    let adoption = if parsed.adopt {
        // 0.70.0: a bundle that carries the sender's records is published by them, and needs no key of the receiver's.
        let carries_records = read_bundle_scope(&mut source, &options)
            .map_err(|err| importer_error(err, &object_bound, "bundle-preview"))?
            .is_some_and(BundleScope::carries_ref_log_records);
        let (key_id, missing_seed) = crate::key_material::configured_key_id_without_the_seed(
            crate::key_material::Role::Maintainer,
        )?;
        let has_own_key =
            missing_seed.is_none() && prikk_store::maintainer_key_is_adopted(&layout, &key_id);
        if missing_seed.is_some() && !carries_records {
            return Err(CliError::Failure(format!(
                "bundle import --adopt: {}",
                no_key_sentence(&mut source, &options)
            )));
        }
        Some(prikk_store::AdoptionRequest {
            key_id: (has_own_key && !carries_records).then_some(key_id),
            public_key: None,
            has_own_key,
            current_branch: crate::current_branch::defaulted_current_branch(&layout),
        })
    } else {
        None
    };
    // RFC 151 §2.2: the local branch the preview compares against, not anything the bundle carries.
    let ref_name = crate::current_branch::resolve_ref(&layout, parsed.ref_name)?;
    let (report, anchor_fallbacks) = prikk_store::preview_bundle_adopting(
        &layout,
        &mut source,
        &options,
        &ref_name,
        adoption.as_ref(),
    )
    .map_err(|err| importer_error(err, &object_bound, "bundle-preview"))?;
    // RFC 136 §10.3b.4: a snapshot the preview could not anchor at is named on stderr.
    crate::warn_anchor_fallbacks(anchor_fallbacks.iter());
    if parsed.format_json {
        print_bundle_preview_json(&report);
    } else {
        print_bundle_preview_plain(&report);
    }
    Ok(())
}

struct PreviewArgs {
    input: PathBuf,
    ref_name: Option<String>,
    format_json: bool,
    max_object_bytes: Option<u64>,
    adopt: bool,
    allow_non_fast_forward: bool,
}

fn parse_preview_args(args: Vec<String>) -> std::result::Result<PreviewArgs, CliError> {
    let mut input = None;
    let mut ref_name = None;
    let mut format_json = false;
    let mut max_object_bytes = None;
    let mut adopt = false;
    let mut allow_non_fast_forward = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--adopt" => mark_seen(&mut adopt, "--adopt")?,
            "--allow-non-fast-forward" => {
                mark_seen(&mut allow_non_fast_forward, "--allow-non-fast-forward")?;
            }
            "--input" => {
                let value = flag_value(&mut iter, "bundle preview --input")?;
                input.set_once("--input", PathBuf::from(value))?;
            }
            "--max-object-bytes" => {
                let value = flag_value(&mut iter, "bundle preview --max-object-bytes")?;
                let parsed = crate::bounded_read::parse_max_object_bytes_value(&value)?;
                max_object_bytes.set_once("--max-object-bytes", parsed)?;
            }
            "--ref" => {
                let value = flag_value(&mut iter, "bundle preview --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "bundle preview --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            "--format" => {
                let value = flag_value(&mut iter, "bundle preview --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "bundle preview --format only accepts \"json\", got {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("bundle preview", other)),
        }
    }
    let input =
        input.ok_or_else(|| CliError::Usage("bundle preview requires --input".to_string()))?;
    Ok(PreviewArgs {
        input,
        ref_name,
        format_json,
        max_object_bytes,
        adopt,
        allow_non_fast_forward,
    })
}

fn run_verify(args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_verify_args(args)?;
    // 0.55.0 step 3 Part 3b-iii: a regular file stays an open, seekable handle (same as `bundle
    // import`/`bundle preview`). A non-regular input (a FIFO, a pipe) is still fully buffered and
    // bounded before a byte reaches the store, exactly as before.
    let mut source = open_bundle_source("bundle", &parsed.input, &bundle_total_size_bound()?)?;
    // No repository (this command's own module doc: `run_verify` never calls `open_repository`),
    // so `prikk config` never applies here and never appears in this refusal (handoff §3).
    let object_bound = resolve_max_object_bytes(
        parsed.max_object_bytes,
        None,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let options = bundle_import_options(&object_bound)?;
    // 0.60.0 J-4b: a damaged bundle is `input-undecodable` under `--format json`, the id `bundle import` and `bundle preview` give it (the same function).
    let report = verify_bundle(&mut source, &options)
        .map_err(|err| importer_error(err, &object_bound, "bundle-verify"))?;
    if parsed.format_json {
        crate::output::print_bundle_verify_json(&report);
        return Ok(());
    }
    println!("bundle verifies: {}", report.ref_name);
    println!("RefState: {}", report.ref_state_id);
    println!("tip block: {}", report.tip_block_id);
    println!("objects: {}", report.object_count);
    println!(
        "author key material: {} present (continuity only, not a trust decision)",
        report.author_key_count
    );
    println!(
        "{}",
        ref_log_records_line(report.ref_log_record_count, report.ref_state_count)
    );
    match &report.manifest {
        Some(manifest) => print_manifest(manifest),
        None => println!(
            "manifest: not present (this bundle predates the PBNDL003 manifest section -- \
             repository format, tool version, and scope are unknown)"
        ),
    }
    println!("note: {}", crate::output::VERIFY_NOTE);
    Ok(())
}

/// DC-44 increment 3 §4.3: printed by both `bundle export` and `bundle verify` for a
/// manifest-bearing (`PBNDL003`) bundle. `BundleScope` has exactly one variant today, so the
/// `match` prints one fixed sentence -- kept as a match, not an `if let`, so a future second
/// variant forces this print site to be revisited rather than silently keep the old wording.
fn print_manifest(manifest: &BundleManifest) {
    println!("repository format: {}", manifest.repository_format);
    println!("tool version: {}", manifest.tool_version);
    match manifest.scope {
        BundleScope::SingleRef => println!(
            "note: this bundle contains one ref's closure only -- other refs in the source \
             repository, if any, are not included, and this bundle makes no claim about them"
        ),
        BundleScope::SingleRefWithRefLog => println!(
            "note: this bundle contains one ref's closure only, and the sender's own signed ref-log records for that ref -- other refs \
             in the source repository, if any, are not included, and this bundle makes no claim about them. prikk 0.69.0 and older \
             refuse it outright"
        ),
    }
}

/// The one line `bundle export --with-ref-log`, `bundle verify` and `bundle preview` print about the records a bundle carries.
///
/// `states` is how many RefStates the bundle carries. Records for every state read `3 carried, one per state`; fewer read `K carried,
/// for K of N states`, and say what `--adopt` needs, since an advance is published only by a record for each of its states.
pub(crate) fn ref_log_records_line(count: usize, states: usize) -> String {
    if count == 0 {
        "ref-log records: none carried".to_string()
    } else if count >= states {
        format!("ref-log records: {count} carried, one per state")
    } else {
        format!(
            "ref-log records: {count} carried, for {count} of {states} states (bundle import --adopt needs one per state)"
        )
    }
}

struct VerifyArgs {
    input: PathBuf,
    max_object_bytes: Option<u64>,
    /// 0.60.0 J-4b: `--format json` (`bundle-verify-v1`).
    format_json: bool,
}

fn parse_verify_args(args: Vec<String>) -> std::result::Result<VerifyArgs, CliError> {
    let mut input = None;
    let mut max_object_bytes = None;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "bundle verify --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "bundle verify --format only accepts \"json\", got {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            "--input" => {
                let value = flag_value(&mut iter, "bundle verify --input")?;
                input.set_once("--input", PathBuf::from(value))?;
            }
            "--max-object-bytes" => {
                let value = flag_value(&mut iter, "bundle verify --max-object-bytes")?;
                let parsed = crate::bounded_read::parse_max_object_bytes_value(&value)?;
                max_object_bytes.set_once("--max-object-bytes", parsed)?;
            }
            other => return Err(unknown_argument("bundle verify", other)),
        }
    }
    let input =
        input.ok_or_else(|| CliError::Usage("bundle verify requires --input".to_string()))?;
    Ok(VerifyArgs {
        input,
        max_object_bytes,
        format_json,
    })
}

/// DC-86: the bundle's total-byte bound from `PRIKK_BUNDLE_MAX_BYTES`, with a description of where
/// it came from (RFC 158 Stage A §2) for [`crate::bounded_read::open_bundle_source`]'s own
/// refusal -- shared by all three commands that read a bundle (`import`, `preview`, `verify`,
/// 0.55.0 step 3 Part 3b-iii).
fn bundle_total_size_bound() -> std::result::Result<SizeBound, CliError> {
    Ok(SizeBound::from_env(
        "PRIKK_BUNDLE_MAX_BYTES",
        DEFAULT_BUNDLE_MAX_TOTAL_BYTES,
    )?)
}

/// `BundleImportOptions` from `PRIKK_BUNDLE_MAX_OBJECTS` (DC-86, unchanged) and the already-resolved
/// per-object bound (RFC 158 Stage A §3) — `object_bound.bytes` came from `--max-object-bytes`,
/// `prikk config`, or the default, resolved once by [`resolve_max_object_bytes`], not re-derived
/// here.
/// The refusal for `--adopt` with a bundle that carries no records and a receiver with no usable key (0.70.0 D1), in the words for what the bundle is of: a **tag** is not adopted at
/// all, and `--with-ref-log`, which the first sentence names, is refused for a tag at export (0.70.0 fix 5, review 100 §2.4).
fn no_key_sentence(
    source: &mut prikk_store::BundleSource,
    options: &prikk_store::BundleImportOptions,
) -> String {
    match prikk_store::read_bundle_origin_ref(source, options) {
        Ok(ref_name) if ref_name.starts_with("tags/") => prikk_store::no_key_for_a_tag(&ref_name),
        _ => no_records_no_key(),
    }
}

fn bundle_import_options(
    object_bound: &SizeBound,
) -> std::result::Result<BundleImportOptions, CliError> {
    let max_object_count =
        parse_bundle_limit_env("PRIKK_BUNDLE_MAX_OBJECTS", DEFAULT_BUNDLE_MAX_OBJECT_COUNT)?;
    let max_total_bytes =
        parse_bundle_limit_env("PRIKK_BUNDLE_MAX_BYTES", DEFAULT_BUNDLE_MAX_TOTAL_BYTES)?;
    Ok(BundleImportOptions::default_limits()
        .with_max_object_count(max_object_count)
        .with_max_total_bytes(max_total_bytes)
        .with_max_object_bytes(usize::try_from(object_bound.bytes).unwrap_or(usize::MAX)))
}

fn parse_bundle_limit_env(name: &str, default: usize) -> std::result::Result<usize, String> {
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

struct ExportArgs {
    ref_name: String,
    output: PathBuf,
    force: bool,
    /// RFC 154 §6 (0.70.0): carry this repository's own signed ref-log records, so a receiver with no key of its own can adopt.
    with_ref_log: bool,
}

fn parse_export_args(args: Vec<String>) -> std::result::Result<ExportArgs, CliError> {
    let mut ref_name = None;
    let mut output = None;
    let mut force = false;
    let mut with_ref_log = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--ref" => {
                let value = flag_value(&mut iter, "bundle export --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "bundle export --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            "--output" => {
                let value = flag_value(&mut iter, "bundle export --output")?;
                output.set_once("--output", PathBuf::from(value))?;
            }
            "--force" => mark_seen(&mut force, "--force")?,
            "--with-ref-log" => mark_seen(&mut with_ref_log, "--with-ref-log")?,
            other => return Err(unknown_argument("bundle export", other)),
        }
    }
    let ref_name =
        ref_name.ok_or_else(|| CliError::Usage("bundle export requires --ref".to_string()))?;
    let output =
        output.ok_or_else(|| CliError::Usage("bundle export requires --output".to_string()))?;
    Ok(ExportArgs {
        ref_name,
        output,
        force,
        with_ref_log,
    })
}

struct ImportArgs {
    input: PathBuf,
    max_object_bytes: Option<u64>,
    allow_non_fast_forward: bool,
    adopt: bool,
    format_json: bool,
}

fn parse_import_args(args: Vec<String>) -> std::result::Result<ImportArgs, CliError> {
    let mut input = None;
    let mut max_object_bytes = None;
    let mut allow_non_fast_forward = false;
    let mut adopt = false;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--adopt" => mark_seen(&mut adopt, "--adopt")?,
            "--input" => {
                let value = flag_value(&mut iter, "bundle import --input")?;
                input.set_once("--input", PathBuf::from(value))?;
            }
            "--max-object-bytes" => {
                let value = flag_value(&mut iter, "bundle import --max-object-bytes")?;
                let parsed = crate::bounded_read::parse_max_object_bytes_value(&value)?;
                max_object_bytes.set_once("--max-object-bytes", parsed)?;
            }
            "--allow-non-fast-forward" => {
                mark_seen(&mut allow_non_fast_forward, "--allow-non-fast-forward")?;
            }
            // 0.56.0 step 3b (A4): the same parallel branch `bundle preview`'s own
            // `parse_preview_args` already has for its own `--format json`.
            "--format" => {
                let value = flag_value(&mut iter, "bundle import --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "bundle import --format only accepts \"json\", got {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("bundle import", other)),
        }
    }
    let input =
        input.ok_or_else(|| CliError::Usage("bundle import requires --input".to_string()))?;
    Ok(ImportArgs {
        input,
        max_object_bytes,
        allow_non_fast_forward,
        adopt,
        format_json,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{ref_log_records_line, run_export};
    use prikk_store::{MaintainerSigner, ObjectWriter};

    /// Part 1 review, fixes 2 and 3: the shortened line, and the line for records for some states only. Perturbation: print the old
    /// sentence, or the count alone for a partial bundle.
    #[test]
    fn the_ref_log_records_line_says_one_per_state_or_k_of_n() {
        assert_eq!(ref_log_records_line(0, 3), "ref-log records: none carried");
        assert_eq!(ref_log_records_line(0, 0), "ref-log records: none carried");
        assert_eq!(
            ref_log_records_line(3, 3),
            "ref-log records: 3 carried, one per state"
        );
        assert_eq!(
            ref_log_records_line(2, 3),
            "ref-log records: 2 carried, for 2 of 3 states (bundle import --adopt needs one per state)"
        );
    }

    /// 0.52.0 step 1 Part A round 2 (A-2): through the real `run_export` path, including the real
    /// `durable_output::write_new_file_durably` call -- not the library-level `export_bundle`,
    /// which never touches a path at all (it returns bytes to its caller). The bound is lowered on
    /// this thread only (`feature = "test-support"`), so an over-bound object can be a tiny,
    /// ordinary sealed `Patch` rather than a real 257 MiB one. The sealed history is built the same
    /// way `archive::tests`' own completable-lead fixture builds one (a real signer, trusted, a
    /// real Block/RefState/RefUpdate), since `export_bundle` requires a genuinely existing,
    /// resolvable ref -- unlike `archive export`'s own over-bound scan, which reads every
    /// persisted object regardless of ref reachability.
    #[test]
    fn bundle_export_writes_nothing_at_the_destination_when_an_object_is_over_bound() {
        let dir = std::env::temp_dir().join(format!(
            "cli-bundle-export-over-bound-nothing-written-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create the repo root dir");
        let layout = prikk_store::RepositoryLayout::init(&dir).expect("init");

        let signer =
            prikk_store::Ed25519MaintainerSigner::from_seed("a2-bundle-maintainer", &[0x73; 32])
                .expect("build signer");
        let public_key_hex = signer
            .public_key_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        prikk_store::add_trusted_maintainer(&layout, signer.key_id(), &public_key_hex)
            .expect("trust the maintainer");

        let mut object_store = prikk_store::FileObjectStore::new(layout.clone());
        object_store
            .write_object(&signed_blob(b"patch fixture\n"))
            .expect("write the patch's own referenced blob");
        let patch_payload = prikk_object::PatchPayload {
            operations: vec![prikk_object::Operation {
                op_seq: 1,
                op_id: None,
                preconditions: Vec::new(),
                kind: prikk_object::OperationKind::CreateFile(prikk_object::CreateFile {
                    path: "a.txt".to_string(),
                    node_id: prikk_object::NodeId::from_bytes([0x61; 32]),
                    blob_id: signed_blob_id(b"patch fixture\n"),
                    mode: 0o100_644,
                }),
            }],
            intent: None,
            preconditions: Vec::new(),
            purpose: prikk_object::PatchPurpose::Normal,
            message: None,
        };
        let patch_bytes = prikk_object::CanonicalEncode::to_canonical_bytes(&patch_payload)
            .expect("encode patch");
        let patch =
            prikk_object::ObjectEnvelope::unsigned(prikk_object::ObjectType::Patch, 1, patch_bytes);
        let patch_id = object_store
            .write_object(&patch)
            .expect("write the patch object");

        let block_payload = prikk_object::BlockPayload {
            parent_block_ids: Vec::new(),
            kind: prikk_object::BlockKind::Root,
            patch_ids: vec![patch_id],
            state_merkle_root: prikk_store::derive_next_state_root(
                &object_store,
                None,
                &[patch_id],
            )
            .expect("derive state root"),
            snapshot_blob_ref: None,
            mainline_parent_id: None,
            merge_baseline_block_id: None,
        };
        let block_bytes = prikk_object::CanonicalEncode::to_canonical_bytes(&block_payload)
            .expect("encode block");
        let mut block_envelope =
            prikk_object::ObjectEnvelope::unsigned(prikk_object::ObjectType::Block, 2, block_bytes);
        block_envelope
            .add_signature(
                prikk_store::maintainer_signature(
                    &signer,
                    prikk_object::ObjectType::Block,
                    block_envelope.object_id(),
                )
                .expect("sign block"),
            )
            .expect("attach block signature");
        let block_id = object_store
            .write_object(&block_envelope)
            .expect("write the block");

        let state_payload = prikk_object::RefStatePayload {
            ref_name: "heads/main".to_string(),
            kind: prikk_object::RefKind::Branch,
            target_object_id: block_id,
            update_seq: 1,
            previous_ref_state_id: None,
            required_attestation_ids: Vec::new(),
            closed: false,
        };
        let state_bytes = prikk_object::CanonicalEncode::to_canonical_bytes(&state_payload)
            .expect("encode ref state");
        let mut ref_state = prikk_object::ObjectEnvelope::unsigned(
            prikk_object::ObjectType::RefState,
            1,
            state_bytes,
        );
        let ref_state_id_for_sig = ref_state.object_id();
        ref_state
            .add_signature(
                prikk_store::maintainer_signature(
                    &signer,
                    prikk_object::ObjectType::RefState,
                    ref_state_id_for_sig,
                )
                .expect("sign ref state"),
            )
            .expect("attach ref state signature");
        let ref_state_id = ref_state.object_id();

        let update_payload = prikk_object::RefUpdatePayload {
            ref_name: "heads/main".to_string(),
            old_ref_state_id: None,
            new_ref_state_id: ref_state_id,
            new_target_object_id: block_id,
            update_seq: 1,
            created_at: 0,
            author_key_id: signer.key_id().to_string(),
        };
        let update_bytes = prikk_object::CanonicalEncode::to_canonical_bytes(&update_payload)
            .expect("encode ref update");
        let mut ref_update = prikk_object::ObjectEnvelope::unsigned(
            prikk_object::ObjectType::RefUpdate,
            1,
            update_bytes,
        );
        let ref_update_id_for_sig = ref_update.object_id();
        ref_update
            .add_signature(
                prikk_store::maintainer_signature(
                    &signer,
                    prikk_object::ObjectType::RefUpdate,
                    ref_update_id_for_sig,
                )
                .expect("sign ref update"),
            )
            .expect("attach ref update signature");

        prikk_store::RefStore::new(layout.clone())
            .publish(&prikk_store::RefPublication {
                ref_name: "heads/main".to_string(),
                expected_previous_ref_state_id: None,
                ref_state,
                ref_update,
            })
            .expect("publish heads/main");

        prikk_store::lower_bundle_object_over_bound_threshold_for_test(4);

        let output = dir.join("out.bundle");
        let result = run_export(
            dir.clone(),
            vec![
                "--ref".to_string(),
                "heads/main".to_string(),
                "--output".to_string(),
                output.to_str().unwrap().to_string(),
            ],
        );

        prikk_store::clear_bundle_object_over_bound_threshold_for_test();

        assert!(result.is_err(), "export must refuse over-bound objects");
        assert!(
            !output.exists(),
            "a refused export must leave nothing at the destination path: {}",
            output.display()
        );
        let siblings: Vec<_> = std::fs::read_dir(&dir)
            .expect("read the repo dir")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name())
            .collect();
        assert!(
            !siblings
                .iter()
                .any(|name| name.to_string_lossy().contains("out.bundle")),
            "no temporary file naming the destination may remain: {siblings:?}"
        );
    }

    fn signed_blob(content: &[u8]) -> prikk_object::ObjectEnvelope {
        let payload =
            prikk_object::BlobPayload::new(prikk_object::BlobKind::Text, content.to_vec());
        let bytes =
            prikk_object::CanonicalEncode::to_canonical_bytes(&payload).expect("encode blob");
        prikk_object::ObjectEnvelope::unsigned(prikk_object::ObjectType::Blob, 1, bytes)
    }

    fn signed_blob_id(content: &[u8]) -> prikk_object::ObjectId {
        signed_blob(content).object_id()
    }
}
