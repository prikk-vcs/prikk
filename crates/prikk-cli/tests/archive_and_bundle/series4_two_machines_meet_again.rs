//! 0.71.0 Series 4 (rule J, RFC 175 §6.1): two machines that each worked, one of which merged the other's work, end with **the same tip block**: the one that did not merge takes the merge
//! with `bundle import --adopt`, by one state of its own. The received pointer is replaced with no flag where the branch already holds all it names.
//!
//! Each test names the change that turns it red: *J* is `adopt_meet::meet` answering `Meeting::Not`; *pointer* is `pointer_is_held` being `false` and `settle_received_pointer` keeping the
//! block rule out.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use prikk_store::MaintainerSigner as _;
use std::path::{Path, PathBuf};
use std::process::Output;

pub(crate) const L_KEY: &str = support::MAINTAINER_KEY_ID;
pub(crate) const D_KEY: &str = "s4-d-key";
const D_SEED: [u8; 32] = [0x44; 32];
pub(crate) const T_KEY: &str = "s4-t-key";
const T_SEED: [u8; 32] = [0x54; 32];
pub(crate) const U_KEY: &str = "s4-u-key";
const U_SEED: [u8; 32] = [0x55; 32];

/// One machine: a repository and a maintainer key of its own. Every key in `adopt` is adopted in it.
pub(crate) struct Machine {
    pub(crate) repo: PathBuf,
    pub(crate) key: &'static str,
    pub(crate) seed: [u8; 32],
}

pub(crate) fn public_hex(key: &'static str, seed: &[u8; 32]) -> String {
    support::hex(
        &prikk_store::Ed25519MaintainerSigner::from_seed(key, seed)
            .unwrap()
            .public_key_bytes(),
    )
}

pub(crate) fn seed_of(key: &str) -> [u8; 32] {
    match key {
        L_KEY => support::MAINTAINER_SEED,
        D_KEY => D_SEED,
        T_KEY => T_SEED,
        _ => U_SEED,
    }
}

impl Machine {
    pub(crate) fn new(tag: &str, key: &'static str, adopt: &[&'static str]) -> Machine {
        let repo = support::unique_repo(tag);
        support::init(&repo);
        let machine = Machine {
            repo,
            key,
            seed: seed_of(key),
        };
        for adopted in adopt {
            machine.adopt(adopted);
        }
        machine
    }

    pub(crate) fn command(&self) -> std::process::Command {
        let mut command = support::prikk(&self.repo);
        command
            .env("PRIKK_MAINTAINER_KEY_ID", self.key)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&self.seed)),
            )
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(support::AUTHOR_SEED_HEX),
            );
        command
    }

    pub(crate) fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }

    /// The same machine **with no key**: what a forge is.
    pub(crate) fn keyless(&self, args: &[&str]) -> Output {
        support::prikk(&self.repo).args(args).output().unwrap()
    }

    pub(crate) fn adopt(&self, key: &'static str) {
        support::ok(
            &self.run(&[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                key,
                "--public-key",
                &public_hex(key, &seed_of(key)),
            ]),
            "adopt a key",
        );
    }

    /// One generation: a new file, committed and sealed on `heads/main`.
    pub(crate) fn work(&self, file: &str) {
        std::fs::write(self.repo.join(file), format!("{file}\n")).unwrap();
        support::ok(
            &self.run(&["commit", "--ref", "heads/main", "-m", file]),
            "commit",
        );
        support::ok(
            &self.run(&["seal", "--allow-no-audit", "--ref", "heads/main"]),
            "seal",
        );
    }

    /// The first line of `prikk log` that names `what` (`block`, `ref-state`) for `heads/main`. **The ref state is a position, which `log` no longer says (0.73.0): it is read from `log --positions`.**
    pub(crate) fn log_id(&self, what: &str) -> String {
        let positions: &[&str] = if what == "ref-state" {
            &["--positions"]
        } else {
            &[]
        };
        let mut args = vec!["log", "--ref", "heads/main", "--limit", "1"];
        args.extend_from_slice(positions);
        let said = text(&self.run(&args));
        said.lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix(&format!("{what}: "))
                    .or_else(|| line.strip_prefix(&format!("{what} ")))
                    .map(|rest| rest.trim().to_string())
            })
            .unwrap_or_else(|| panic!("no `{what}` in the log: {said}"))
    }

    pub(crate) fn block(&self) -> String {
        self.log_id("block")
    }

    pub(crate) fn state(&self) -> String {
        self.log_id("ref-state")
    }

    pub(crate) fn export(&self, tag: &str, with_records: bool) -> PathBuf {
        let out = std::env::temp_dir().join(format!("s4-{tag}-{}.pbndl", support::unique_suffix()));
        let mut args = vec!["bundle", "export", "--ref", "heads/main"];
        if with_records {
            args.push("--with-ref-log");
        }
        args.push("--output");
        let out_text = out.to_str().unwrap().to_string();
        args.push(&out_text);
        support::ok(&self.run(&args), "bundle export");
        out
    }

    pub(crate) fn take(&self, bundle: &Path, extra: &[&str]) -> Output {
        let mut args = vec!["bundle", "import", "--input", bundle.to_str().unwrap()];
        args.extend_from_slice(extra);
        self.run(&args)
    }

    /// `merge` of the received pointer into the branch.
    pub(crate) fn merge_received(&self) -> Output {
        self.run(&[
            "merge",
            "--allow-no-audit",
            "--into",
            "heads/main",
            "--from",
            "remotes/heads/main",
        ])
    }

    pub(crate) fn verify_ok(&self, what: &str) {
        support::ok(&self.run(&["verify"]), what);
    }

    pub(crate) fn store(&self) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        support::store_bytes_but_the_caches(&self.repo)
    }

    pub(crate) fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.repo)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }
}

