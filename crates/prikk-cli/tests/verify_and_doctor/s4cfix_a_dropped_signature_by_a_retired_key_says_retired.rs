//! 0.70.0 Series 4c-fix (3.4): **a dropped signature by a retired key says *retired*, in the text only.** An import that carries a MAINTAINER signature for an object this repository already stores,
//! by a key it does not count, drops it and says so. 4c's report found the sentence said *its maintainer key is not adopted here* of a **retired** key too. Now: the text says *its maintainer key
//! is retired here* for a retired key and *not adopted here* for a key never adopted; **the JSON `reason` is one value for both** (the sentence it has had since 0.51.0, so a script that matched
//! on it keeps matching; `json.md` says so).
//!
//! **Red control** (on the commit sent, in the report): the retired kind taken away (`key_kind` not asked): the retired case fails.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::Write;
use std::path::PathBuf;

use crate::support;
use crate::support::json::parse;
use prikk_store::{
    Ed25519MaintainerSigner, MaintainerSigner as _, RepositoryLayout, export_archive,
};

use super::j2b_received_unadopted::{
    add_received_block, adopted, publish_local_branch, repository_with_genesis,
};

const KEY_ID: &str = "s4cfix-k";

fn other_key() -> Ed25519MaintainerSigner {
    Ed25519MaintainerSigner::from_seed(KEY_ID, &[7u8; 32]).unwrap()
}

/// A receiver that holds the block (signed by the adopted key only), and an archive of the same history whose block also carries a signature by `other_key()`.
fn case(tag: &str) -> (PathBuf, PathBuf) {
    let (receiver, genesis) = repository_with_genesis(&format!("{tag}-receiver"));
    let source = support::unique_repo(&format!("{tag}-source"));
    std::fs::remove_dir_all(&source).unwrap();
    support::copy_dir_recursive(&receiver, &source);
    let held = add_received_block(&receiver, genesis, &[&adopted()]);
    let carried = add_received_block(&source, genesis, &[&adopted(), &other_key()]);
    assert_eq!(
        held, carried,
        "an object's id does not depend on its signatures"
    );
    publish_local_branch(&source, carried);
    let archive = source.join("carries.prepo");
    let mut bytes = Vec::new();
    export_archive(&RepositoryLayout::open(&source).unwrap(), &mut bytes).unwrap();
    std::fs::File::create(&archive)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    (receiver, archive)
}

fn adopt_and_retire(receiver: &std::path::Path) {
    support::ok(
        &support::prikk(receiver)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                KEY_ID,
                "--public-key",
            ])
            .arg(support::hex(&other_key().public_key_bytes()))
            .output()
            .unwrap(),
        "adopt the key",
    );
    support::ok(
        &support::prikk(receiver)
            .args(["trust", "maintainer", "retire", "--key-id", KEY_ID])
            .output()
            .unwrap(),
        "retire the key",
    );
}

fn import(
    receiver: &std::path::Path,
    archive: &std::path::Path,
    json: bool,
) -> std::process::Output {
    let mut command = support::prikk(receiver);
    command.args(["archive", "import", "--adopt"]).arg(archive);
    if json {
        command.args(["--format", "json"]);
    }
    command.output().unwrap()
}

fn dropped_line(output: &std::process::Output) -> String {
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    said.lines()
        .find(|line| line.starts_with("dropped signature: block "))
        .unwrap_or_else(|| panic!("no dropped signature line: {said}"))
        .to_string()
}

fn dropped_reasons_json(output: &std::process::Output) -> Vec<String> {
    parse(&String::from_utf8_lossy(&output.stdout))
        .get("dropped_signatures")
        .as_array()
        .iter()
        .map(|entry| entry.get("reason").as_str().to_string())
        .collect()
}

/// A key this repository **retired**: the text says *retired here*; the JSON keeps its sentence.
#[test]
fn a_key_this_repository_retired_is_said_to_be_retired() {
    let (receiver, archive) = case("s4cfix-dropped-retired");
    adopt_and_retire(&receiver);
    let text = import(&receiver, &archive, false);
    assert_eq!(text.status.code(), Some(0));
    let line = dropped_line(&text);
    assert!(
        line.ends_with(&format!(
            "by key {KEY_ID} (its maintainer key is retired here)"
        )),
        "{line}"
    );
    let json = import(&receiver, &archive, true);
    assert_eq!(json.status.code(), Some(0));
    assert_eq!(
        dropped_reasons_json(&json),
        ["its maintainer key is not adopted here"],
        "the JSON `reason` is one value for both"
    );
}

/// A key **never adopted**: *not adopted here*, in the text and the JSON.
#[test]
fn a_key_never_adopted_is_said_not_to_be_adopted() {
    let (receiver, archive) = case("s4cfix-dropped-never");
    let text = import(&receiver, &archive, false);
    assert_eq!(text.status.code(), Some(0));
    let line = dropped_line(&text);
    assert!(
        line.ends_with(&format!(
            "by key {KEY_ID} (its maintainer key is not adopted here)"
        )),
        "{line}"
    );
    let json = import(&receiver, &archive, true);
    assert_eq!(
        dropped_reasons_json(&json),
        ["its maintainer key is not adopted here"]
    );
}
