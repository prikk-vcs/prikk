//! `prikk trust author list [--format json]` (0.70.0 Series 1a, K1): every author key id this repository has recorded, with the public key(s), read only.
//!
//! **What the list is: keys recorded on first sight, bound to their id for this repository, and conferring no authority.** A key is recorded by the authoring path (or a
//! `sync accept`, `bundle import` or `archive import` that carried it) and checked against nothing: the list exists so that a first sighting can be compared out of band
//! with `prikk key public --role author` on the author's machine. It adopts nothing, trusts nothing and writes nothing.
//!
//! **One entry per id** (`trust-author-list-v1`): the ids are unique and `public_keys` is an array, sorted, never empty. An id has two keys only in the legacy state
//! (`author_key_index.rs`'s module doc); an API that listed one row per pair would let a reader who builds a map by id drop one of the two silently.

use prikk_store::{
    AuthorKeyRetirement, AuthorRetirementOutcome, AuthorRetirementPlan, RecordedAuthorKeys,
    recorded_author_keys,
};

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::output::verification::escape_json_string;
use crate::stdout::println;

/// What the list is, in one sentence: its first line.
const WHAT_IT_IS: &str = "author keys recorded on first sight, bound to their id for this repository, and conferring no authority";

/// `trust author list [--format json]`.
pub(crate) fn run_list(args: &mut std::vec::IntoIter<String>) -> Result<(), CliError> {
    let mut format_json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(args, "trust author list --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "trust author list --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other => return Err(unknown_argument("trust author list", other)),
        }
    }
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    let keys = recorded_author_keys(&layout).map_err(CliError::from)?;
    // The chain is read once for the whole list.
    let asked: Vec<(String, Vec<String>)> = keys
        .iter()
        .map(|entry| (entry.key_id.clone(), entry.public_keys.clone()))
        .collect();
    let answers = prikk_store::author_keys_retirements(&layout, &asked).map_err(CliError::from)?;
    let retired: std::collections::BTreeMap<String, AuthorKeyRetirement> = keys
        .iter()
        .zip(answers)
        .filter_map(|(entry, gone)| gone.map(|gone| (entry.key_id.clone(), gone)))
        .collect();
    // 0.73.0: and the keys the trust record retires that no work has shown here yet, as retired
    let unseen =
        prikk_store::author_retirements_not_shown(&layout, &asked).map_err(CliError::from)?;
    if format_json {
        print_json(&keys, &retired, &unseen);
    } else {
        print_text(&keys, &retired, &unseen);
    }
    Ok(())
}

/// The usage error for `trust author` with anything but `list` and `retire`.
pub(crate) fn usage() -> CliError {
    CliError::Usage(
        "usage: prikk trust author list [--format json] | prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]"
            .to_string(),
    )
}

/// **The two steps to a new AUTHOR key, with the paths this machine uses** (0.72.0): move the key's two files out of that folder, then the route to a new key **of the platform where
/// this is printed** (`prikk_store::new_key_command_at`: `key generate --out <seed path>` on Unix, which names the role by the file's name inside the key folder; on Windows, where `--out`
/// refuses, `key generate` and where to save what it prints). On Unix the second step alone refuses, because the files exist (measured on 0.71.0), so the sentence gives both. `None`
/// where the key directory cannot be named.
pub(crate) fn steps_to_a_new_key() -> Option<String> {
    let seed = crate::key_material::seed_path(crate::key_material::Role::Author).ok()?;
    let key_id = crate::key_material::key_id_path(&seed);
    let (seed_text, key_id_text) = (quoted(&seed), quoted(&key_id));
    Some(format!(
        "to use a new key: move {seed_text} and {key_id_text} out of that folder, then run {}",
        prikk_store::new_key_command_at(&seed_text, &key_id_text)
    ))
}

/// A path as it is typed: in double quotes where it holds a space.
fn quoted(path: &std::path::Path) -> String {
    let text = path.display().to_string();
    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text
    }
}

/// What `commit` and `rollback-draft` say when the store refuses a retired AUTHOR key (`author-key-retired`): the store's refusal made whole with the key's files by path.
pub(crate) fn retired_key_sentence(key_id: &str, verb: &str) -> String {
    let steps = steps_to_a_new_key().unwrap_or_else(|| {
        format!(
            "`prikk key status --role author` names the key's files; once they are moved away, {}",
            prikk_store::new_key_to_path(prikk_store::NewKeyRole::Author)
        )
    });
    format!(
        "author key {key_id} was retired in this repository, so {verb} will not sign with it; {steps}. Nothing was written"
    )
}