pub(crate) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `l` and `d`, each with the other's key adopted, at one block: `l` worked first and `d` took it.
pub(crate) fn two_machines(tag: &str) -> (Machine, Machine) {
    let l = Machine::new(&format!("{tag}-l"), L_KEY, &[L_KEY, D_KEY]);
    let d = Machine::new(&format!("{tag}-d"), D_KEY, &[L_KEY, D_KEY]);
    l.work("a.txt");
    let first = l.export(&format!("{tag}-0"), false);
    support::ok(&d.take(&first, &["--adopt"]), "d takes the first work");
    assert_eq!(l.block(), d.block());
    (l, d)
}

/// Both worked; `d` took `l`'s work and merged it; `l` holds `d`'s merge as a delivery, not yet taken.
fn d_merged(tag: &str, with_records: bool) -> (Machine, Machine, PathBuf) {
    let (l, d) = two_machines(tag);
    l.work("f.txt");
    d.work("g.txt");
    support::ok(
        &d.take(&l.export(&format!("{tag}-1"), with_records), &["--adopt"]),
        "d imports l's work (it lands as received: both advanced)",
    );
    support::ok(&d.merge_received(), "d merges l's work");
    d.verify_ok("d verifies after its merge");
    let merge = d.export(&format!("{tag}-2"), with_records);
    (l, d, merge)
}

