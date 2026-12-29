//! RFC 146 §8e companion: the binary's own command list and the documented one must be the same list.
//!
//! **Two representations of one fact, both machine-readable** — which is what makes this a gate
//! rather than a style rule. `prikk --help` names every invocation the binary accepts;
//! `docs/src/reference/commands.md` opens with an inventory that claims to be "every command prikk
//! accepts, in one place". Neither is derived from the other, so they can only agree by someone
//! noticing, and at the 0.41.0 readiness sweep they did not: `bundle preview` had shipped in 0.37.0
//! and was absent from the inventory for two releases, and `prikk --version` had never been listed.
//!
//! **Heads only, deliberately.** The comparison is over invocation *heads* — `prikk key status`,
//! `prikk bundle preview` — and not over argument shapes or descriptions. Argument shapes are
//! checked by running the parser, which is the release-prep sweep's job and found four wrong ones
//! the same day; descriptions are prose with no second representation to compare against, which is
//! why the architect refused a gate for them. This check is the part that is mechanical.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::process::Command;

/// The literal words after `prikk`, e.g. `["trust", "maintainer", "list"]`.
///
/// The same parser `rfc146_help_synopsis_advertises_format_json.rs` uses, kept identical
/// deliberately: two checks reading one help text must agree on what an invocation *is*, or a line
/// one of them skips is a line the other silently enforces against nothing.
fn invocation_path(line: &str) -> Option<Vec<String>> {
    let rest = line.trim_start().strip_prefix("prikk ")?;
    let path: Vec<String> = rest
        .split_whitespace()
        .take_while(|token| {
            token
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && !token.starts_with('-')
        })
        .map(str::to_string)
        .collect();
    if path.is_empty() { None } else { Some(path) }
}

fn heads(lines: impl Iterator<Item = String>) -> BTreeSet<String> {
    lines
        .filter_map(|line| invocation_path(&line))
        .map(|path| path.join(" "))
        .collect()
}

fn help_heads(help: &str) -> BTreeSet<String> {
    // Only the indented synopsis lines are invocations; prose mentioning `prikk commit` is not.
    heads(
        help.lines()
            .filter(|line| line.starts_with("  prikk "))
            .map(str::to_string),
    )
}

/// The inventory block: the fenced list that opens the page. Lines elsewhere on the page mention
/// commands inside prose and are not claims of inventory membership.
fn documented_heads(markdown: &str) -> BTreeSet<String> {
    // `prikk help <command>` (0.57.0 item 6) is a meta-arm, shown in the page's opening example beside `prikk <command> --help`; it
    // is not an invocation of the command table, so it is not an inventory claim.
    let mut documented = heads(
        markdown
            .lines()
            .filter(|line| line.starts_with("prikk "))
            .map(str::to_string),
    );
    documented.remove("help");
    documented
}

fn commands_md() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root")
        .join("docs/src/reference/commands.md");
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

