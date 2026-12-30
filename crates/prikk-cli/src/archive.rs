//! RFC 155 §9.8: `prikk archive export|verify|import`. All three, plus `doctor --cancel-import`,
//! now exist (the implementation handoff's own Parts E, V, I-A/I-A2, and I-B).

use std::path::PathBuf;

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::output::verification::{display_bounded, escape_json_string, remnant_warning};
use crate::stderr::eprintln;
use crate::stdout::{print, println};
use prikk_store::{ArchiveImportOptions, export_archive};

/// Dispatch `prikk archive [export|verify|import]`.
pub fn run_archive(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut iter = args.into_iter();
    match iter.next().as_deref() {
        Some("export") => run_export(root, iter.collect()),
        Some("verify") => run_verify(root, iter.collect()),
        Some("import") => run_import(root, iter.collect()),
        Some(other) => Err(CliError::Usage(format!(
            "unknown archive subcommand: {other} (expected export, verify, or import)"
        ))),
        None => Err(CliError::Usage(
            "archive requires a subcommand: export, verify, import".to_string(),
        )),
    }
}

struct ExportArgs {
    output: PathBuf,
    format_json: bool,
}

fn parse_export_args(args: Vec<String>) -> std::result::Result<ExportArgs, CliError> {
    let mut output = None;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "archive export --format")?;
                match value.as_str() {
                    "json" => mark_seen(&mut format_json, "--format")?,
                    other => {
                        return Err(CliError::Usage(format!(
                            "archive export --format does not support {other:?}"
                        )));
                    }
                }
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("archive export", other));
            }
            _ => output.set_once("<file>", PathBuf::from(arg))?,
        }
    }
    let output =
        output.ok_or_else(|| CliError::Usage("archive export requires <file>".to_string()))?;
    Ok(ExportArgs {
        output,
        format_json,
    })
}

fn run_export(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_export_args(args)?;
    // DC-44's own precedent (`bundle export`'s `--force` check): fail fast on an existing
    // destination before opening the repository or taking any lock.
    if crate::durable_output::destination_exists(&parsed.output) {
        // 0.60.0 J-1a: `destination-exists`, `extract`'s and `cat`'s id for the same condition (an output path that is already there).
        return Err(CliError::Refused(crate::refusal::Refusal::new(
            crate::refusal::DESTINATION_EXISTS,
            format!(
                "refusing to overwrite existing file at {} (remove it first, or choose a new path)",
                parsed.output.display()
            ),
        )));
    }
    let layout = crate::open_repository(root)?;
    // The writer takes text; the store's own error is kept beside it, so a held lock keeps its id (0.64.0 Series 2f J1).
    let mut refused_by_the_store = None;
    let written = crate::durable_output::write_new_file_durably_streaming(&parsed.output, |file| {
        let mut writer = std::io::BufWriter::new(file);
        let report = export_archive(&layout, &mut writer).map_err(|err| {
            let text = err.to_string();
            refused_by_the_store = Some(err);
            text
        })?;
        std::io::Write::flush(&mut writer).map_err(|err| err.to_string())?;
        Ok(report)
    });
    let report = written.map_err(|text| match refused_by_the_store {
        Some(err) => crate::bounded_read::keeping_a_lock_conflicts_id(err),
        None => CliError::from(text),
    })?;

    if parsed.format_json {
        print_export_report_json(&report, &parsed.output);
    } else {
        println!("exported {}", parsed.output.display());
        println!("repository format: {}", report.repository_format);
        println!("tool version: {}", display_bounded(&report.tool_version));
        for (object_type, count) in &report.object_counts {
            println!("  {object_type}: {count}");
        }
        println!("local branches: {}", report.local_branches);
        println!("tags: {}", report.tags);
        println!("received refs: {}", report.received_refs);
        println!("archive bytes: {}", report.total_bytes);
        print_left_out(&report.left_out);
        print_pending_under_retired_keys(&report.left_out);
    }
    Ok(())
}

/// 0.71.0 (RFC 155 R1 as amended): what the archive left out of the copy, said in words only when it left something out; and, when the walk could not be
/// finished, that **nothing** was left out and why.
fn print_left_out(left_out: &prikk_store::ArchiveLeftOut) {
    if let Some(reason) = &left_out.not_filtered_because {
        println!(
            "not filtered: {}. This archive carries everything the repository holds, so content that was taken back (`prikk uncommit`, `prikk received remove`) may be in it",
            display_bounded(reason)
        );
    }
    if left_out.total > 0 {
        let kinds: Vec<String> = left_out
            .by_kind
            .iter()
            .filter(|(_, count)| *count > 0)
            .map(|(object_type, count)| format!("{object_type} {count}"))
            .collect();
        println!(
            "left out: {} object(s) that nothing reaches ({}); `prikk verify` lists them; a copy of .prikk/ keeps them",
            left_out.total,
            kinds.join(", ")
        );
    }
    if left_out.earlier_records > 0 {
        println!(
            "left out: {} earlier record(s) of a block or a ref-state that a later record of the same id replaces; `prikk verify` judges the later one",
            left_out.earlier_records
        );
    }
    for caution in &left_out.cautions {
        println!("note: {caution}");
    }
    if left_out.taken_back_claims > 0 {
        println!(
            "left out: {} claim(s) of work taken back (`prikk sync unaccept`), with the patches and blobs only they reach (counted above); a repository made from this archive does not have them, and a copy of .prikk/ keeps them",
            left_out.taken_back_claims
        );
    }
    if left_out.accepted_unsealed_patches > 0 {
        println!(
            "accepted, not sealed: {} patch(es) are carried; `prikk sync pending` lists them",
            left_out.accepted_unsealed_patches
        );
    }
}