fn meet(tag: &str, with_records: bool) {
    let (l, d, merge) = d_merged(tag, with_records);
    let (old_l_state, d_state) = (l.state(), d.state());
    // **J:** `l`'s tip block is behind `d`'s merge, so `l` takes it by one state of its own.
    let taken = l.take(&merge, &["--adopt"]);
    support::ok(&taken, "l takes d's merge");
    let said = text(&taken);
    assert!(
        said.contains("heads/main: moved to block")
            && said.contains("(it holds yours:")
            && said.contains("published with your own key as one new state"),
        "{said}"
    );
    assert_eq!(l.block(), d.block(), "the same tip block on both");
    assert_ne!(l.state(), d.state(), "the chains stay two");
    assert_ne!(l.state(), old_l_state);
    assert_eq!(d.state(), d_state, "the sender did not change");
    assert_eq!(l.files(), d.files(), "the same files");
    l.verify_ok("l verifies after J");
    d.verify_ok("d verifies");
    assert!(
        !text(&l.run(&["branch", "list"])).contains("remotes/heads/main"),
        "no pointer under remotes/: the branch holds every block the sender's chain names"
    );
    // The same delivery again, twice: nothing to adopt, and nothing written.
    let before = l.store();
    for _ in 0..2 {
        let again = l.take(&merge, &["--adopt"]);
        support::ok(&again, "the same delivery again");
        assert!(
            text(&again).contains("heads/main: nothing to adopt"),
            "{}",
            text(&again)
        );
    }
    assert_eq!(l.store(), before, "nothing adopted writes nothing");
    // **No ping-pong:** what `l` wrote, sent back to `d`, is nothing to adopt there.
    let back = l.export(&format!("{tag}-3"), with_records);
    let d_before = d.store();
    let sent_back = d.take(&back, &["--adopt"]);
    support::ok(&sent_back, "l's state, sent back to d");
    assert!(
        text(&sent_back).contains("heads/main: nothing to adopt"),
        "{}",
        text(&sent_back)
    );
    assert_eq!(d.store(), d_before, "ping-pong writes nothing");
    // Then each side works alone, in turn.
    l.work("h.txt");
    let from_l = d.take(&l.export(&format!("{tag}-4"), with_records), &["--adopt"]);
    support::ok(&from_l, "d takes l's lone day");
    assert!(
        text(&from_l).contains("moved to block"),
        "{}",
        text(&from_l)
    );
    assert_eq!(l.block(), d.block());
    d.work("i.txt");
    let from_d = l.take(&d.export(&format!("{tag}-5"), with_records), &["--adopt"]);
    support::ok(&from_d, "l takes d's lone day");
    assert!(
        text(&from_d).contains("moved to block"),
        "{}",
        text(&from_d)
    );
    assert_eq!(l.block(), d.block());
    assert_eq!(l.files(), d.files());
    l.verify_ok("l verifies at the end");
    d.verify_ok("d verifies at the end");
}

/// **Red without J:** `l` says `not adopted … both advanced` and the tips differ.
#[test]
fn the_machine_that_did_not_merge_takes_the_merge_with_a_plain_bundle() {
    meet("s4-meet-plain", false);
}

/// The same with the sender's records: the seed is opened only because the branch moves by a state of the receiver's own.
#[test]
fn the_machine_that_did_not_merge_takes_the_merge_with_the_senders_records() {
    meet("s4-meet-records", true);
}

/// The preview says it before the import does it, in text and JSON; a preview writes nothing.
#[test]
fn the_preview_says_the_move_first_in_text_and_json() {
    let (l, _d, merge) = d_merged("s4-preview", true);
    let before = l.store();
    let preview = |extra: &[&str]| {
        let mut args = vec![
            "bundle",
            "preview",
            "--input",
            merge.to_str().unwrap(),
            "--adopt",
        ];
        args.extend_from_slice(extra);
        l.run(&args)
    };
    let said = text(&preview(&[]));
    assert!(
        said.contains("would land: heads/main (a local branch, moved to block")
            && said.contains("published with your own key as one new state"),
        "{said}"
    );
    let json = text(&preview(&["--format", "json"]));
    assert!(
        json.contains("\"moved_to_block\": \"")
            && json.contains("\"held_block\": \"")
            && json.contains("\"sender_ref_state\": \""),
        "{json}"
    );
    assert!(json.contains("\"advanced_states\": 0"), "{json}");
    assert_eq!(l.store(), before, "a preview writes nothing");
    // And the import's JSON says the same values.
    let taken = text(&l.take(&merge, &["--adopt", "--format", "json"]));
    assert!(
        taken.contains("\"moved_to_block\": \"")
            && taken.contains("\"published_with\": \"own-key\""),
        "{taken}"
    );
    // Where the branch does not move so, the added values are null.
    let again = text(&l.take(&merge, &["--adopt", "--format", "json"]));
    assert!(again.contains("\"moved_to_block\": null"), "{again}");
}