/// Every command's own help, joined: the top-level help is a grouped summary (0.57.0 item 6), and the invocations it used to list
/// are in `prikk <command> --help`. The command names come from the top-level help's group lines.
fn binary_help() -> String {
    let top = Command::new(env!("CARGO_BIN_EXE_prikk"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(top.status.success(), "prikk --help must succeed");
    let top = String::from_utf8_lossy(&top.stdout).into_owned();
    let names: Vec<&str> = top
        .lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(
        names.len() > 30,
        "parsed {} command names from --help",
        names.len()
    );
    let mut all = String::new();
    for name in names {
        let output = Command::new(env!("CARGO_BIN_EXE_prikk"))
            .args([name, "--help"])
            .output()
            .unwrap();
        assert!(output.status.success(), "prikk {name} --help must succeed");
        all.push_str(&String::from_utf8_lossy(&output.stdout));
    }
    all
}

#[test]
fn the_help_inventory_and_the_documented_inventory_are_the_same_list() {
    let from_help = help_heads(&binary_help());
    let from_docs = documented_heads(&commands_md());

    // A check that parses nothing passes vacuously; both sides must have found a real list.
    assert!(
        from_help.len() > 20,
        "parsed {} invocations from --help -- the parser is probably broken",
        from_help.len()
    );
    assert!(
        from_docs.len() > 20,
        "parsed {} invocations from commands.md -- the parser is probably broken",
        from_docs.len()
    );

    let undocumented: Vec<&String> = from_help.difference(&from_docs).collect();
    let unshipped: Vec<&String> = from_docs.difference(&from_help).collect();
    assert!(
        undocumented.is_empty(),
        "the binary accepts these but `docs/src/reference/commands.md` does not list them: {undocumented:?}"
    );
    assert!(
        unshipped.is_empty(),
        "`docs/src/reference/commands.md` lists these but the binary does not accept them: {unshipped:?}"
    );
}

/// The flags each head takes, from a set of invocation lines: every token that starts with `-` (stripped of the `[`, `]` and `|` of a
/// synopsis, and of an `=value`), under the head of the line it stands on. A head listed on several lines (`prikk unlock`, then
/// `prikk unlock --pid <pid> [--yes]`) has the union. This is the second half of the inventory: a flag a command takes and the page
/// does not list was missing for a release (`unlock --pid`) and nothing noticed.
fn flags_by_head(
    lines: impl Iterator<Item = String>,
) -> std::collections::BTreeMap<String, BTreeSet<String>> {
    let mut map: std::collections::BTreeMap<String, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for line in lines {
        let Some(path) = invocation_path(&line) else {
            continue;
        };
        // The help puts the command's description after its synopsis, separated by two spaces; the synopsis is what is compared.
        let synopsis = line.trim_start().split("  ").next().unwrap_or("");
        let entry = map.entry(path.join(" ")).or_default();
        let separated = synopsis.replace(['[', ']', '|', '(', ')', '/'], " ");
        for token in separated.split_whitespace().skip(1 + path.len()) {
            let name = token.split('=').next().unwrap_or(token);
            let is_flag = name.len() > 1
                && name.starts_with('-')
                && name
                    .trim_start_matches('-')
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_lowercase())
                && name
                    .chars()
                    .all(|c| c == '-' || c.is_ascii_lowercase() || c.is_ascii_digit());
            if is_flag {
                entry.insert(name.to_string());
            }
        }
    }
    map
}

fn help_flags(help: &str) -> std::collections::BTreeMap<String, BTreeSet<String>> {
    flags_by_head(
        help.lines()
            .filter(|line| line.starts_with("  prikk "))
            .map(str::to_string),
    )
}

fn documented_flags(markdown: &str) -> std::collections::BTreeMap<String, BTreeSet<String>> {
    let mut map = flags_by_head(
        markdown
            .lines()
            .filter(|line| line.starts_with("prikk "))
            .map(str::to_string),
    );
    map.remove("help");
    map
}

/// The differences between two flag maps, as printable lines: `unlock: --pid`.
fn flag_differences(
    left: &std::collections::BTreeMap<String, BTreeSet<String>>,
    right: &std::collections::BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (head, flags) in left {
        let empty = BTreeSet::new();
        for flag in flags.difference(right.get(head).unwrap_or(&empty)) {
            out.push(format!("{head}: {flag}"));
        }
    }
    out
}

#[test]
fn the_flags_of_every_invocation_in_the_help_and_in_the_documented_inventory_are_the_same_list() {
    let from_help = help_flags(&binary_help());
    let from_docs = documented_flags(&commands_md());
    let total: usize = from_help.values().map(BTreeSet::len).sum();
    assert!(
        total > 40,
        "parsed {total} flags from --help -- the parser is probably broken"
    );
    let undocumented = flag_differences(&from_help, &from_docs);
    let unshipped = flag_differences(&from_docs, &from_help);
    assert!(
        undocumented.is_empty(),
        "the binary accepts these flags but the inventory of `docs/src/reference/commands.md` does not list them: {undocumented:?}"
    );
    assert!(
        unshipped.is_empty(),
        "the inventory of `docs/src/reference/commands.md` lists these flags but the binary's help does not: {unshipped:?}"
    );
}

/// The flag check fails in both directions too, through the parser: a flag removed from one line of the page is named, a flag added
/// to one is named.
#[test]
fn the_flag_check_fails_when_the_lists_disagree() {
    let help = help_flags(&binary_help());
    let markdown = commands_md();
    assert_eq!(
        help,
        documented_flags(&markdown),
        "precondition: they agree today"
    );
    assert!(
        help.get("unlock")
            .is_some_and(|flags| flags.contains("--pid")),
        "the flag that went missing for a release is in the help: {help:?}"
    );
    // Direction 1: the page loses `--pid` on the unlock line.
    let without = markdown.replace("prikk unlock --pid <pid> [--yes]", "prikk unlock [--yes]");
    assert_ne!(without, markdown, "the perturbation must change the page");
    let missing = flag_differences(&help, &documented_flags(&without));
    assert_eq!(missing, vec!["unlock: --pid".to_owned()]);
    // Direction 2: the page gains a flag nothing takes.
    let invented = format!("{markdown}\nprikk unlock --teleport\n");
    let extra = flag_differences(&documented_flags(&invented), &help);
    assert_eq!(extra, vec!["unlock: --teleport".to_owned()]);
}

/// The text of a command's own section (`## `name``) on the command pages, from its heading to the next `## ` heading.
fn command_section(name: &str) -> Option<String> {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root")
        .join("docs/src/reference/commands");
    let heading = format!("## `{name}`");
    for entry in std::fs::read_dir(&directory).expect("the command pages") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read a command page");
        let Some(start) = text.lines().position(|line| line == heading) else {
            continue;
        };
        let section: Vec<&str> = text
            .lines()
            .skip(start + 1)
            .take_while(|line| !line.starts_with("## "))
            .collect();
        return Some(section.join("\n"));
    }
    None
}