/// 0.72.0 Series 3 (RFC 175 §3): **pending work under a retired AUTHOR key travels in the archive, and what receives it calls it `sound` unless it was given this repository's trust record first.** Said
/// in text only when it is so (JSON is not changed); counted inside the export's own locks, from the list the line above it counts. The two commands are the ones the guide's restore prints, in the order `trust import` needs (a fresh repository).
fn print_pending_under_retired_keys(left_out: &prikk_store::ArchiveLeftOut) {
    for (key_id, count) in &left_out.pending_under_retired_keys {
        println!(
            "retired key: {count} of those pending patch(es) are under the retired author key {key_id}. A repository made from this archive calls them sound unless it is given this repository's trust record first: `prikk trust export <file>` here; there, `prikk format upgrade --to 12` (a new repository is format 10, and a record that retires an author key needs 12), then `prikk trust import <file>`, before `prikk archive import`"
        );
    }
}

fn print_export_report_json(report: &prikk_store::ArchiveExportReport, output: &std::path::Path) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"prepo-export-report-v1\",\n");
    json.push_str("  \"ok\": true,\n");
    json.push_str(&format!(
        "  \"output\": {},\n",
        escape_json_string(&output.display().to_string())
    ));
    json.push_str(&format!(
        "  \"repository_format\": {},\n",
        report.repository_format
    ));
    json.push_str(&format!(
        "  \"tool_version\": {},\n",
        escape_json_string(&report.tool_version)
    ));
    json.push_str("  \"objects\": {\n");
    let object_lines: Vec<String> = report
        .object_counts
        .iter()
        .map(|(object_type, count)| {
            format!(
                "    {}: {count}",
                escape_json_string(&object_type.to_string())
            )
        })
        .collect();
    json.push_str(&object_lines.join(",\n"));
    json.push_str("\n  },\n");
    json.push_str("  \"refs\": {\n");
    json.push_str(&format!(
        "    \"local_branches\": {},\n    \"tags\": {},\n    \"received\": {}\n",
        report.local_branches, report.tags, report.received_refs
    ));
    json.push_str("  },\n");
    let left_out = &report.left_out;
    let kinds: Vec<String> = left_out
        .by_kind
        .iter()
        .map(|(object_type, count)| {
            format!(
                "      {}: {count}",
                escape_json_string(&object_type.to_string())
            )
        })
        .collect();
    json.push_str(&format!(
        "  \"left_out\": {{\n    \"filtered\": {},\n    \"not_filtered_because\": {},\n    \"total\": {},\n    \"by_kind\": {{\n{}\n    }},\n    \"earlier_records\": {},\n    \"accepted_unsealed_patches\": {},\n    \"taken_back_claims\": {},\n    \"cautions\": [{}]\n  }},\n",
        left_out.filtered,
        left_out
            .not_filtered_because
            .as_deref()
            .map_or_else(|| "null".to_string(), escape_json_string),
        left_out.total,
        kinds.join(",\n"),
        left_out.earlier_records,
        left_out.accepted_unsealed_patches,
        left_out.taken_back_claims,
        left_out
            .cautions
            .iter()
            .map(|caution| escape_json_string(caution))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    json.push_str(&format!("  \"total_bytes\": {}\n", report.total_bytes));
    json.push_str("}\n");
    print!("{json}");
}

struct VerifyArgs {
    input: PathBuf,
    format_json: bool,
}

fn parse_verify_args(args: Vec<String>) -> std::result::Result<VerifyArgs, CliError> {
    let mut input = None;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "archive verify --format")?;
                match value.as_str() {
                    "json" => mark_seen(&mut format_json, "--format")?,
                    other => {
                        return Err(CliError::Usage(format!(
                            "archive verify --format does not support {other:?}"
                        )));
                    }
                }
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("archive verify", other));
            }
            _ => input.set_once("<file>", PathBuf::from(arg))?,
        }
    }
    let input =
        input.ok_or_else(|| CliError::Usage("archive verify requires <file>".to_string()))?;
    Ok(VerifyArgs { input, format_json })
}

/// Never writes anything, on any exit path (§9.4) -- this command only ever reads `parsed.input`,
/// plus, since 0.56.0 step 3i, the receiving repository's own adopted trust policy, read-only,
/// to classify each carried maintainer key's real status there (`classify_maintainer_key_statuses`'s
/// own doc comment). Opening that repository is new as of 3i; it was never opened at all before.
fn run_verify(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_verify_args(args)?;
    let file = std::fs::File::open(&parsed.input)
        .map_err(|err| crate::bounded_read::input_open_error("archive", &parsed.input, &err))?;
    let mut reader = std::io::BufReader::new(file);
    let report = prikk_store::verify_archive(&mut reader)
        .map_err(crate::bounded_read::input_decode_error)?;
    let key_statuses = classify_maintainer_key_statuses(root, &report.maintainer_keys);

    if parsed.format_json {
        print_verify_report_json(&report, &key_statuses);
    } else {
        print_verify_report(&report, &key_statuses);
    }

    if !report.is_internally_consistent() {
        Err(format!(
            "archive is not internally consistent: {}; the report above lists every finding",
            report.first_finding().unwrap_or_default()
        )
        .into())
    } else if !report.missing_content.is_empty() {
        // 0.72.0 (round 1 review, F1): the archive agrees with itself, and it is still **not one to rely on**: a script that keeps the
        // newest archive that verifies would delete the last sound one. `archive import` of it still succeeds (it did what it was asked).
        Err(format!(
            "the history this archive was made from needs {} content(s) the archive does not carry (see `missing content` above); \
             keep any older backup, and `prikk archive import` still takes this one",
            report.missing_content.len()
        )
        .into())
    } else {
        Ok(())
    }
}