/// Both merge at once: neither tip holds the other, nothing moves, and the next one-sided day brings the two together.
#[test]
fn two_merges_at_once_move_nothing_and_the_next_one_sided_day_brings_them_together() {
    let (l, d) = two_machines("s4-atonce");
    l.work("f.txt");
    d.work("g.txt");
    support::ok(
        &d.take(&l.export("atonce-1", false), &["--adopt"]),
        "d holds l's work",
    );
    support::ok(
        &l.take(&d.export("atonce-2", false), &["--adopt"]),
        "l holds d's work",
    );
    support::ok(&d.merge_received(), "d merges");
    support::ok(&l.merge_received(), "l merges");
    assert_ne!(l.block(), d.block(), "two merges are two blocks");
    let (l_before, d_before) = (l.store(), d.store());
    let sent = d.take(&l.export("atonce-3", false), &["--adopt"]);
    support::ok(&sent, "l's merge to d");
    assert!(
        text(&sent).contains("both advanced from RefState"),
        "{}",
        text(&sent)
    );
    let sent = l.take(&d.export("atonce-4", false), &["--adopt"]);
    assert!(
        text(&sent).contains("both advanced from RefState"),
        "{}",
        text(&sent)
    );
    assert_ne!(l.store(), l_before, "(the delivery is stored as received)");
    assert_ne!(d.store(), d_before);
    // The next day only `l` works: `d`'s merge is behind `l`'s new block? No: `l`'s block descends from `l`'s merge, which is not `d`'s. Each takes what holds its own.
    l.work("h.txt");
    let day = d.take(&l.export("atonce-5", false), &["--adopt"]);
    assert!(
        text(&day).contains("both advanced from RefState"),
        "{}",
        text(&day)
    );
    // `d` merges `l`'s one-sided day (its pointer holds `l`'s merge, which `d` also holds): then `l` takes the result by J.
    support::ok(&d.merge_received(), "d merges again");
    let result = l.take(&d.export("atonce-6", false), &["--adopt"]);
    support::ok(&result, "l takes d's second merge");
    assert!(
        text(&result).contains("moved to block"),
        "{}",
        text(&result)
    );
    assert_eq!(l.block(), d.block());
    l.verify_ok("l verifies");
    d.verify_ok("d verifies");
}

/// Three machines in a ring, until the tips are equal; the number of exchanges is printed.
#[test]
fn three_machines_in_a_ring_reach_one_tip() {
    let all = [L_KEY, D_KEY, T_KEY];
    let l = Machine::new("s4-ring-l", L_KEY, &all);
    let d = Machine::new("s4-ring-d", D_KEY, &all);
    let t = Machine::new("s4-ring-t", T_KEY, &all);
    l.work("a.txt");
    let first = l.export("ring-0", false);
    support::ok(&d.take(&first, &["--adopt"]), "d");
    support::ok(&t.take(&first, &["--adopt"]), "t");
    l.work("b.txt");
    d.work("c.txt");
    t.work("e.txt");
    let ring = [(&l, &d), (&d, &t), (&t, &l)];
    let mut exchanges = 0;
    for turn in 0..6 {
        for (from, to) in ring {
            exchanges += 1;
            let sent = to.take(
                &from.export(&format!("ring-{turn}-{exchanges}"), false),
                &["--adopt"],
            );
            support::ok(&sent, "an exchange");
            let said = text(&sent);
            if said.contains("both advanced") {
                support::ok(&to.merge_received(), "merge what was received");
            }
        }
        if l.block() == d.block() && d.block() == t.block() {
            break;
        }
    }
    println!("three machines in a ring: {exchanges} exchanges to one tip");
    assert!(
        l.block() == d.block() && d.block() == t.block(),
        "one tip after {exchanges} exchanges"
    );
    assert!(exchanges <= 9, "{exchanges} exchanges");
    for machine in [&l, &d, &t] {
        machine.verify_ok("verify at the end of the ring");
    }
    assert_eq!(l.files(), d.files());
    assert_eq!(d.files(), t.files());
}