/// Whether `err` is the store's refusal of a retired AUTHOR key.
pub(crate) fn is_the_retired_key_refusal(err: &prikk_error::PrikkError) -> bool {
    matches!(
        err,
        prikk_error::PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named { id },
            ..
        } if *id == prikk_store::AUTHOR_KEY_RETIRED_REFUSAL
    )
}

/// `trust author retire --key-id ID [--reason TEXT] [--plan-only]` (0.72.0): one unsigned record of the trust chain; reads no seed, asks nothing. `--plan-only` writes nothing and is where the
/// advice stands that is only true before.
pub(crate) fn run_retire(args: &mut std::vec::IntoIter<String>) -> Result<(), CliError> {
    let mut key_id = None;
    let mut reason = None;
    let mut plan_only = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--plan-only" => mark_seen(&mut plan_only, "--plan-only")?,
            "--key-id" => {
                let value = flag_value(args, "--key-id")?;
                key_id.set_once("--key-id", value)?;
            }
            "--reason" => {
                let value = flag_value(args, "--reason")?;
                reason.set_once("--reason", value)?;
            }
            other => return Err(unknown_argument("trust author retire", other)),
        }
    }
    let key_id = key_id
        .ok_or_else(|| CliError::Usage("trust author retire requires --key-id".to_string()))?;
    let layout = crate::open_repository(crate::args::current_dir()?)?;
    if plan_only {
        let plan = prikk_store::plan_author_retirement(&layout, &key_id).map_err(CliError::from)?;
        if plan.retired_already {
            println!("nothing to plan: {}", already_retired(&plan));
        } else {
            print_plan(&plan, true);
        }
        return Ok(());
    }
    let done =
        prikk_store::retire_author_key(&layout, &key_id, reason.as_deref()).map_err(|err| {
            CliError::from(prikk_store::refine_incomplete_publication(
                &layout, err, None,
            ))
        })?;
    match done.outcome {
        AuthorRetirementOutcome::NothingToDo => {
            println!("nothing to do: {}", already_retired(&done.plan));
        }
        _ => {
            print_plan(&done.plan, false);
            println!("trust tip: {}", done.trust_tip);
        }
    }
    Ok(())
}

fn already_retired(plan: &AuthorRetirementPlan) -> String {
    format!(
        "author key {} (key {}) is retired here already; there is no second retirement and no un-retire",
        plan.key_id, plan.public_key
    )
}

/// **Whether the key this machine signs with is the one the plan retires** (by id, or by the key itself): the steps to a new key are for this machine only when it is. The laptop's key
/// retired from the desktop leaves the desktop's own sound key alone (review H1).
fn this_machine_signs_with(plan: &AuthorRetirementPlan) -> bool {
    crate::key_material::status(crate::key_material::Role::Author).is_ok_and(|status| {
        status.key_id == plan.key_id
            || status.public_key_hex().as_deref() == Some(plan.public_key.as_str())
    })
}

fn patches(count: usize) -> String {
    format!("{count} patch(es)")
}

/// The plan, and (`planning` false) what the run prints after it wrote: the same counts, **without the advice that is only true before**.
fn print_plan(plan: &AuthorRetirementPlan, planning: bool) {
    let key_id = &plan.key_id;
    let will_read = plan.queued + plan.pending + plan.received;
    let refs = if plan.point_refs.is_empty() {
        "no local ref".to_string()
    } else {
        plan.point_refs.join(", ")
    };
    if planning {
        println!("plan: retire author key {key_id} from now");
    } else {
        println!("retired author key {key_id} from now");
    }
    println!(
        "  {} {} already on a local branch ({refs})",
        if planning {
            "stays sound:"
        } else {
            "stay sound:"
        },
        patches(plan.stay_sound)
    );
    if will_read == 0 {
        println!(
            "  will read retired: none is queued, pending or on a received branch ({} on a local branch)",
            plan.stay_sound
        );
    } else {
        println!(
            "  {} {} under this key that are not: {} queued, {} pending, {} received",
            if planning {
                "will read retired:"
            } else {
                "now read retired:"
            },
            patches(will_read),
            plan.queued,
            plan.pending,
            plan.received
        );
        if planning {
            if plan.queued > 0 {
                println!(
                    "  to keep a queued one sound, seal it before you run this: `prikk seal` (`prikk status` lists them)"
                );
            }
            if plan.pending > 0 {
                println!(
                    "  to keep a pending one sound, seal it first: `prikk sync seal <ref> --claim <claim id>` (`prikk sync pending --format json` names the claim)"
                );
            }
        }
    }
    println!(
        "  `retired` is shown beside the work and refuses nothing: `verify` prints nothing for it, and whoever seals it decides"
    );
    println!(
        "  from then on `commit` and `rollback-draft` will not sign with this key, and there is no un-retire; a key retired by mistake is replaced by a new one, and what it signed stays as it is"
    );
    println!(
        "  this repository only: your other machines, and anybody you sent work to, still call this key's work sound until they run it too"
    );
    println!(
        "  work of this key that is already on one of your branches stays sound, whoever wrote it"
    );
    if !planning && this_machine_signs_with(plan) {
        if let Some(steps) = steps_to_a_new_key() {
            println!("  {steps}");
        }
    }
}