/// 0.56.0 step 3i (#6), corrected by step 3i-b: the planeter letter's one field, `status`, for
/// each carried maintainer key -- classified against the *receiving* repository's own adopted
/// trust policy, never the archive's own carried policy (`prikk_store::verify_archive`'s own doc
/// comment: that module reports "internally consistent", never "trusted" -- trust is always the
/// receiver's). One of four fixed strings per key, in `report.maintainer_keys`'s own order:
/// - `"carried, not adopted"`, `"adopted"`, or `"carried, conflicts with an adopted key"` --
///   `prikk_store::classify_carried_key_against_repository`'s own three outcomes -- once a
///   repository opens and its trust policy loads;
/// - `"carried, not checked against a repository"` otherwise, for either of two distinct reasons,
///   now handled by one rule instead of two inconsistent ones (3i-b):
///   - **`root` holds no `.prikk` at all:** today's behaviour, unchanged, and silent -- nothing is
///     printed to stderr, since there genuinely is no repository to report as broken;
///   - **`root` holds `.prikk`, but `open_repository` fails on it, or it opens and
///     `load_maintainer_trust_policy_or_empty` fails:** the status is the same planeter string
///     (literally true: nothing *was* checked), but exactly one line is printed to stderr naming
///     that a repository is present and could not be read -- a corrupted `FORMAT` marker or a
///     damaged trust-policy container must never pass for "no repository here" by the user's own
///     reading of the report. This function no longer propagates either failure: `archive
///     verify`'s subject is the archive, and a broken *repository* -- only ever consulted for one
///     extra field -- must never stop the archive's own, already-computed report from printing,
///     or flip `run_verify`'s exit code away from the archive's own `is_internally_consistent()`.
///
/// Telling the two reasons apart uses the presence of `.prikk` on disk, a filesystem fact, never
/// error-message matching -- the same distinction `RepositoryLayout::new` itself draws
/// (`crates/prikk-store/src/foundation/layout.rs`) between `ErrorKind::NotFound` on
/// `.prikk`'s own `symlink_metadata` (no repository here) and every other outcome (a repository
/// is here, in whatever state). Mirrored exactly here, via `symlink_metadata` rather than the
/// coarser `Path::exists` (which follows symlinks differently), so this function classifies a
/// `.prikk` symlink exactly as `open_repository` itself would.
fn classify_maintainer_key_statuses(
    root: PathBuf,
    maintainer_keys: &[prikk_store::CarriedMaintainerKeySummary],
) -> Vec<&'static str> {
    fn not_checked(
        maintainer_keys: &[prikk_store::CarriedMaintainerKeySummary],
    ) -> Vec<&'static str> {
        maintainer_keys
            .iter()
            .map(|_| "carried, not checked against a repository")
            .collect()
    }

    let no_repository_here = matches!(
        std::fs::symlink_metadata(root.join(".prikk")),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound
    );
    if no_repository_here {
        return not_checked(maintainer_keys);
    }

    let layout = match crate::open_repository(root) {
        Ok(layout) => layout,
        Err(err) => {
            eprintln!(
                "a repository is here, but it could not be read ({}); carried keys were not \
                 checked against it",
                err.message()
            );
            return not_checked(maintainer_keys);
        }
    };
    let policy = match prikk_store::load_maintainer_trust_policy_or_empty(&layout) {
        Ok(policy) => policy,
        Err(err) => {
            eprintln!(
                "a repository is here, but it could not be read ({err}); carried keys were not \
                 checked against it"
            );
            return not_checked(maintainer_keys);
        }
    };
    maintainer_keys
        .iter()
        .map(|key| {
            prikk_store::classify_carried_key_against_repository(
                &policy,
                &key.key_id,
                &key.public_key_hex,
            )
            .as_str()
        })
        .collect()
}

/// 0.72.0 Series 1b: the lines that name a content the history needs and the archive does not carry, at most [`MISSING_CONTENT_LINES`] of them. Each says **which object, what needs
/// it**; the way out is the one sentence after them ([`missing_content_way_out`]).
const MISSING_CONTENT_LINES: usize = 10;

fn missing_content_lines(items: &[prikk_store::ArchiveMissingContent]) -> Vec<String> {
    let mut lines: Vec<String> = items
        .iter()
        .take(MISSING_CONTENT_LINES)
        .map(|item| {
            let needer = match item.block_id {
                Some(block) => format!(
                    "{} {} (the snapshot of block {block})",
                    item.needed_by_kind, item.needed_by
                ),
                None => format!("{} {}", item.needed_by_kind, item.needed_by),
            };
            let others = item.needed_by_count.saturating_sub(1);
            let and_others = if others == 0 {
                String::new()
            } else {
                format!(" and {others} more")
            };
            format!(
                "missing content: blob {} is needed by {needer}{and_others}, and is not in this archive",
                item.object_id
            )
        })
        .collect();
    if items.len() > MISSING_CONTENT_LINES {
        lines.push(format!(
            "missing content: and {} more blob(s) the history needs",
            items.len() - MISSING_CONTENT_LINES
        ));
    }
    lines
}

/// What to do about them, in one sentence that was walked on a built binary. It is not damage of the archive: it may be somebody's only backup.
fn missing_content_way_out(imported: bool) -> &'static str {
    if imported {
        "the repository this archive was made from had lost this content; the import succeeded, and `prikk verify` here fails until a sound copy of the history is imported over it \
         (`prikk archive import <a sound archive>`), then `prikk verify` must exit 0"
    } else {
        "the repository this archive was made from had lost this content, so the archive does not carry it; this is not damage of the archive and `prikk archive import` still succeeds, \
         after which `prikk verify` fails until a sound copy of the history is imported over it (`prikk archive import <a sound archive>`), then `prikk verify` must exit 0"
    }
}

