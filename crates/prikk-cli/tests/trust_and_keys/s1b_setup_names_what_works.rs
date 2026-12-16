//! 0.69.0 Series 1b T3 (external 087 §2.3(1)): **`setup` over a directory that already holds a repository names the command that works for the key it finds.** It named
//! `prikk trust maintainer add --key-id <id> --public-key <its key>` whatever the repository said of that key, and `add` is refused for a key adopted under another id, for
//! a retired key and for an id bound to another key. The sentence is now of what the repository's trust record says of the key (`prikk_store::key_standing`, one read), and
//! **each state's test runs the command its sentence names** (the rule for every series).
//!
//! The key is the one `setup` made in the key directory of one home (a test repository's isolated config home). The repositories are made beside it with `init` and `add`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;

/// `prikk` in `dir`, with the key directory of `home`'s isolated config home (one key directory for every repository of a test).
fn at(home: &Path, dir: &Path) -> Command {
    let mut command = support::prikk(home);
    command.current_dir(dir);
    command
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

struct World {
    home: PathBuf,
    /// The key `setup` made, as the repository it adopted it in names it.
    key_id: String,
    public: String,
}

/// A key directory with one maintainer key, made by `setup` of a first repository (which adopts it as its default id).
fn world(tag: &str) -> World {
    let home = support::unique_repo(&format!("{tag}-home"));
    let first = support::unique_repo(&format!("{tag}-first"));
    support::ok(
        &at(&home, &home)
            .args(["setup", first.to_str().unwrap()])
            .output()
            .unwrap(),
        "setup of the first repository",
    );
    let listed = at(&home, &first)
        .args(["trust", "maintainer", "list", "--format", "json"])
        .output()
        .unwrap();
    support::ok(&listed, "list");
    let doc = support::json::parse(&String::from_utf8_lossy(&listed.stdout));
    let key = doc.get("keys").as_array()[0].clone();
    World {
        home,
        key_id: key.get("key_id").as_str().to_string(),
        public: key.get("public_key").as_str().to_string(),
    }
}

/// A repository made by `init` (no key adopted).
fn bare(world: &World, tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::ok(
        &at(&world.home, &repo).arg("init").output().unwrap(),
        "init",
    );
    repo
}

fn add(world: &World, repo: &Path, key_id: &str, public: &str) -> Output {
    at(&world.home, repo)
        .args([
            "trust",
            "maintainer",
            "add",
            "--key-id",
            key_id,
            "--public-key",
            public,
        ])
        .output()
        .unwrap()
}

/// A second key (not the world's), made by the new-key route in its own directory; its id and public key.
fn other_key(world: &World, tag: &str) -> (String, String) {
    let seed = support::unique_repo(tag).join("other.seed");
    let key = support::new_key_by_route(
        &|args| at(&world.home, &world.home).args(args).output().unwrap(),
        &seed,
        &seed.with_extension("seed.key-id"),
        Some("maintainer"),
    );
    (key.id, key.public)
}

fn setup_over(world: &World, repo: &Path) -> String {
    let out = at(&world.home, &world.home)
        .args(["setup", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = text(&out);
    assert!(said.contains("already holds a repository"), "{said}");
    said
}

/// The `prikk trust maintainer add …` command the sentence names between backticks, with each `<…>` placeholder of `fill` replaced.
fn named_add(said: &str, fill: &[(&str, &str)]) -> Vec<String> {
    let start = said
        .find("`prikk trust maintainer add")
        .unwrap_or_else(|| panic!("no add is named: {said}"))
        + 1;
    let end = said[start..].find('`').unwrap() + start;
    let mut command = said[start..end].to_string();
    for (placeholder, value) in fill {
        command = command.replace(placeholder, value);
    }
    command
        .split_whitespace()
        .skip(1)
        .map(str::to_string)
        .collect()
}

fn run_named(world: &World, repo: &Path, args: &[String]) -> Output {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    at(&world.home, repo).args(refs).output().unwrap()
}

/// The key is not in this repository's record at all: `add` works, and is the sentence (as before).
#[test]
fn a_key_the_repository_has_never_seen_is_added_by_the_command_named() {
    let w = world("s1b-setup-new");
    let repo = bare(&w, "s1b-setup-new-repo");
    // One other key adopted, so the repository "holds an adopted key".
    let (other_id, other_public) = other_key(&w, "s1b-setup-new-other");
    support::ok(
        &add(&w, &repo, &other_id, &other_public),
        "adopt another key",
    );
    let said = setup_over(&w, &repo);
    assert!(
        said.contains("to use your existing maintainer key here run `"),
        "{said}"
    );
    support::ok(
        &run_named(&w, &repo, &named_add(&said, &[])),
        "the add the sentence names",
    );
    support::ok(
        &at(&w.home, &repo).arg("verify").output().unwrap(),
        "verify",
    );
}

/// The key is adopted here as itself: nothing to adopt, and the sentence says so instead of naming an `add`.
#[test]
fn a_key_adopted_here_under_its_own_id_says_there_is_nothing_to_adopt() {
    let w = world("s1b-setup-own");
    let repo = bare(&w, "s1b-setup-own-repo");
    support::ok(
        &add(&w, &repo, &w.key_id, &w.public),
        "adopt the key as its own id",
    );
    let said = setup_over(&w, &repo);
    assert!(
        said.contains(&format!(
            "already adopted here as {}, so there is nothing to adopt",
            w.key_id
        )) && !said.contains("prikk trust maintainer add"),
        "{said}"
    );
}

/// The key is adopted here under **another id** (the case 087 found): `add --key-id <its id>` is refused, and the sentence names the id it signs as.
#[test]
fn a_key_adopted_here_under_another_id_names_that_id_and_it_works() {
    let w = world("s1b-setup-other-id");
    let repo = bare(&w, "s1b-setup-other-id-repo");
    support::ok(
        &add(&w, &repo, "chosen-id", &w.public),
        "adopt the key as chosen-id",
    );
    // The command the old sentence named is refused.
    let old = add(&w, &repo, &w.key_id, &w.public);
    assert_eq!(old.status.code(), Some(1), "{}", text(&old));
    let said = setup_over(&w, &repo);
    assert!(
        said.contains("already adopted here as chosen-id")
            && said.contains("`PRIKK_MAINTAINER_KEY_ID=chosen-id`")
            && !said.contains("run `prikk trust maintainer add"),
        "{said}"
    );
    // Run what it names: the key signs as chosen-id, and `setup` over the same repository then says there is nothing to adopt.
    let again = at(&w.home, &w.home)
        .env("PRIKK_MAINTAINER_KEY_ID", "chosen-id")
        .args(["setup", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        text(&again).contains("already adopted here as chosen-id, so there is nothing to adopt"),
        "{}",
        text(&again)
    );
}

/// The key was retired here: `add` is refused for it under any id, and the sentence says to make a new key (and the route it names works).
#[test]
fn a_retired_key_says_so_and_the_new_key_route_it_names_works() {
    let w = world("s1b-setup-retired");
    let repo = bare(&w, "s1b-setup-retired-repo");
    let (other_id, other_public) = other_key(&w, "s1b-setup-retired-other");
    support::ok(
        &add(&w, &repo, &other_id, &other_public),
        "adopt another key",
    );
    support::ok(&add(&w, &repo, &w.key_id, &w.public), "adopt the key");
    support::ok(
        &at(&w.home, &repo)
            .args(["trust", "maintainer", "retire", "--key-id", &w.key_id])
            .output()
            .unwrap(),
        "retire it",
    );
    let said = setup_over(&w, &repo);
    assert!(
        said.contains(&format!("was retired here as {}", w.key_id))
            && said.contains("a retired key is not adopted again")
            && said.contains("make a new maintainer key"),
        "{said}"
    );
    // The add it names, for a new key made by the route it names, works.
    let (fresh_id, fresh_public) = other_key(&w, "s1b-setup-retired-new");
    let args = named_add(&said, &[("<id>", &fresh_id), ("<hex>", &fresh_public)]);
    support::ok(
        &run_named(&w, &repo, &args),
        "the add the sentence names, for a new key",
    );
}

/// The key was adopted here as another id and removed: `add` under this id is refused; the sentence names the id it had, and that works.
#[test]
fn a_key_removed_here_under_another_id_names_the_id_to_add_it_back_under() {
    let w = world("s1b-setup-removed");
    let repo = bare(&w, "s1b-setup-removed-repo");
    let (other_id, other_public) = other_key(&w, "s1b-setup-removed-other");
    support::ok(
        &add(&w, &repo, &other_id, &other_public),
        "adopt another key",
    );
    support::ok(
        &add(&w, &repo, "had-this-id", &w.public),
        "adopt the key as had-this-id",
    );
    support::ok(
        &at(&w.home, &repo)
            .args(["trust", "maintainer", "remove", "--key-id", "had-this-id"])
            .output()
            .unwrap(),
        "remove it",
    );
    let refused = add(&w, &repo, &w.key_id, &w.public);
    assert_eq!(
        refused.status.code(),
        Some(1),
        "the old sentence's command: {}",
        text(&refused)
    );
    let said = setup_over(&w, &repo);
    assert!(
        said.contains("was adopted here as had-this-id and removed")
            && said.contains("`prikk trust maintainer add --key-id had-this-id --public-key"),
        "{said}"
    );
    support::ok(
        &run_named(&w, &repo, &named_add(&said, &[])),
        "the add the sentence names",
    );
}

/// The id is bound here to **another key** (an id the key's own file or variable names, not a fingerprint id, which only its own key can hold): `add --key-id <its id>
/// --public-key <its key>` is refused, and the sentence names a different id, which works.
#[test]
fn an_id_bound_to_another_key_names_a_different_id_and_it_works() {
    let w = world("s1b-setup-id-taken");
    let repo = bare(&w, "s1b-setup-id-taken-repo");
    let (_, other_public) = other_key(&w, "s1b-setup-id-taken-other");
    support::ok(
        &add(&w, &repo, "shared-label", &other_public),
        "adopt another key as shared-label",
    );
    let refused = add(&w, &repo, "shared-label", &w.public);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let out = at(&w.home, &w.home)
        .env("PRIKK_MAINTAINER_KEY_ID", "shared-label")
        .args(["setup", repo.to_str().unwrap()])
        .output()
        .unwrap();
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("the key id shared-label is bound here to another key"),
        "{said}"
    );
    let args = named_add(&said, &[("<a different id>", "mine")]);
    support::ok(
        &run_named(&w, &repo, &args),
        "the add the sentence names, under a different id",
    );
}