/// **Never backwards.** A delivery whose tip is behind the local tip, or beside it, moves nothing.
#[test]
fn a_delivery_behind_or_beside_the_branch_moves_nothing() {
    let (l, d) = two_machines("s4-back");
    // Behind: `d`'s bundle from before `l` worked on.
    let behind = d.export("back-1", false);
    l.work("f.txt");
    let (l_state, l_block) = (l.state(), l.block());
    let sent = l.take(&behind, &["--adopt"]);
    support::ok(&sent, "an older delivery");
    assert_eq!(l.state(), l_state);
    assert_eq!(l.block(), l_block);
    assert!(
        !text(&sent).contains("moved to block"),
        "an older tip is never taken: {}",
        text(&sent)
    );
    // Beside: both worked.
    d.work("g.txt");
    let sent = l.take(&d.export("back-2", false), &["--adopt"]);
    assert!(
        text(&sent).contains("both advanced from RefState"),
        "{}",
        text(&sent)
    );
    assert_eq!(l.state(), l_state);
    assert_eq!(l.block(), l_block);
    l.verify_ok("l verifies");
}

/// **One unadopted signature anywhere in what the delivery brings moves nothing**, a side parent of the merge included.
#[test]
fn an_unadopted_signature_in_the_new_blocks_or_a_side_parent_moves_nothing() {
    for side_parent in [false, true] {
        let tag = if side_parent {
            "s4-unadopted-side"
        } else {
            "s4-unadopted-main"
        };
        let (l, d) = two_machines(tag);
        // `u` holds a key `l` has not adopted; `d` adopts it, so `d` can merge what `u` made.
        let u = Machine::new(&format!("{tag}-u"), U_KEY, &[L_KEY, D_KEY, U_KEY]);
        d.adopt(U_KEY);
        support::ok(
            &u.take(&d.export(&format!("{tag}-0"), false), &["--adopt"]),
            "u takes the first work",
        );
        u.work("u.txt");
        l.work("f.txt");
        if side_parent {
            // `d` worked too, so `u`'s work arrives as a received pointer; `d` **merges** it: `u`'s blocks are a side parent of what `d` delivers, and every state of `d`'s chain is `d`'s.
            d.work("g.txt");
            support::ok(
                &d.take(&u.export(&format!("{tag}-1"), false), &["--adopt"]),
                "d holds u's work as received",
            );
            support::ok(&d.merge_received(), "d merges u's work");
            support::ok(
                &d.take(&l.export(&format!("{tag}-2"), false), &["--adopt"]),
                "d holds l's work too (the pointer u's work was under is held by the branch: no flag)",
            );
            support::ok(&d.merge_received(), "d merges l's work");
        } else {
            support::ok(
                &d.take(&u.export(&format!("{tag}-1"), false), &["--adopt"]),
                "d takes u's work (it extends d)",
            );
            d.work("g.txt");
            support::ok(
                &d.take(&l.export(&format!("{tag}-2"), false), &["--adopt"]),
                "d holds l's work",
            );
            support::ok(&d.merge_received(), "d merges");
        }
        let (l_state, l_block, before) = (l.state(), l.block(), l.store());
        let sent = l.take(&d.export(&format!("{tag}-3"), false), &["--adopt"]);
        support::ok(&sent, "the delivery with u's signature");
        let said = text(&sent);
        assert!(!said.contains("moved to block"), "{said}");
        assert!(said.contains("not adopted"), "{said}");
        assert_eq!(l.state(), l_state);
        assert_eq!(l.block(), l_block);
        let _ = before;
        l.verify_ok("l verifies");
    }
}