fn print_verify_report(report: &prikk_store::ArchiveVerifyReport, key_statuses: &[&'static str]) {
    println!("repository format: {}", report.repository_format);
    println!("tool version: {}", display_bounded(&report.tool_version));
    println!("structurally sound: {}", report.structurally_sound);
    println!(
        "reference closure sound: {}",
        report.reference_closure_sound
    );
    let not_checked_count = report.not_checked_signatures.len();
    println!(
        "signatures checked: {}, not checked: {not_checked_count}",
        report.signatures_checked
    );
    for (key, status) in report.maintainer_keys.iter().zip(key_statuses) {
        println!(
            "maintainer key {} ({status}): {}",
            key.key_id, key.public_key_hex
        );
    }
    for line in &report.unresolvable_signatures {
        println!("unresolvable signature: {line}");
    }
    for line in &report.not_checked_signatures {
        println!("{line}");
    }
    for line in &report.damaged {
        println!("damaged: {line}");
    }
    for line in &report.interrupted_appends {
        println!("warning: {line}");
    }
    // 0.57.0 U4b: a carried patch this version's path rule cannot read, that no ref the archive carries reaches: held as an
    // unreached object (as the source's `verify` holds it), a warning and never a failure.
    for patch in &report.unreached_outside_version_rule {
        println!(
            "warning: patch {patch}: a path in it is outside what this version of prikk accepts; nothing this archive \
             carries reaches it, so it is held as an unreached object and this is not a failure"
        );
    }
    // RFC 164 Rule E, carried by the archive (0.52.0 step 0, Part C1 round 2, finding C1-4): the
    // store's own warning shape, not a second wording.
    for remnant in &report.unreferenced_remnants {
        println!(
            "{}",
            remnant_warning(
                &remnant.owner_object_id,
                &remnant.missing_role,
                &remnant.missing_object_id
            )
        );
    }
    for line in missing_content_lines(&report.missing_content) {
        println!("{line}");
    }
    if !report.missing_content.is_empty() {
        println!("note: {}", missing_content_way_out(false));
    }
    if let Some(note) = signature_not_checked_note(
        report.signatures_checked,
        not_checked_count,
        report.unresolvable_signatures.len(),
    ) {
        println!("note: {note}");
    }
    if let Some(note) = report.note {
        println!("note: {note}");
    }
}

/// External review 024: stripping (or swapping) the archive's own carried maintainer-key section
/// turns every signature into *"not checked"* -- correct per §9.4 (R2: trust is the receiver's,
/// never the archive's own), but a report that only ever printed `signatures checked: N` read
/// identically whether 0 of 16 or 16 of 16 signatures were actually checked against this
/// archive's own carried material. Both counts are now always shown together; this note explains
/// what a nonzero `not_checked` count means, only when there is one to explain.
fn signature_not_checked_note(
    checked: usize,
    not_checked: usize,
    unresolvable: usize,
) -> Option<String> {
    if not_checked == 0 {
        return None;
    }
    // Every count is of signatures (0.68.0), so the three add up to the signatures the archive carries.
    let total = checked + not_checked + unresolvable;
    Some(format!(
        "{checked} of {total} signatures were checked against this archive's own carried \
         material; {not_checked} are named above, one line each, and were not checked here. \
         After import, `prikk verify` in the repository names each signature's outcome"
    ))
}

fn missing_content_json(items: &[prikk_store::ArchiveMissingContent]) -> String {
    items
        .iter()
        .map(|item| {
            format!(
                "{{ \"object_id\": {}, \"object_type\": \"blob\", \"needed_by\": {}, \"needed_by_kind\": {}, \"block_id\": {}, \"needed_by_count\": {} }}",
                escape_json_string(&item.object_id.to_string()),
                escape_json_string(&item.needed_by.to_string()),
                escape_json_string(item.needed_by_kind),
                match item.block_id {
                    Some(id) => escape_json_string(&id.to_string()),
                    None => "null".to_string(),
                },
                item.needed_by_count
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn print_verify_report_json(
    report: &prikk_store::ArchiveVerifyReport,
    key_statuses: &[&'static str],
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"prepo-verify-report-v1\",\n");
    // `ok` is the answer to one question, and it is the exit code: false when the exit is 1 (F1: also for a content the history needs and the archive lacks).
    json.push_str(&format!(
        "  \"ok\": {},\n",
        report.is_internally_consistent() && report.missing_content.is_empty()
    ));
    json.push_str(&format!(
        "  \"repository_format\": {},\n",
        report.repository_format
    ));
    json.push_str(&format!(
        "  \"tool_version\": {},\n",
        escape_json_string(&report.tool_version)
    ));
    json.push_str(&format!(
        "  \"structure\": {{ \"ok\": {} }},\n",
        report.structurally_sound
    ));
    json.push_str(&format!(
        "  \"closure\": {{ \"ok\": {} }},\n",
        report.reference_closure_sound
    ));
    let unresolvable: Vec<String> = report
        .unresolvable_signatures
        .iter()
        .map(|line| escape_json_string(line))
        .collect();
    let not_checked: Vec<String> = report
        .not_checked_signatures
        .iter()
        .map(|line| escape_json_string(line))
        .collect();
    let not_checked_count = report.not_checked_signatures.len();
    let not_checked_note = signature_not_checked_note(
        report.signatures_checked,
        not_checked_count,
        report.unresolvable_signatures.len(),
    )
    .map(|note| escape_json_string(&note))
    .unwrap_or_else(|| "null".to_string());
    json.push_str(&format!(
        "  \"signatures\": {{ \"checked\": {}, \"not_checked_count\": {not_checked_count}, \
         \"unresolvable\": [{}], \"not_checked\": [{}], \"note\": {not_checked_note} }},\n",
        report.signatures_checked,
        unresolvable.join(", "),
        not_checked.join(", ")
    ));
    let damaged: Vec<String> = report
        .damaged
        .iter()
        .map(|line| escape_json_string(line))
        .collect();
    json.push_str(&format!("  \"damaged\": [{}],\n", damaged.join(", ")));
    let interrupted_appends: Vec<String> = report
        .interrupted_appends
        .iter()
        .map(|line| escape_json_string(line))
        .collect();
    json.push_str(&format!(
        "  \"interrupted_appends\": [{}],\n",
        interrupted_appends.join(", ")
    ));
    // Additive key (0.52.0 step 0, Part C1 round 2, finding C1-4): RFC 164 Rule E's harmless case,
    // carried by the archive, named structurally rather than left unreported.
    let unreferenced_remnants: Vec<String> = report
        .unreferenced_remnants
        .iter()
        .map(|remnant| {
            format!(
                "{{ \"owner_object_id\": {}, \"missing_role\": {}, \"missing_object_id\": {} }}",
                escape_json_string(&remnant.owner_object_id.to_string()),
                escape_json_string(&remnant.missing_role),
                escape_json_string(&remnant.missing_object_id.to_string())
            )
        })
        .collect();
    json.push_str(&format!(
        "  \"unreferenced_remnants\": [{}],\n",
        unreferenced_remnants.join(", ")
    ));
    // Additive key (0.57.0 U4b): carried patches outside this version's path rule that nothing the archive carries reaches.
    let unreached_outside_version_rule: Vec<String> = report
        .unreached_outside_version_rule
        .iter()
        .map(|id| escape_json_string(&id.to_string()))
        .collect();
    json.push_str(&format!(
        "  \"unreached_outside_version_rule\": [{}],\n",
        unreached_outside_version_rule.join(", ")
    ));
    // Additive key (0.72.0 Series 1b): the contents the history needs and the archive does not carry. Not damage.
    json.push_str(&format!(
        "  \"missing_content\": [{}],\n",
        missing_content_json(&report.missing_content)
    ));
    let maintainer_keys: Vec<String> = report
        .maintainer_keys
        .iter()
        .zip(key_statuses)
        .map(|(key, status)| {
            format!(
                "{{ \"key_id\": {}, \"public_key\": {}, \"status\": {} }}",
                escape_json_string(&key.key_id),
                escape_json_string(&key.public_key_hex),
                escape_json_string(status)
            )
        })
        .collect();
    json.push_str(&format!(
        "  \"maintainer_keys\": [{}],\n",
        maintainer_keys.join(", ")
    ));
    json.push_str(&format!(
        "  \"note\": {}\n",
        match report.note {
            Some(note) => escape_json_string(note),
            None => "null".to_string(),
        }
    ));
    json.push_str("}\n");
    print!("{json}");
}

struct ImportArgs {
    input: PathBuf,
    adopt: bool,
    allow_non_fast_forward: bool,
    format_json: bool,
}

fn parse_import_args(args: Vec<String>) -> std::result::Result<ImportArgs, CliError> {
    let mut input = None;
    let mut adopt = false;
    let mut allow_non_fast_forward = false;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--adopt" => mark_seen(&mut adopt, "--adopt")?,
            "--allow-non-fast-forward" => {
                mark_seen(&mut allow_non_fast_forward, "--allow-non-fast-forward")?
            }
            "--format" => {
                let value = flag_value(&mut iter, "archive import --format")?;
                match value.as_str() {
                    "json" => mark_seen(&mut format_json, "--format")?,
                    other => {
                        return Err(CliError::Usage(format!(
                            "archive import --format does not support {other:?}"
                        )));
                    }
                }
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("archive import", other));
            }
            _ => input.set_once("<file>", PathBuf::from(arg))?,
        }
    }
    let input =
        input.ok_or_else(|| CliError::Usage("archive import requires <file>".to_string()))?;
    Ok(ImportArgs {
        input,
        adopt,
        allow_non_fast_forward,
        format_json,
    })
}

/// `prikk archive import <file> [--adopt] [--allow-non-fast-forward] [--format json]`
/// (§9.8/§9.9; the second flag, 0.56.0 step 3c). Opens the destination repository and reads
/// `parsed.input` -- every refusal before the journal's own first write leaves the repository
/// untouched (§9.1/§9.5); past it, see `import_archive`'s own doc comment.
fn run_import(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let parsed = parse_import_args(args)?;
    let layout = crate::open_repository(root)?;
    let file = std::fs::File::open(&parsed.input)
        .map_err(|err| crate::bounded_read::input_open_error("archive", &parsed.input, &err))?;
    let mut reader = std::io::BufReader::new(file);
    let mut options = ArchiveImportOptions::default();
    options.adopt = parsed.adopt;
    options.allow_non_fast_forward = parsed.allow_non_fast_forward;
    // 0.56.0 step W3c-5 (R3, RFC 151 §2.1): `prikk-store` never reads the current-branch pointer, so the CLI hands it the reader, as a
    // field on `options`. 0.64.0 Series 2d C1: the import calls it under its active lock.
    options.current_branch = Some(crate::current_branch::defaulted_current_branch);
    let retired_baseline = prikk_store::RetiredWorkBaseline::take(&layout);
    let report = prikk_store::import_archive(&layout, &mut reader, &options).map_err(|err| {
        // 0.60.0 J-1a: classified by variant, by the one function the importers share; the message is `err`'s own text, as before.
        // 0.64.0 Series 2f J1: a held lock keeps `lock-conflict`.
        let plain = crate::bounded_read::keeping_a_lock_conflicts_id(err.clone());
        crate::bundle::classified_importer_error(&err, "archive-import", plain)
    })?;

    // 0.67.0 Series 3 E: whether this repository has adopted a maintainer key decides what `verify` does with untrusted history, so the note
    // says which (measured: with none adopted, `verify` exits 1).
    let key_adopted = prikk_store::load_maintainer_trust_policy(&layout).is_ok();
    if parsed.format_json {
        print_import_report_json(&report, key_adopted);
    } else {
        print_import_report(&report, key_adopted);
    }
    // 0.58.0 R2: stderr, after the report, in both formats: JSON on stdout is unchanged.
    crate::warn_adopted_history(report.adopted_history_notes.iter());
    for landing in report
        .landing_outcomes
        .iter()
        .filter(|landing| landing.adopted)
    {
        for line in
            crate::trust_author::retired_work_lines(&layout, &landing.landed_as, &retired_baseline)
        {
            eprintln!("{line}");
        }
    }
    // 0.72.0 Series 1b: stderr as well, in both formats: the import succeeded, and says what the repository now misses.
    for line in missing_content_lines(&report.missing_content) {
        eprintln!("{line}");
    }
    if !report.missing_content.is_empty() {
        eprintln!("note: {}", missing_content_way_out(true));
    }
    Ok(())
}

fn print_import_report(report: &prikk_store::ArchiveImportReport, key_adopted: bool) {
    println!("resumed: {}", report.resumed);
    for (object_type, count) in &report.written_object_counts {
        println!("  written {object_type}: {count}");
    }
    for (object_type, count) in &report.merged_object_counts {
        if *count > 0 {
            println!("  merged {object_type}: {count}");
        }
    }
    for dropped in &report.dropped_signatures {
        println!(
            "dropped signature: {} {} by key {} ({})",
            dropped.object_type,
            dropped.object_id,
            dropped.key_id,
            dropped.reason.describe()
        );
    }
    println!("author keys recorded: {}", report.recorded_author_key_count);
    for landing in &report.landing_outcomes {
        if !landing.landed {
            println!(
                "{}: not landed -- {} (would have landed RefState {})",
                landing.ref_name,
                landing
                    .remote_reason
                    .as_deref()
                    .unwrap_or("collides with another ref"),
                landing
                    .collision_target
                    .map(|id| id.to_string())
                    .unwrap_or_default()
            );
        } else if landing.already_here {
            // 0.70.0 Series 4c, 4.3 and 4c-fix 3.1: a local ref of this name holds what the archive's ref names: a tag at the same block, a branch at the same tip, or a branch
            // ahead of it (its class is `rollback`: the archive's tip is a strict ancestor of the local one). Nothing was adopted and nothing written, so there is no received
            // pointer to compare (no `class` line, as an adopting `bundle import` of a branch already held prints none).
            let holds = if landing.ref_name.starts_with("tags/") {
                format!("the local tag {} names this block", landing.ref_name)
            } else if landing.class == prikk_store::BundleConnectivityClass::Rollback {
                format!(
                    "the local branch {} already contains this tip",
                    landing.ref_name
                )
            } else {
                format!("the local branch {} is at this tip", landing.ref_name)
            };
            println!(
                "{}: already here ({holds}; nothing was written for it)",
                landing.ref_name
            );
            continue;
        } else if landing.adopted {
            // 0.56.0 step W3c-5b (defect 2): named separately from `remote_reason` (a different
            // situation -- see `LandingOutcome::completed_by_interrupted_run`'s own doc comment)
            // so a resumed import never reports a genuinely completed adoption as though this
            // call just performed it.
            // 0.69.0 Series 5b, D2: a tag adopts too, and is named as one.
            let noun = if landing.ref_name.starts_with("tags/") {
                "tag"
            } else {
                "branch"
            };
            if landing.completed_by_interrupted_run {
                println!(
                    "{}: adopted as a local {noun} (completed by an earlier, interrupted run of \
                     this import)",
                    landing.ref_name
                );
            } else if let Some(reason) = &landing.remote_reason {
                println!("{}: adopted as a local {noun} ({reason})", landing.ref_name);
            } else {
                println!("{}: adopted as a local {noun}", landing.ref_name);
            }
        } else if let Some(reason) = &landing.remote_reason {
            println!(
                "{}: landed as {} (not adopted -- {reason})",
                landing.ref_name, landing.landed_as
            );
        } else {
            println!("{}: landed as {}", landing.ref_name, landing.landed_as);
        }
        // 0.56.0 step 3c2 (R2): the same `class`/`ref state chain` lines `bundle import`'s own
        // plain-text form already prints (3a), per landing here rather than once for the whole
        // report.
        println!("  class: {}", landing.class.as_str());
        if let Some(chain) = landing.ref_state_chain {
            println!("  ref state chain: {}", chain.as_str());
        }
    }
    if let Some(note) = publication_trust_note(&report.landing_outcomes, key_adopted) {
        println!("note: {note}");
    }
    println!("already imported: {}", report.already_imported);
    crate::say_removed_stale_temporaries(report.removed_stale_temporaries);
    // 0.56.0 step W3c-5 (R3): an adopted landing onto the current branch materializes it into the
    // worktree too -- the same shape `branch create --from`'s and `merge --into`'s own output
    // already use for their own written/unchanged/deleted counts.
    if report.materialized_into_worktree {
        crate::warn_anchor_fallbacks(report.materialization_anchor_fallback.iter());
        crate::say_removed_temporaries(report.materialized_removed_temporaries);
        println!(
            "materialized into the worktree: files written: {}, unchanged: {}, deleted: {}",
            report.materialized_written_files,
            report.materialized_unchanged_files,
            report.materialized_deleted_files,
        );
    }
}

/// I-F item 1: names every **planned** entry (landed or not) whose own tip carries no maintainer
/// signature this destination repository already trusts (`LandingOutcome::publication_trusted`,
/// checked against the destination's own adopted policy -- not merely "was `--adopt` used").
/// I-E's own narrower rule (landed refs only) missed a collided received pointer: it loses I-C's
/// own landing-collision rule and is never written as a ref, but its own object was still
/// imported by stage 1, and the destination's own `prikk verify` checks it regardless of whether
/// any ref names it -- so a user who did nothing unusual got a failing `verify` with no warning
/// at all about why. Each entry names its own signing key id(s)
/// (`LandingOutcome::signing_key_ids`), so `trust maintainer add` has something concrete to act
/// on (`verify`'s own lines name only object ids, never a key id). The `--adopt` hint is given
/// only when at least one named entry is the exporter's own ([`prikk_store::LandingOrigin::
/// Local`]) -- a received pointer can never be adopted, so the hint must never be offered for one
/// alone.
fn publication_trust_note(
    landing_outcomes: &[prikk_store::LandingOutcome],
    key_adopted: bool,
) -> Option<String> {
    let untrusted: Vec<&prikk_store::LandingOutcome> = landing_outcomes
        .iter()
        .filter(|landing| !landing.publication_trusted)
        .collect();
    if untrusted.is_empty() {
        return None;
    }
    let adopt_hint_applies = untrusted
        .iter()
        .any(|landing| landing.origin == prikk_store::LandingOrigin::Local);
    let mut parts: Vec<String> = untrusted
        .iter()
        .map(|landing| {
            let keys = if landing.signing_key_ids.is_empty() {
                "an unrecorded key".to_string()
            } else {
                landing.signing_key_ids.join(", ")
            };
            if landing.landed {
                format!(
                    "{} landed, signed by {keys}, not yet trusted",
                    landing.ref_name
                )
            } else {
                format!(
                    "{} imported without a ref (the exporter's own ref holds the name), signed \
                     by {keys}, not yet trusted",
                    landing.ref_name
                )
            }
        })
        .collect();
    // 0.67.0 Series 3 E: the object of `reports` ("reports it", "reports them"), not a possessive.
    let pronoun = if untrusted.len() == 1 { "it" } else { "them" };
    let distinct_key_count = untrusted
        .iter()
        .flat_map(|landing| landing.signing_key_ids.iter())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let (key_noun, once_clause) = if distinct_key_count == 1 {
        ("key", "once it is")
    } else {
        ("keys", "once they are")
    };
    // 0.67.0 Series 3 E: "(it does not fail)" held only where a maintainer key is adopted; with none, `verify` exits 1 on the policy.
    let verify_says = if key_adopted {
        format!(
            "`prikk verify` reports {pronoun} as received history that is not verified, and still exits 0, until `prikk trust maintainer add --key-id <id> --public-key <hex>` \
             adopts the signing {key_noun}"
        )
    } else {
        format!(
            "`prikk verify` exits 1 while no maintainer key is adopted here, and once one is, reports {pronoun} as received history that is \
             not verified until `prikk trust maintainer add --key-id <id> --public-key <hex>` adopts the signing {key_noun}"
        )
    };
    parts.push(if adopt_hint_applies {
        format!("{verify_says} (or re-run with --adopt {once_clause})")
    } else {
        verify_says
    });
    Some(parts.join("; "))
}

fn print_import_report_json(report: &prikk_store::ArchiveImportReport, key_adopted: bool) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"prepo-import-report-v1\",\n");
    json.push_str("  \"ok\": true,\n");
    json.push_str(&format!("  \"resumed\": {},\n", report.resumed));
    json.push_str("  \"written_objects\": {\n");
    let written_lines: Vec<String> = report
        .written_object_counts
        .iter()
        .map(|(object_type, count)| {
            format!(
                "    {}: {count}",
                escape_json_string(&object_type.to_string())
            )
        })
        .collect();
    json.push_str(&written_lines.join(",\n"));
    json.push_str("\n  },\n");
    json.push_str("  \"merged_objects\": {\n");
    let merged_lines: Vec<String> = report
        .merged_object_counts
        .iter()
        .map(|(object_type, count)| {
            format!(
                "    {}: {count}",
                escape_json_string(&object_type.to_string())
            )
        })
        .collect();
    json.push_str(&merged_lines.join(",\n"));
    json.push_str("\n  },\n");
    let dropped_lines: Vec<String> = report
        .dropped_signatures
        .iter()
        .map(|dropped| {
            format!(
                "{{ \"object_type\": {}, \"object_id\": {}, \"key_id\": {}, \"reason\": {} }}",
                escape_json_string(&dropped.object_type.to_string()),
                escape_json_string(&dropped.object_id.to_string()),
                escape_json_string(&dropped.key_id),
                escape_json_string(dropped.reason.describe_for_json())
            )
        })
        .collect();
    json.push_str(&format!(
        "  \"dropped_signatures\": [{}],\n",
        dropped_lines.join(", ")
    ));
    json.push_str(&format!(
        "  \"recorded_author_key_count\": {},\n",
        report.recorded_author_key_count
    ));
    let landing_lines: Vec<String> = report
        .landing_outcomes
        .iter()
        .map(|landing| {
            format!(
                "{{ \"ref_name\": {}, \"landed_as\": {}, \"adopted\": {}, \"remote_reason\": {}, \
                 \"landed\": {}, \"collision_target\": {}, \"publication_trusted\": {}, \
                 \"class\": {}, \"ref_state_chain\": {}, \"completed_by_interrupted_run\": {}, \"already_here\": {} }}",
                escape_json_string(&landing.ref_name),
                escape_json_string(&landing.landed_as),
                landing.adopted,
                match &landing.remote_reason {
                    Some(reason) => escape_json_string(reason),
                    None => "null".to_string(),
                },
                landing.landed,
                match landing.collision_target {
                    Some(id) => escape_json_string(&id.to_string()),
                    None => "null".to_string(),
                },
                landing.publication_trusted,
                // 0.56.0 step 3c2 (R2): additive, the same `class`/`ref_state_chain` field names
                // and values `bundle-import-report-v1`/`bundle-preview-v1` already carry.
                escape_json_string(landing.class.as_str()),
                match landing.ref_state_chain {
                    Some(chain) => escape_json_string(chain.as_str()),
                    None => "null".to_string(),
                },
                // 0.56.0 step W3c-5b (defect 2): additive -- see `LandingOutcome::
                // completed_by_interrupted_run`'s own doc comment.
                landing.completed_by_interrupted_run,
                // 0.70.0 Series 4c, 4.3: additive -- see `LandingOutcome::already_here`'s own doc comment.
                landing.already_here,
            )
        })
        .collect();
    json.push_str(&format!(
        "  \"landings\": [{}],\n",
        landing_lines.join(", ")
    ));
    json.push_str(&format!(
        "  \"note\": {},\n",
        if let Some(note) = publication_trust_note(&report.landing_outcomes, key_adopted) {
            escape_json_string(&note)
        } else {
            "null".to_string()
        }
    ));
    json.push_str(&format!(
        "  \"already_imported\": {},\n",
        report.already_imported
    ));
    // Additive key (0.72.0 Series 1b): the contents the imported history needs and the archive did not carry.
    json.push_str(&format!(
        "  \"missing_content\": [{}],\n",
        missing_content_json(&report.missing_content)
    ));
    // 0.56.0 step W3c-5 (R3): additive, never read by a prior consumer -- an adopted landing onto
    // the current branch also materializes it into the worktree.
    crate::warn_anchor_fallbacks(report.materialization_anchor_fallback.iter());
    crate::say_removed_temporaries(report.materialized_removed_temporaries);
    crate::say_removed_stale_temporaries(report.removed_stale_temporaries);
    json.push_str(&format!(
        "  \"materialized_into_worktree\": {},\n",
        report.materialized_into_worktree
    ));
    json.push_str(&format!(
        "  \"materialized_written_files\": {},\n",
        report.materialized_written_files
    ));
    json.push_str(&format!(
        "  \"materialized_unchanged_files\": {},\n",
        report.materialized_unchanged_files
    ));
    json.push_str(&format!(
        "  \"materialized_deleted_files\": {}\n",
        report.materialized_deleted_files
    ));
    json.push_str("}\n");
    print!("{json}");
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{run_export, signature_not_checked_note};

    /// External review 024: when every signature was checked, there is nothing to explain.
    #[test]
    fn no_note_when_nothing_is_unchecked() {
        assert_eq!(signature_not_checked_note(3, 0, 0), None);
    }

    /// The reviewer's own stripped-key-section shape: `checked: 0, not_checked: 1` (singular,
    /// matching the store-level test `archive::verify::tests::
    /// verify_shows_both_signature_counts_when_the_key_section_is_stripped`). The note must state
    /// both halves of the real total, and that the receiver's own `verify` is the real check.
    #[test]
    fn note_names_both_counts_when_the_key_section_is_stripped() {
        let note = signature_not_checked_note(0, 1, 0).expect("a note when not_checked > 0");
        assert!(
            note.contains("0 of 1 signatures were checked"),
            "note: {note}"
        );
        assert!(
            note.contains("1 are named above, one line each, and were not checked here"),
            "note: {note}"
        );
    }

    /// A partial case: some checked, some not -- the counts must still both appear, against the
    /// real total (checked + not_checked), not just the not_checked count alone.
    #[test]
    fn note_names_both_counts_in_a_partial_case() {
        let note = signature_not_checked_note(5, 2, 1).expect("a note when not_checked > 0");
        assert!(
            note.contains("5 of 8 signatures were checked"),
            "note: {note}"
        );
        assert!(
            note.contains("2 are named above, one line each"),
            "note: {note}"
        );
    }

    /// 0.52.0 step 1 Part A, item 4: the trailing clause -- *"not a weaker check, the step that was
    /// always going to check them for real"* -- is redundant with the sentence before it, which
    /// already says the receiver's own `verify` is the real check. Shown red on the code before this
    /// part (the clause was still there) and green after.
    #[test]
    fn note_drops_the_redundant_trailing_clause() {
        let note = signature_not_checked_note(0, 1, 0).expect("a note when not_checked > 0");
        assert!(
            !note.contains("not a weaker check"),
            "the trailing clause must be gone: {note}"
        );
        assert!(
            note.ends_with("names each signature's outcome"),
            "the note must end with the sentence that already said it all: {note}"
        );
    }

    /// 0.52.0 step 1 Part A round 2 (A-2): through the real `run_export` path, including the real
    /// `durable_output::write_new_file_durably_streaming` wrapper -- not the library-level
    /// `export_archive`, which never touches a path at all (it writes to a caller-supplied
    /// `Write`). The bound is lowered on this thread only (`feature = "test-support"`), so an over-
    /// bound record can be a tiny, ordinary `Patch` rather than a real 257 MiB object.
    #[test]
    fn archive_export_writes_nothing_at_the_destination_when_an_object_is_over_bound() {
        let dir = std::env::temp_dir().join(format!(
            "cli-archive-export-over-bound-nothing-written-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create the repo root dir");
        let layout = prikk_store::RepositoryLayout::init(&dir).expect("init");
        let mut object_store = prikk_store::FileObjectStore::new(layout.clone());
        let payload = prikk_object::PatchPayload {
            operations: vec![prikk_object::Operation {
                op_seq: 1,
                op_id: None,
                preconditions: Vec::new(),
                kind: prikk_object::OperationKind::CreateFile(prikk_object::CreateFile {
                    path: "a.txt".to_string(),
                    node_id: prikk_object::NodeId::from_bytes([0x61; 32]),
                    blob_id: prikk_object::ObjectId::from_bytes([0x62; 32]),
                    mode: 0o100_644,
                }),
            }],
            intent: None,
            preconditions: Vec::new(),
            purpose: prikk_object::PatchPurpose::Normal,
            message: None,
        };
        let bytes =
            prikk_object::CanonicalEncode::to_canonical_bytes(&payload).expect("encode patch");
        let envelope =
            prikk_object::ObjectEnvelope::unsigned(prikk_object::ObjectType::Patch, 1, bytes);
        prikk_store::ObjectWriter::write_object(&mut object_store, &envelope)
            .expect("write a real, ordinary-sized patch");
        // 0.73.0 part 5: the export judges the bytes it is about to write, and nothing reaches this patch, so it would be left out and not judged. A damaged record makes the walk
        // untrustworthy (the export then writes everything, so everything is judged); the body is damaged, not the header the judge reads.
        let container = dir.join(".prikk/containers/patch/a.container");
        let mut damaged = std::fs::read(&container).expect("read the patch container");
        *damaged.get_mut(60).expect("a record body") ^= 1;
        std::fs::write(&container, damaged).expect("damage the patch record");

        prikk_store::lower_object_over_bound_threshold_for_test(4);

        let output = dir.join("out.archive");
        let result = run_export(dir.clone(), vec![output.to_str().unwrap().to_string()]);

        prikk_store::clear_object_over_bound_threshold_for_test();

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
                .any(|name| name.to_string_lossy().contains("out.archive")),
            "no temporary file naming the destination may remain: {siblings:?}"
        );
    }
}