/// Every flag the help gives a command is named in that command's section of its page. The inventory above lists the flags once; this
/// holds that the page that explains the command does not leave one out.
#[test]
fn every_flag_of_the_help_is_named_in_its_commands_section() {
    let from_help = help_flags(&binary_help());
    let mut missing = Vec::new();
    for (head, flags) in &from_help {
        let name = head.split(' ').next().unwrap_or(head);
        let Some(section) = command_section(name) else {
            missing.push(format!("{head}: no section `{name}` on the command pages"));
            continue;
        };
        for flag in flags {
            // `-m|--message` is one flag with a short form; the long form is what a page names.
            if !section.contains(flag.as_str()) {
                missing.push(format!("{head}: {flag} is not in the section of `{name}`"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "a flag of the help is not named in its command's section of docs/src/reference/commands/: {missing:?}"
    );
}

/// The check must fail in **both** directions, and the perturbation goes through the **parser**, not
/// past it: the markdown text itself is edited in memory and re-parsed, so a change that the reader
/// would silently skip cannot pass as a change that was detected.
#[test]
fn both_directions_fail_when_the_lists_disagree() {
    let help = binary_help();
    let markdown = commands_md();
    let from_help = help_heads(&help);
    assert_eq!(
        from_help,
        documented_heads(&markdown),
        "precondition: they agree today"
    );
    // The two sides really do carry the entry that went missing for two releases -- otherwise the
    // perturbations below would be removing and adding nothing.
    assert!(from_help.contains("bundle preview"), "{from_help:?}");

    // Direction 1: documented list loses a shipped command.
    let without = markdown
        .lines()
        .filter(|line| !line.starts_with("prikk bundle preview"))
        .collect::<Vec<_>>()
        .join("\n");
    let thinned = documented_heads(&without);
    assert!(
        !thinned.contains("bundle preview"),
        "the perturbation must actually remove it from the parse, not merely from the file"
    );
    let undocumented: Vec<&String> = from_help.difference(&thinned).collect();
    assert_eq!(
        undocumented,
        vec![&"bundle preview".to_owned()],
        "and the difference names it, which is what the failure message prints"
    );

    // Direction 2: documented list gains a command nothing ships.
    let invented = format!("{markdown}\nprikk teleport sideways\n");
    let padded = documented_heads(&invented);
    let unshipped: Vec<&String> = padded.difference(&from_help).collect();
    assert_eq!(unshipped, vec![&"teleport sideways".to_owned()]);
}

/// `prikk --version` is not an invocation head on either side — both parsers stop at the first
/// `-`-prefixed token, so it is skipped consistently rather than counted on one side only. Stated as
/// a test because "both sides skip it" is the property that makes the comparison sound; if one
/// parser ever started counting flag-only lines, this fails rather than the parity check going red
/// for a reason nobody could read.
#[test]
fn flag_only_invocations_are_outside_this_check() {
    assert!(invocation_path("  prikk --version").is_none());
    assert!(invocation_path("prikk --version").is_none());
    assert!(invocation_path("prikk <command> --help").is_none());
}