/// **A close on either side is never undone.**
#[test]
fn a_close_on_either_side_is_never_undone() {
    // The local branch is closed: the delivery is not taken.
    let (l, _d, merge) = d_merged("s4-closed-local", false);
    support::ok(
        &l.run(&["branch", "create", "heads/other", "--from", "heads/main"]),
        "another branch",
    );
    support::ok(&l.run(&["branch", "switch", "heads/other"]), "switch away");
    support::ok(&l.run(&["branch", "close", "heads/main"]), "close");
    let before = l.store();
    let sent = l.take(&merge, &["--adopt"]);
    let said = text(&sent);
    assert!(!said.contains("moved to block"), "{said}");
    assert!(
        said.contains("is closed here") || said.contains("not adopted"),
        "{said}"
    );
    let _ = before;
    assert!(
        text(&l.run(&["branch", "list", "--all"]))
            .lines()
            .any(|line| line.starts_with("heads/main ") && line.contains("closed")),
        "still closed"
    );
    // The delivery closes the branch: the delivered tip is a closing state, so it is not taken.
    let (l, d, _merge) = d_merged("s4-closed-sender", false);
    support::ok(
        &d.run(&["branch", "create", "heads/other", "--from", "heads/main"]),
        "another branch",
    );
    support::ok(&d.run(&["branch", "switch", "heads/other"]), "switch away");
    support::ok(&d.run(&["branch", "close", "heads/main"]), "d closes");
    let closing = d.export("closed-sender", false);
    let (l_block, l_state) = (l.block(), l.state());
    let sent = l.take(&closing, &["--adopt"]);
    let said = text(&sent);
    assert!(!said.contains("moved to block"), "{said}");
    assert_eq!(l.block(), l_block);
    assert_eq!(l.state(), l_state);
}

/// **`third`:** a second sender's delivery replaces a received pointer the branch already holds, with no flag; a pointer holding work the branch lacks still refuses.
#[test]
fn a_received_pointer_the_branch_holds_is_replaced_without_a_flag_and_one_it_does_not_hold_still_refuses()
 {
    let all = [L_KEY, D_KEY, T_KEY];
    let l = Machine::new("s4-third-l", L_KEY, &all);
    let d = Machine::new("s4-third-d", D_KEY, &all);
    let t = Machine::new("s4-third-t", T_KEY, &all);
    l.work("a.txt");
    let first = l.export("third-0", false);
    support::ok(&d.take(&first, &["--adopt"]), "d");
    support::ok(&t.take(&first, &["--adopt"]), "t");
    d.work("c.txt");
    t.work("e.txt");
    l.work("b.txt");
    // d's work lands as received at l; l merges it; then t's work arrives: the pointer holds d's work, which l's branch holds.
    support::ok(
        &l.take(&d.export("third-1", false), &["--adopt"]),
        "l holds d's work",
    );
    support::ok(&l.merge_received(), "l merges d's work");
    let second = l.take(&t.export("third-2", false), &["--adopt"]);
    support::ok(&second, "t's delivery replaces the pointer, with no flag");
    assert!(
        !text(&second).contains("classifies as"),
        "no refusal for a pointer the branch holds: {}",
        text(&second)
    );
    // The pointer now holds t's work, which the branch does not: the next sender is refused, and the flag still lifts it.
    support::ok(
        &d.take(&l.export("third-3", false), &["--adopt"]),
        "d takes l's merge (J)",
    );
    d.work("x.txt");
    let refused = l.take(&d.export("third-4", false), &[]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("classifies as") && said.contains("holds work the local branch does not"),
        "{said}"
    );
    let forced = l.take(&d.export("third-5", false), &["--allow-non-fast-forward"]);
    support::ok(&forced, "the flag keeps its one meaning");
}

