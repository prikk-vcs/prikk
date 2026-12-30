//! `prikk trust maintainer list`/`check` output (RFC 138). Both wordings say what adopting a key does: it moves no ref by
//! itself, and from then on this repository accepts what that key signs (seals, branch changes, closures). The earlier head
//! *"object trust, not ref authority"* is withdrawn (0.65.0 Series 2 C2): a RefState is one of the objects whose signature
//! adoption accepts, and a RefState is the ref. **Neither format ever says "required" or otherwise reports a
//! threshold as policy** -- `MaintainerTrustPolicy` holds a `Vec` and nothing else, trust is
//! any-of-N by construction. The `policy: required=1` literal this RFC declined to add a third
//! site for is gone entirely now: the carried-defects round replaced both existing sites
//! (`main.rs`'s `trust maintainer add`, `setup.rs`) with a derived `adopted maintainer keys: <n>`
//! count.

use crate::stdout::println;
use prikk_store::{
    AdoptedMaintainerKey, MaintainerTrustPolicy, RefStore, RepositoryLayout, TransitionView,
    TrustChainView,
};

use super::verification::escape_json_string;
use crate::current_branch;

const ADOPTION_NOTE: &str = "note: adopting a key moves no ref by itself; from then on this \
     repository accepts what that key signs, its seals, branch changes and closures included";

/// What `trust maintainer list` can say about the block a statement names: the tip of the current branch where that
/// branch has one. **The list never refuses for the current branch** (0.63.0 release preparation F3): in a key
/// compromise the key that closed the branch can be the one being retired, and the operator must still see what is trusted.
pub(crate) enum StatementBlock {
    /// The current branch's tip block.
    Tip(String),
    /// No local branch or tag has a block, so no statement can be made here yet. Also a format with no chain.
    NoneAnywhere,
    /// The current branch has none to give, and why. No other branch's block is offered in its place: whether a
    /// statement naming it would apply is not asked here.
    NotFromTheCurrentBranch(String),
}

impl StatementBlock {
    fn hex(&self) -> Option<&str> {
        match self {
            StatementBlock::Tip(block) => Some(block),
            StatementBlock::NoneAnywhere | StatementBlock::NotFromTheCurrentBranch(_) => None,
        }
    }
}

/// The [`StatementBlock`] of this repository. A format with no chain asks nothing and reads no pointer.
pub(crate) fn statement_block(layout: &RepositoryLayout, has_a_chain: bool) -> StatementBlock {
    if !has_a_chain {
        return StatementBlock::NoneAnywhere;
    }
    let branch = match current_branch::current_branch_or_why_not(layout) {
        Ok(branch) => branch,
        Err(why) => return StatementBlock::NotFromTheCurrentBranch(why),
    };
    let tip = match prikk_store::load_ref_positions(layout, &branch, 1) {
        Ok(history) => history.entries.first().map(|entry| entry.block_id.to_hex()),
        Err(err) => return StatementBlock::NotFromTheCurrentBranch(err.to_string()),
    };
    if let Some(block) = tip {
        return StatementBlock::Tip(block);
    }
    match RefStore::new(layout.clone()).list_ref_pointers() {
        Ok(pointers) if pointers.is_empty() => StatementBlock::NoneAnywhere,
        Ok(_) => StatementBlock::NotFromTheCurrentBranch(format!(
            "the current branch {branch} has no block yet, and the block a statement names is read from it"
        )),
        Err(err) => StatementBlock::NotFromTheCurrentBranch(err.to_string()),
    }
}

/// `prikk trust maintainer list`, prose. An empty policy is a successful, empty answer (RFC 138
/// control 3), never an error.
pub(crate) fn print_trust_list(
    policy: &MaintainerTrustPolicy,
    chain: &TrustChainView,
    block: &StatementBlock,
) {
    print_adopted_keys(policy, &chain.also_adopted_as);
    // 0.61.0 Series 2 part 4: a format-9 repository shows its chain, the trust tip, and what a statement is made from. A format-6, 7 or 8 repository has no chain and
    // its list reads as it always did.
    if chain.format_has_a_chain {
        print_chain(chain, block);
    }
}