fn print_text(
    keys: &[RecordedAuthorKeys],
    retired: &std::collections::BTreeMap<String, AuthorKeyRetirement>,
    unseen: &[prikk_store::UnseenRetiredAuthor],
) {
    println!("{WHAT_IT_IS}.");
    if keys.is_empty() && unseen.is_empty() {
        println!("no author keys are recorded here");
        return;
    }
    let mut two_keys = false;
    for entry in keys {
        let marked = entry.public_keys.len() > 1;
        two_keys |= marked;
        let retired_note = if retired.contains_key(&entry.key_id) {
            "  (retired)"
        } else {
            ""
        };
        for key in &entry.public_keys {
            if marked {
                println!(
                    "  {}  {key}  (two keys recorded for this id){retired_note}",
                    entry.key_id
                );
            } else {
                println!("  {}  {key}{retired_note}", entry.key_id);
            }
        }
    }
    for gone in unseen {
        println!(
            "  {}  {}  (retired; no work of it has been seen here)",
            gone.key_id, gone.public_key
        );
    }
    if two_keys {
        println!(
            "two different keys are recorded for an id marked above: compare each with `prikk key public --role author` on the author's machine"
        );
    }
}

fn print_json(
    keys: &[RecordedAuthorKeys],
    retired: &std::collections::BTreeMap<String, AuthorKeyRetirement>,
    unseen: &[prikk_store::UnseenRetiredAuthor],
) {
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"trust-author-list-v1\",\n  \"keys\": [");
    for (index, entry) in keys.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let public_keys: Vec<String> = entry
            .public_keys
            .iter()
            .map(|key| escape_json_string(key))
            .collect();
        json.push_str(&format!(
            "\n    {{\"key_id\": {}, \"public_keys\": [{}], \"retired\": {}, \"recorded\": true}}",
            escape_json_string(&entry.key_id),
            public_keys.join(", "),
            retired.contains_key(&entry.key_id)
        ));
    }
    // 0.73.0, additive: a key the trust record retires and no work has shown here is an entry too, `"retired": true` and `"recorded": false`
    for (index, gone) in unseen.iter().enumerate() {
        if index > 0 || !keys.is_empty() {
            json.push(',');
        }
        json.push_str(&format!(
            "\n    {{\"key_id\": {}, \"public_keys\": [{}], \"retired\": true, \"recorded\": false}}",
            escape_json_string(&gone.key_id),
            escape_json_string(&gone.public_key)
        ));
    }
    if !keys.is_empty() || !unseen.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("]\n}");
    println!("{json}");
}

/// **One line where a command landed work under an AUTHOR key this repository retired** (0.73.0): `sync seal` and the adopting imports say it after they land work, naming the count per key. **It counts
/// what the command landed**: the patches `ref_name` reaches now and did not reach at `baseline`, so work that was on the branch already is not said again by the next seal. After a landing nothing is
/// left to decide (the work is sealed), so the line says what is so and nothing else changes; `sync accept` and `sync pending` keep their own lines, where a person can still decide. Empty below format 12,
/// where nothing is retired, and where the command landed no such work; `verify` prints nothing for it.
pub(crate) fn retired_work_lines(
    layout: &prikk_store::RepositoryLayout,
    ref_name: &str,
    baseline: &prikk_store::RetiredWorkBaseline,
) -> Vec<String> {
    prikk_store::retired_author_patches_landed(layout, ref_name, baseline)
        .unwrap_or_default()
        .into_iter()
        .map(|(key_id, count)| retired_work_sentence(count, ref_name, &key_id, "just landed on"))
        .collect()
}

/// The one sentence of the line, for what has landed (`just landed on`) and what a preview says would (`would land on`).
pub(crate) fn retired_work_sentence(
    count: usize,
    ref_name: &str,
    key_id: &str,
    landing: &str,
) -> String {
    format!(
        "retired author key: {count} of the patch(es) {landing} {ref_name} are under {key_id}, which this repository retired: they read `retired` beside the work, and nothing else changes"
    )
}
