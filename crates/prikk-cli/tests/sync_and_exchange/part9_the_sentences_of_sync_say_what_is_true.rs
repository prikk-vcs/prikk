//! 0.73.0 step 1, part 9, rows 1, 3, 12 and 13: **the sentences of `sync seal` and `sync adopt-tag` say what is true**, through the compiled binary.
//! Row 1: a claim taken back is said to be taken back, before it is said that its parents are not reached. Row 3: where `--claims` sealed some claims before one refused, the sentence says how
//! many stay sealed and never says "Nothing was written". Rows 12 and 13: `sync adopt-tag` is told `tags/<name>` as `sync tags` lists it, in its usage error and in its help.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::s3_sync_unaccept::{accept, ordered, world};
use crate::support;

/// **A claim taken back is said so before anything about its parents** (`sync seal --claim`): all of the chain taken back, the claim of the last patch is named as taken back, not as having parents
/// that are not reached (which was true and was not the thing to do something about). Fails on the 0.72.0 order, which judged the parents first.
#[test]
fn a_claim_taken_back_is_said_before_its_parents_are_not_reached() {
    let (owner, _colleague, artifact) = world("p9-r1", true, &["a.txt", "b.txt", "c.txt"]);
    accept(&owner, &artifact);
    let chain = ordered(&owner);
    assert_eq!(chain.len(), 3);
    let patches: Vec<&str> = chain.iter().map(|(patch, _)| patch.as_str()).collect();
    let mut unaccept = vec!["sync", "unaccept"];
    unaccept.extend(patches);
    owner.ok(&unaccept);
    for (_patch, claim) in chain.iter().rev() {
        let said = owner.refused(&["sync", "seal", "heads/main", "--claim", claim]);
        assert!(
            said.contains("was taken back in this repository") && !said.contains("not reached"),
            "{claim}: {said}"
        );
    }
}

/// **`--claims` where some sealed says how many stay sealed, and never "Nothing was written"**: three claims accepted, the last one's patch taken back, `sync seal --claims <file>`: the first two seal
/// and the third refuses; the sentence names the two that stay sealed. Fails where it says nothing was written (it had written two).
#[test]
fn a_claims_file_where_some_sealed_says_how_many_stay_sealed() {
    let (owner, _colleague, artifact) = world("p9-r3", true, &["a.txt", "b.txt", "c.txt"]);
    let claims_file =
        std::env::temp_dir().join(format!("prikk-p9-r3-{}", support::unique_suffix()));
    owner.ok(&[
        "sync",
        "accept",
        &artifact.display().to_string(),
        "--claims-out",
        &claims_file.display().to_string(),
    ]);
    let chain = ordered(&owner);
    let last = &chain[2].0;
    owner.ok(&["sync", "unaccept", last]);
    let output = owner.run(&[
        "sync",
        "seal",
        "heads/main",
        "--claims",
        &claims_file.display().to_string(),
    ]);
    let said = super::s3_sync_unaccept::text_of(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("2 claim(s) of this command were sealed before it and stay sealed")
            && !said.contains("Nothing was written")
            && !said.contains("nothing was written"),
        "{said}"
    );
    let _ = std::fs::remove_file(claims_file);
}

/// **`sync adopt-tag` is told `tags/<name>`**: the usage error, with no argument and with a bare name, and the help line say `tags/<name>`, as `prikk sync tags` lists the received tag. Fails on a
/// help or an error that says `<name>` alone.
#[test]
fn adopt_tag_is_told_tags_slash_name_in_its_usage_and_its_help() {
    let (owner, _colleague, _artifact) = world("p9-r12", true, &["a.txt"]);
    let missing = owner.run(&["sync", "adopt-tag"]);
    let none = super::s3_sync_unaccept::text_of(&missing);
    assert!(
        missing.status.code() == Some(2) && none.contains("tags/<name>"),
        "{none}"
    );
    let bare = owner.run(&["sync", "adopt-tag", "v1"]);
    let said = super::s3_sync_unaccept::text_of(&bare);
    assert!(!bare.status.success() && said.contains("tags/"), "{said}");
    let help = owner.ok(&["help", "sync"]);
    assert!(
        help.lines()
            .any(|line| line.contains("adopt-tag") && line.contains("tags/<name>")),
        "{help}"
    );
}