/// The chain's lines (RFC 172 §3A): each transition marked `unsigned` or `signed by <id>`, then **`trust tip: <hash>`**, then the one line a statement is made from.
fn print_chain(chain: &TrustChainView, block: &StatementBlock) {
    if chain.records.is_empty() {
        println!("trust chain: no transitions yet");
    } else {
        println!(
            "trust chain, {} transition(s), oldest first:",
            chain.records.len()
        );
        for record in &chain.records {
            println!(
                "  {}. {}  {}",
                record.seq,
                describe_transition(record),
                match (&record.signed_by, &record.statement) {
                    (Some(signer), Some((tip, block))) => {
                        format!("signed by {signer} (block {block}, trust tip {tip})")
                    }
                    (Some(signer), None) => format!("signed by {signer}"),
                    (None, _) => "unsigned".to_string(),
                }
            );
        }
    }
    println!("trust tip: {}", chain.trust_tip);
    match block {
        StatementBlock::Tip(block) => println!(
            "for a statement: --trust-tip {} --in-history {block}",
            chain.trust_tip
        ),
        StatementBlock::NoneAnywhere => println!(
            "for a statement: --trust-tip {} (a statement cannot be made here yet: it names a block a local branch holds, and no branch has one)",
            chain.trust_tip
        ),
        StatementBlock::NotFromTheCurrentBranch(why) => println!(
            "for a statement: --trust-tip {} (a statement cannot be made here: {why})",
            chain.trust_tip
        ),
    }
}

fn describe_transition(record: &TransitionView) -> String {
    match (record.action, &record.to, &record.reason) {
        ("rotate", Some(to), _) => format!("rotate {} to {to}", record.key_id),
        ("retire", _, Some(reason)) => format!("retire {} (reason: {reason})", record.key_id),
        ("retire-author", _, Some(reason)) => {
            format!("retire-author {} (reason: {reason})", record.key_id)
        }
        ("move-earlier", _, _) => format!("retire {} (moves its point earlier)", record.key_id),
        (action, _, _) => format!("{action} {}", record.key_id),
    }
}

fn print_adopted_keys(
    policy: &MaintainerTrustPolicy,
    also_adopted_as: &std::collections::BTreeMap<String, Vec<String>>,
) {
    if policy.keys.is_empty() {
        println!("no maintainer keys adopted");
        return;
    }
    println!("adopted maintainer keys, in adoption order:");
    for (index, key) in policy.keys.iter().enumerate() {
        println!(
            "  {}. {}  {}",
            index + 1,
            key.key_id,
            prikk_hash::to_hex(&key.public_key)
        );
        // 0.61.0 Series 1 part 2: a binding `trust maintainer add` would now refuse is marked, in words that say what is wrong and do not call the repository
        // damaged: what it binds verifies exactly as before.
        if let Some(defect) = prikk_store::binding_defect(&key.key_id, &key.public_key) {
            println!("     note: {}", defect.describe_binding(&key.key_id));
        }
        // 0.68.0 Series 1e: a key adopted as more than one id is marked on each of its rows, naming the others. Both ids adopted harm nothing: `list` says so, `doctor` does not.
        if let Some(others) = also_adopted_as.get(&key.key_id) {
            println!(
                "     note: this public key is also adopted as {}",
                others.join(" and ")
            );
        }
    }
    println!("{ADOPTION_NOTE}");
}

/// `prikk trust maintainer list --format json`: `trust-list-v1`, named for the tool (`trust`), the
/// question (`list`), and versioned like `verify-report-v1` and this project's other
/// schema-versioned reports -- same idiom, not the same name (RFC 138 §2).
pub(crate) fn print_trust_list_json(
    policy: &MaintainerTrustPolicy,
    chain: &TrustChainView,
    block: &StatementBlock,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"trust-list-v1\",\n");
    json.push_str("  \"keys\": [");
    for (index, key) in policy.keys.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"key_id\": ");
        json.push_str(&escape_json_string(&key.key_id));
        json.push_str(", \"public_key\": ");
        json.push_str(&escape_json_string(&prikk_hash::to_hex(&key.public_key)));
        // 0.68.0 Series 1e: always written; the other ids this row's public key is adopted as, in adoption order (`[]` for a key adopted under this id alone).
        json.push_str(", \"also_adopted_as\": [");
        if let Some(others) = chain.also_adopted_as.get(&key.key_id) {
            let items: Vec<String> = others.iter().map(|id| escape_json_string(id)).collect();
            json.push_str(&items.join(", "));
        }
        json.push(']');
        // 0.61.0 Series 1 part 2: always written; `null` for a binding with nothing to say.
        match prikk_store::binding_defect(&key.key_id, &key.public_key) {
            Some(defect) => {
                json.push_str(", \"defect\": ");
                json.push_str(&escape_json_string(defect.id()));
                json.push_str(", \"defect_message\": ");
                json.push_str(&escape_json_string(&defect.describe_binding(&key.key_id)));
            }
            None => json.push_str(", \"defect\": null, \"defect_message\": null"),
        }
        json.push('}');
    }
    if !policy.keys.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.61.0 Series 2 part 4 (additive, always present): the trust tip, the chain (empty with none), and what a statement is made from.
    json.push_str(&format!(
        "  \"trust_tip\": {},\n",
        escape_json_string(&chain.trust_tip)
    ));
    json.push_str("  \"chain\": [");
    for (index, record) in chain.records.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    ");
        json.push_str(&transition_json(record));
    }
    if !chain.records.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    json.push_str(&format!(
        "  \"for_a_statement\": {{\"trust_tip\": {}, \"in_history\": {}}}\n}}",
        escape_json_string(&chain.trust_tip),
        block
            .hex()
            .map_or_else(|| "null".to_string(), escape_json_string)
    ));
    println!("{json}");
}