/// **A repository with no key cannot sign**: today's sentence, which names the way for a key holder to follow it.
#[test]
fn a_repository_with_no_key_keeps_todays_sentence() {
    let (l, _d, merge) = d_merged("s4-keyless", true);
    let before = (l.state(), l.block());
    let sent = l.keyless_take(&merge);
    let said = text(&sent);
    assert!(!said.contains("moved to block"), "{said}");
    assert!(said.contains("both advanced from RefState"), "{said}");
    assert_eq!((l.state(), l.block()), before);
}

impl Machine {
    fn keyless_take(&self, bundle: &Path) -> Output {
        self.keyless(&[
            "bundle",
            "import",
            "--input",
            bundle.to_str().unwrap(),
            "--adopt",
        ])
    }
}

/// 1.5 (architect review of round 2): **a signature of a key the receiver retired before it signed moves nothing** (the rule that keeps a stolen key out; it was a script, `retired.sh`).
/// `u` is adopted everywhere; `l` retires it at its own tip; `u` then works, `d` takes that work and merges `l`'s into it; `l` takes `d`'s merge, which holds `u`'s work signed after the retirement.
///
/// **Red** with `RetiredAdoption::reaches` answering `true` (a retired key's signature counts everywhere): `l` says *moved to block* and the retired key's work is in the branch (checked).
#[test]
fn a_signature_of_a_key_retired_before_it_signed_moves_nothing() {
    let tag = "s4-retired";
    let all = [L_KEY, D_KEY, U_KEY];
    let l = Machine::new(&format!("{tag}-l"), L_KEY, &all);
    let d = Machine::new(&format!("{tag}-d"), D_KEY, &all);
    let u = Machine::new(&format!("{tag}-u"), U_KEY, &all);
    l.work("a.txt");
    let first = l.export(&format!("{tag}-0"), false);
    support::ok(&d.take(&first, &["--adopt"]), "d takes the first work");
    support::ok(&u.take(&first, &["--adopt"]), "u takes the first work");
    l.work("f.txt");
    support::ok(
        &l.run(&["trust", "maintainer", "retire", "--key-id", U_KEY]),
        "l retires u's key at its own tip",
    );
    u.work("uu.txt");
    support::ok(
        &d.take(&u.export(&format!("{tag}-1"), false), &["--adopt"]),
        "d takes u's work (d never retired the key: it extends d)",
    );
    d.work("g.txt");
    support::ok(
        &d.take(&l.export(&format!("{tag}-2"), false), &["--adopt"]),
        "d holds l's work as received (both advanced)",
    );
    support::ok(&d.merge_received(), "d merges l's work into its own");
    d.verify_ok("d verifies after its merge");
    let (l_state, l_block) = (l.state(), l.block());
    let sent = l.take(&d.export(&format!("{tag}-3"), false), &["--adopt"]);
    let said = text(&sent);
    assert!(
        !said.contains("moved to block"),
        "u's retired key signed this after the retirement: {said}"
    );
    assert!(
        said.contains("retired"),
        "the sentence says the key was retired: {said}"
    );
    assert_eq!(l.state(), l_state, "the branch did not move");
    assert_eq!(l.block(), l_block);
    assert!(
        text(&l.run(&["branch", "list"])).contains("remotes/heads/main"),
        "the delivery is kept under remotes/ with the reason"
    );
    assert!(
        !l.files().contains(&"uu.txt".to_string()),
        "the retired key's work is not in the worktree"
    );
}

