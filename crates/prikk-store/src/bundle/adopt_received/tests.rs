//! The sentences of the shared decision, read from its source files (round 4 review §3.3): **no sentence of `adopt.rs`, `adopt_meet.rs`, `adopt_reasons.rs`, `adopt_local_ref.rs` or `advance_check.rs` that sends a
//! person back to *the import* comes out of `as_said_for_received_adopt` unchanged**, whether it is one of today's or the next one written. A literal that says *import again*, *same import*, *this import*,
//! *this bundle* or *without `--adopt`* and comes out with the phrase still in it fails, unless it is named in [`NOT_SAID_BY_THIS_COMMAND`] with the reason it never reaches a person here.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::super::adopt_reasons::as_said_for_received_adopt;

const SOURCES: [(&str, &str); 5] = [
    ("adopt.rs", include_str!("../adopt.rs")),
    ("adopt_meet.rs", include_str!("../adopt_meet.rs")),
    ("adopt_reasons.rs", include_str!("../adopt_reasons.rs")),
    ("adopt_local_ref.rs", include_str!("../adopt_local_ref.rs")),
    ("advance_check.rs", include_str!("../advance_check.rs")),
];

/// What sends a person back to the import, or speaks of the delivery as a bundle.
const PHRASES: [&str; 6] = [
    "import again",
    "same import",
    "this import",
    "this bundle",
    "the import",
    "without `--adopt`",
];

/// Literals that carry a phrase and are not said by `received adopt`, each with why. A literal is matched by its start.
const NOT_SAID_BY_THIS_COMMAND: [(&str, &str); 1] = [(
    "this bundle carries no ref-log records and this repository has no usable maintainer key",
    "the key is asked for by the command before anything is read, in its own sentence (`received.rs`); the decision is given a signer and never raises this one here",
)];

/// The string literals of a Rust source, unescaped: line and block comments are skipped, and so are character literals; `\` at the end of a line takes the whitespace after it away, as the compiler does.
fn literals(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '/' if chars.get(at + 1) == Some(&'/') => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
            }
            '/' if chars.get(at + 1) == Some(&'*') => {
                at += 2;
                while at + 1 < chars.len() && !(chars[at] == '*' && chars[at + 1] == '/') {
                    at += 1;
                }
                at += 2;
            }
            '\'' => {
                // `'"'`, `'\''`, `'\\'`, `'x'`: skip the character literal; a lifetime has no closing quote and is skipped one character at a time.
                if chars.get(at + 2) == Some(&'\'') {
                    at += 3;
                } else if chars.get(at + 1) == Some(&'\\') && chars.get(at + 3) == Some(&'\'') {
                    at += 4;
                } else {
                    at += 1;
                }
            }
            '"' => {
                at += 1;
                let mut text = String::new();
                while at < chars.len() && chars[at] != '"' {
                    if chars[at] == '\\' {
                        match chars.get(at + 1) {
                            Some('\n') => {
                                at += 2;
                                while chars.get(at).is_some_and(|c| c.is_whitespace()) {
                                    at += 1;
                                }
                                continue;
                            }
                            Some('n') => text.push('\n'),
                            Some(other) => text.push(*other),
                            None => {}
                        }
                        at += 2;
                    } else {
                        text.push(chars[at]);
                        at += 1;
                    }
                }
                at += 1;
                found.push(text);
            }
            _ => at += 1,
        }
    }
    found
}

fn production(source: &str) -> &str {
    source.split("\n#[cfg(test)]").next().unwrap_or(source)
}

#[test]
fn the_reader_of_the_sources_finds_the_sentences_it_is_meant_to() {
    let all: Vec<String> = SOURCES
        .iter()
        .flat_map(|(_, source)| literals(production(source)))
        .collect();
    // The two sentences the review named are among what it reads, so a reader that found nothing cannot pass the test below.
    for known in [
        "run the import again with",
        "run this import again, which says how to join the two",
        "no pointer under",
        "run the same import without `--adopt`",
        "this bundle's own objects are already written; run the same import again to resume",
    ] {
        assert!(
            all.iter().any(|literal| literal.contains(known)),
            "the reader did not find a sentence that says: {known}"
        );
    }
    assert!(all.len() > 100, "{} literals", all.len());
}

#[test]
fn no_sentence_of_the_decision_sends_a_person_back_to_the_import_when_received_adopt_says_it() {
    let mut unchanged = Vec::new();
    for (file, source) in SOURCES {
        for literal in literals(production(source)) {
            let lower = literal.to_lowercase();
            if !PHRASES.iter().any(|phrase| lower.contains(phrase)) {
                continue;
            }
            if NOT_SAID_BY_THIS_COMMAND
                .iter()
                .any(|(start, _)| literal.starts_with(start))
            {
                continue;
            }
            let said = as_said_for_received_adopt(&literal, "remotes/heads/main");
            let said_lower = said.to_lowercase();
            if let Some(phrase) = PHRASES.iter().find(|phrase| said_lower.contains(**phrase)) {
                unchanged.push(format!("{file}: still says `{phrase}`: {literal}"));
            }
        }
    }
    assert!(
        unchanged.is_empty(),
        "sentences of the decision that `received adopt` would print as they stand:\n{}",
        unchanged.join("\n")
    );
}