fn optional_json(value: Option<&String>) -> String {
    value.map_or_else(|| "null".to_string(), |text| escape_json_string(text))
}

/// One chain record: the same keys for every action (`null` where an action has no such field), so a reader never meets a missing key.
fn transition_json(record: &TransitionView) -> String {
    let point = record.point.as_ref().map_or_else(
        || "null".to_string(),
        |refs| {
            let items: Vec<String> = refs
                .iter()
                .map(|entry| {
                    format!(
                        "{{\"ref\": {}, \"tip_block\": {}, \"tip_ref_state\": {}}}",
                        escape_json_string(&entry.ref_name),
                        escape_json_string(&entry.tip_block),
                        optional_json(entry.tip_ref_state.as_ref())
                    )
                })
                .collect();
            format!("[{}]", items.join(", "))
        },
    );
    let statement = record.statement.as_ref().map_or_else(
        || "null".to_string(),
        |(tip, block)| {
            format!(
                "{{\"trust_tip\": {}, \"in_history\": {}}}",
                escape_json_string(tip),
                escape_json_string(block)
            )
        },
    );
    format!(
        "{{\"seq\": {}, \"action\": {}, \"key_id\": {}, \"to\": {}, \"public_key\": {}, \"point\": {point}, \"reason\": {}, \"signed_by\": {}, \"statement\": {statement}}}",
        record.seq,
        escape_json_string(record.action),
        escape_json_string(&record.key_id),
        optional_json(record.to.as_ref()),
        optional_json(record.public_key.as_ref()),
        optional_json(record.reason.as_ref()),
        optional_json(record.signed_by.as_ref()),
    )
}

/// `prikk trust maintainer check --key-id <ID>`, prose. Exits `0` whichever way the question
/// resolves (RFC 138 §3/RFC 121) -- the caller decides the exit code from the boolean this returns
/// unused here; this function only prints.
pub(crate) fn print_trust_check(key_id: &str, found: Option<&AdoptedMaintainerKey>) {
    match found {
        Some(key) => {
            println!(
                "trusted: {}  {}",
                key.key_id,
                prikk_hash::to_hex(&key.public_key)
            );
            println!("{ADOPTION_NOTE}");
        }
        None => println!("not trusted: {key_id}"),
    }
}

/// `prikk trust maintainer check --key-id <ID> --format json`: `trust-check-v1`.
pub(crate) fn print_trust_check_json(key_id: &str, found: Option<&AdoptedMaintainerKey>) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"trust-check-v1\",\n");
    json.push_str(&format!("  \"key_id\": {},\n", escape_json_string(key_id)));
    json.push_str(&format!("  \"trusted\": {},\n", found.is_some()));
    match found {
        Some(key) => json.push_str(&format!(
            "  \"public_key\": {}\n",
            escape_json_string(&prikk_hash::to_hex(&key.public_key))
        )),
        None => json.push_str("  \"public_key\": null\n"),
    }
    json.push('}');
    println!("{json}");
}

/// `prikk trust maintainer add --format json`, on success: `trust-add-v1` (0.56.0 step T), named for
/// the tool (`trust`) and the question (`add`) like `trust-list-v1` and `trust-check-v1`. It carries
/// what the prose form prints -- which key id, whether this call changed the adopted set
/// (`newly_added`, `false` for the idempotent re-add), and the `adopted maintainer keys: N` count --
/// plus the public key, lowercase hex. Nothing else is printed under the flag.
pub(crate) fn print_trust_add_json(
    adopted: &AdoptedMaintainerKey,
    newly_added: bool,
    adopted_count: usize,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"trust-add-v1\",\n");
    json.push_str(&format!(
        "  \"key_id\": {},\n",
        escape_json_string(&adopted.key_id)
    ));
    json.push_str(&format!(
        "  \"public_key\": {},\n",
        escape_json_string(&prikk_hash::to_hex(&adopted.public_key))
    ));
    json.push_str(&format!("  \"newly_added\": {newly_added},\n"));
    json.push_str(&format!("  \"adopted_count\": {adopted_count}\n"));
    json.push('}');
    println!("{json}");
}