/// 0.73.0 step 1, round 3 (architect review v1 §4, row 4): **where both sides moved on, a delivery signed by a key that does not count here is told so, and not told to `merge`**
/// (the merge refuses it too). Three keys, one test each, both sides moved on in each: a key **retired here** (no command makes its signature count, so none is named), a key **never adopted**
/// (adopt it with `prikk trust maintainer add`, then the import again; the command is run, and what follows is the sentence of an adopted key), and an adopted key (`merge`, as before, and the merge works).
/// Preview and import say the same. **Red** with the judging of the states after the common one left out (`plan_adoption`): the first two say *both advanced from RefState ... Bring it in with merge*.
fn both_moved_on_with(tag: &str, adopt_at_l: &[&'static str]) -> (Machine, Machine) {
    let l = Machine::new(&format!("{tag}-l"), L_KEY, adopt_at_l);
    let u = Machine::new(&format!("{tag}-u"), U_KEY, &[L_KEY, U_KEY]);
    l.work("a.txt");
    support::ok(
        &u.take(&l.export(&format!("{tag}-0"), false), &["--adopt"]),
        "u takes the first work",
    );
    (l, u)
}

#[test]
fn a_delivery_under_a_key_retired_here_where_both_sides_moved_on_names_the_retirement_and_not_merge()
 {
    let tag = "r3-row4-retired";
    let (l, u) = both_moved_on_with(tag, &[L_KEY, U_KEY]);
    l.work("f.txt");
    support::ok(
        &l.run(&["trust", "maintainer", "retire", "--key-id", U_KEY]),
        "l retires u's key at its own tip",
    );
    u.work("uu.txt");
    l.work("m.txt");
    let delivery = u.export(&format!("{tag}-1"), false);
    let (state, block) = (l.state(), l.block());

    let preview = text(&l.run(&[
        "bundle",
        "preview",
        "--input",
        delivery.to_str().unwrap(),
        "--adopt",
    ]));
    let sent = l.take(&delivery, &["--adopt"]);
    support::ok(&sent, "the import keeps the history beside");
    let said = text(&sent);
    for (what, sentence) in [("preview", &preview), ("import", &said)] {
        assert!(
            sentence.contains("which was retired at")
                && sentence.contains("the signature does not count"),
            "{what} names the retirement: {sentence}"
        );
        assert!(
            !sentence.contains("both advanced from RefState") && !sentence.contains("merge"),
            "{what} does not send the person to a merge that refuses: {sentence}"
        );
    }
    assert_eq!(
        (l.state(), l.block()),
        (state, block),
        "the branch did not move"
    );
    assert!(
        text(&l.run(&["branch", "list"])).contains("remotes/heads/main"),
        "the history is kept under remotes/"
    );
    // The merge it used to name refuses, which is why it is not named.
    assert_eq!(l.merge_received().status.code(), Some(1));
}

#[test]
fn a_delivery_under_a_key_never_adopted_where_both_sides_moved_on_is_told_to_adopt_the_key_and_that_works()
 {
    let tag = "r3-row4-never";
    let (l, u) = both_moved_on_with(tag, &[L_KEY]);
    u.work("uu.txt");
    l.work("m.txt");
    let delivery = u.export(&format!("{tag}-1"), false);
    let preview = text(&l.run(&[
        "bundle",
        "preview",
        "--input",
        delivery.to_str().unwrap(),
        "--adopt",
    ]));
    let sent = l.take(&delivery, &["--adopt"]);
    support::ok(&sent, "the import keeps the history beside");
    let said = text(&sent);
    for (what, sentence) in [("preview", &preview), ("import", &said)] {
        assert!(
            sentence.contains("has not adopted that key")
                && sentence.contains("prikk trust maintainer add --key-id <id> --public-key <hex>"),
            "{what} says to adopt the key: {sentence}"
        );
        assert!(
            !sentence.contains("both advanced from RefState"),
            "{what} does not say merge: {sentence}"
        );
    }
    // The merge it used to name refuses; the command now named is run, then the import again.
    assert_eq!(l.merge_received().status.code(), Some(1));
    l.adopt(U_KEY);
    let again = l.take(&delivery, &["--adopt"]);
    support::ok(&again, "the import again, with the key adopted");
    let said = text(&again);
    assert!(
        said.contains("both advanced from RefState") && said.contains("merge"),
        "an adopted key: the sentence of a key that counts, unchanged: {said}"
    );
    support::ok(&l.merge_received(), "and the merge it names works");
    l.verify_ok("l verifies after the merge");
    assert!(l.files().contains(&"uu.txt".to_string()) && l.files().contains(&"m.txt".to_string()));
}
